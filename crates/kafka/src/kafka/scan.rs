//! The scan of the messages of a topic: windows, positions, watermarks, and the lag.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rdkafka::error::KafkaError;
use rdkafka::message::Headers;
use rdkafka::{Offset, TopicPartitionList};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use self::client::{CALL_LIMIT, Consumer, Reader};
use super::*;
use crate::ExecError;
use crate::target::NetworkTarget;

/// A message, with its bytes copied out of librdkafka.
pub(super) struct Raw {
    pub(super) partition: i32,
    pub(super) offset: i64,
    pub(super) timestamp: Option<i64>,
    pub(super) key: Option<Vec<u8>>,
    pub(super) value: Option<Vec<u8>>,
    pub(super) headers: Vec<(String, Option<Vec<u8>>)>,
}

impl Raw {
    /// Returns the bytes of the key, the value, and the headers.
    pub(super) fn size(&self) -> u64 {
        let length = |bytes: &Option<Vec<u8>>| bytes.as_ref().map_or(0, Vec::len);
        let headers: usize = self
            .headers
            .iter()
            .map(|(name, value)| name.len() + length(value))
            .sum();
        u64::try_from(length(&self.key) + length(&self.value) + headers).unwrap_or(u64::MAX)
    }
}

/// Where a read starts and ends in one partition. A read without an end waits for new
/// messages until the user stops it.
pub(super) struct Window {
    pub(super) partition: i32,
    pub(super) start: i64,
    pub(super) end: Option<i64>,
}

pub(super) enum Next {
    /// The messages of one batch, in the order that the consumer holds them.
    Messages(Vec<Raw>),
    /// No message arrived for a short time.
    Idle,
    /// Each partition reached its end.
    Done,
    Stopped,
}

/// One read of a topic. It owns its consumer, so a later read starts clean.
pub(super) struct Scan {
    pub(super) reader: Option<Reader>,
    pub(super) ends: HashMap<i32, i64>,
    pub(super) open: HashSet<i32>,
    bounded: bool,
    /// The end that came while a batch was being collected, for the next call.
    pub(super) pending: Option<Next>,
}

impl Scan {
    pub(super) fn start(
        target: &NetworkTarget,
        topic: &str,
        windows: &[Window],
        bounded: bool,
    ) -> Result<Self, ExecError> {
        let config = client::config(target, target.kafka.read_group())
            .map_err(|error| ExecError::new(error.message))?;
        let mut list = TopicPartitionList::new();
        let mut ends = HashMap::new();
        let mut open = HashSet::new();
        for window in windows {
            if window.end.is_some_and(|end| window.start >= end) {
                continue;
            }
            list.add_partition_offset(topic, window.partition, Offset::Offset(window.start))
                .map_err(|error| ExecError::new(super::super::describe(&error)))?;
            if let Some(end) = window.end {
                ends.insert(window.partition, end);
            }
            open.insert(window.partition);
        }
        let reader = if open.is_empty() {
            None
        } else {
            let reader = client::reader(&config)?;
            reader
                .assign(&list)
                .map_err(|error| ExecError::new(super::super::describe(&error)))?;
            Some(reader)
        };
        Ok(Self {
            reader,
            ends,
            open,
            bounded,
            pending: None,
        })
    }

    /// Collects up to `max` messages, `bytes` of them at most, for one blocking task.
    /// The first message waits as long as `IDLE`; the others come only when the consumer
    /// already holds them. An end that comes meanwhile waits for the next call.
    pub(super) async fn take(
        &mut self,
        stop: &CancellationToken,
        max: usize,
        bytes: u64,
    ) -> Result<Next, ExecError> {
        let Some(next) = self.poll(stop, true).await? else {
            return Ok(Next::Idle);
        };
        let Next::Messages(mut batch) = next else {
            return Ok(next);
        };
        let mut size: u64 = batch[0].size();
        while batch.len() < max && size < bytes {
            match self.poll(stop, false).await? {
                Some(Next::Messages(mut more)) => {
                    size = size.saturating_add(more[0].size());
                    batch.append(&mut more);
                }
                Some(next) => {
                    self.pending = Some(next);
                    break;
                }
                None => break,
            }
        }
        Ok(Next::Messages(batch))
    }

    /// Reads the next answer of the consumer. With `wait`, a quiet consumer answers
    /// `Idle` after `IDLE`; without it, a quiet consumer answers `None` at once.
    pub(super) async fn poll(
        &mut self,
        stop: &CancellationToken,
        wait: bool,
    ) -> Result<Option<Next>, ExecError> {
        if let Some(next) = self.pending.take() {
            return Ok(Some(next));
        }
        let idle = if wait { IDLE } else { Duration::ZERO };
        loop {
            let Some(reader) = &self.reader else {
                return Ok(Some(Next::Done));
            };
            if self.bounded && self.open.is_empty() {
                return Ok(Some(Next::Done));
            }
            let received = tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(Some(Next::Stopped)),
                received = tokio::time::timeout(idle, reader.recv()) => received,
            };
            let message = match received {
                Err(_) => return Ok(wait.then_some(Next::Idle)),
                Ok(Err(KafkaError::PartitionEOF(partition))) => {
                    if self.bounded {
                        self.open.remove(&partition);
                    }
                    continue;
                }
                Ok(Err(error)) => return Err(ExecError::new(super::super::describe(&error))),
                Ok(Ok(message)) => message,
            };
            let (partition, offset) = (message.partition(), message.offset());
            if !self.open.contains(&partition) {
                continue;
            }
            if let Some(end) = self.ends.get(&partition).copied() {
                if offset >= end {
                    self.open.remove(&partition);
                    continue;
                }
                if offset + 1 >= end {
                    self.open.remove(&partition);
                }
            }
            let headers = message
                .headers()
                .map(|headers| {
                    headers
                        .iter()
                        .map(|header| (header.key.to_owned(), header.value.map(<[u8]>::to_vec)))
                        .collect()
                })
                .unwrap_or_default();
            return Ok(Some(Next::Messages(vec![Raw {
                partition,
                offset,
                timestamp: message.timestamp().to_millis(),
                key: message.key().map(<[u8]>::to_vec),
                value: message.payload().map(<[u8]>::to_vec),
                headers,
            }])));
        }
    }
}

/// The close of a consumer can wait for the network, so it happens on a thread for
/// blocking work.
impl Drop for Scan {
    fn drop(&mut self) {
        if let Some(reader) = self.reader.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn_blocking(move || drop(reader));
        }
    }
}

/// The position of a read in each partition. It gives the part of a finite read that is
/// done, and the lag of a `TAIL`: the messages that it still has to read.
pub(super) struct Position {
    /// The next offset of each partition.
    pub(super) next: HashMap<i32, i64>,
    /// The end of a finite read, or the last known high offset of a `TAIL`.
    pub(super) ends: HashMap<i32, i64>,
    /// The offsets from the next offset to the end, for all partitions.
    pub(super) left: i64,
    /// The offsets from the start to the end, for all partitions.
    pub(super) total: i64,
}

impl Position {
    pub(super) fn new(windows: &[Window], ends: impl IntoIterator<Item = (i32, i64)>) -> Self {
        let next: HashMap<i32, i64> = windows
            .iter()
            .map(|window| (window.partition, window.start))
            .collect();
        let mut position = Self {
            next,
            ends: HashMap::new(),
            left: 0,
            total: 0,
        };
        position.set_ends(ends);
        position.total = position.left;
        position
    }

    fn left_in(next: i64, end: i64) -> i64 {
        (end - next).max(0)
    }

    /// Moves the position of a partition after a message.
    pub(super) fn advance(&mut self, partition: i32, offset: i64) {
        let Some(next) = self.next.get_mut(&partition) else {
            return;
        };
        let after = offset.saturating_add(1);
        if after <= *next {
            return;
        }
        if let Some(end) = self.ends.get(&partition).copied() {
            self.left -= Self::left_in(*next, end) - Self::left_in(after, end);
        }
        *next = after;
    }

    /// Replaces the ends with new high offsets.
    pub(super) fn set_ends(&mut self, ends: impl IntoIterator<Item = (i32, i64)>) {
        self.ends = ends.into_iter().collect();
        self.left = self
            .next
            .iter()
            .filter_map(|(partition, next)| {
                let end = self.ends.get(partition)?;
                Some(Self::left_in(*next, *end))
            })
            .sum();
    }

    pub(super) fn left(&self) -> u64 {
        u64::try_from(self.left).unwrap_or(0)
    }

    pub(super) fn done(&self) -> u64 {
        u64::try_from(self.total - self.left).unwrap_or(0)
    }

    pub(super) fn total(&self) -> u64 {
        u64::try_from(self.total).unwrap_or(0)
    }
}

/// The partitions, with their low and high offsets.
type Watermarks = Vec<(i32, i64, i64)>;

/// Returns the low and high offsets of each partition.
pub(super) async fn watermarks(
    consumer: &Arc<Consumer>,
    topic: &str,
    partitions: Vec<i32>,
) -> Result<Watermarks, ExecError> {
    let topic = topic.to_owned();
    client::blocking(consumer, move |consumer| {
        partitions
            .into_iter()
            .map(|id| {
                let (low, high) = consumer.fetch_watermarks(&topic, id, CALL_LIMIT)?;
                Ok((id, low, high))
            })
            .collect()
    })
    .await
}

/// Reads the high offsets of a `TAIL` again from time to time, for its lag. The read of
/// the messages never waits for it.
pub(super) struct LagCheck {
    pub(super) consumer: Arc<Consumer>,
    pub(super) topic: String,
    pub(super) partitions: Vec<i32>,
    pub(super) task: Option<JoinHandle<Result<Watermarks, ExecError>>>,
    started: Instant,
}

impl LagCheck {
    pub(super) fn new(consumer: Arc<Consumer>, topic: &str, partitions: Vec<i32>) -> Self {
        Self {
            consumer,
            topic: topic.to_owned(),
            partitions,
            task: None,
            started: Instant::now(),
        }
    }

    /// Returns the answer of the last check when it is complete, and starts a new check
    /// at the end of `LAG_EVERY`. `Some(None)` is a failed check.
    pub(super) async fn poll(&mut self) -> Option<Option<Vec<(i32, i64)>>> {
        if self.task.as_ref().is_some_and(JoinHandle::is_finished) {
            let task = self.task.take()?;
            let highs = task.await.ok().and_then(Result::ok).map(|marks| {
                marks
                    .into_iter()
                    .map(|(partition, _, high)| (partition, high))
                    .collect()
            });
            return Some(highs);
        }
        if self.task.is_none() && self.started.elapsed() >= LAG_EVERY {
            let consumer = self.consumer.clone();
            let topic = self.topic.clone();
            let partitions = self.partitions.clone();
            self.task = Some(tokio::spawn(async move {
                watermarks(&consumer, &topic, partitions).await
            }));
            self.started = Instant::now();
        }
        None
    }
}
