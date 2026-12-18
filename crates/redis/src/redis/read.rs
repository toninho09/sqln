//! The read commands of a session: paged values, ranges, streams, scans, and keys.

use redis::Value as Reply;

use super::*;
use crate::catalog::{Columns, Relation, RelationKind};
use crate::connector::redis::{VALUE_PAGE, split_words};
use crate::grid::Row;
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::text;
use crate::{Canceller, ExecError, check_stop};

impl RedisSession {
    pub(super) async fn read(
        &mut self,
        line: &str,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let words = split_words(line)?;
        let Some(name) = words.first() else {
            return Err(ExecError::new(text::REDIS_NO_COMMAND));
        };
        if name.as_slice() == VALUE_PAGE.as_bytes() {
            check_stop(sink)?;
            return self.read_value(&words, sink).await;
        }
        self.check(name, words.get(1).map(Vec::as_slice)).await?;
        check_stop(sink)?;
        if crate::sql::is_continuous(line, Dialect::Redis) {
            let upper = String::from_utf8_lossy(name).to_ascii_uppercase();
            return if upper.starts_with("XREAD") {
                self.tail(words, sink).await
            } else {
                live::run(&self.canceller.target, &words, self.trace.clone(), sink).await
            };
        }
        let words: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
        if let Some(shown) = self.read_paged(&words, sink).await? {
            return Ok(shown);
        }
        let reply = self.ask(&words).await?;
        Ok(show(&reply, sink).await)
    }

    /// Reads a whole collection in parts, so a large reply does not stay in memory before
    /// the grid limits it. The read ends when the grid takes no more rows. `None` is a
    /// command that SQLN does not page.
    async fn read_paged(
        &mut self,
        words: &[&[u8]],
        sink: &mut ResultSink,
    ) -> Result<Option<bool>, ExecError> {
        let all = Page {
            offset: 0,
            count: usize::MAX,
        };
        let upper = String::from_utf8_lossy(words[0]).to_ascii_uppercase();
        match (upper.as_str(), words) {
            ("HGETALL", [_, key]) => {
                let columns = [text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE];
                self.read_scan(b"HSCAN", key, &columns, all, sink)
                    .await
                    .map(Some)
            }
            ("SMEMBERS", [_, key]) => {
                let columns = [text::REDIS_COLUMN_VALUE];
                self.read_scan(b"SSCAN", key, &columns, all, sink)
                    .await
                    .map(Some)
            }
            ("LRANGE", [_, key, start, stop]) => {
                self.read_range(words, b"LLEN", key, (start, stop), sink)
                    .await
            }
            ("ZRANGE", [_, key, start, stop, ..])
                if words.len() == 4
                    || (words.len() == 5 && words[4].eq_ignore_ascii_case(b"WITHSCORES")) =>
            {
                self.read_range(words, b"ZCARD", key, (start, stop), sink)
                    .await
            }
            _ => Ok(None),
        }
    }

    /// Runs an index range command in parts of `RANGE_STEP` items. Each part keeps the
    /// other words of the command, so its reply has the shape of the whole reply. A
    /// negative index counts from the end, as in Redis. An index that is not a number
    /// returns `None`, and the server reports the error.
    async fn read_range(
        &mut self,
        words: &[&[u8]],
        length: &[u8],
        key: &[u8],
        (start, stop): (&[u8], &[u8]),
        sink: &mut ResultSink,
    ) -> Result<Option<bool>, ExecError> {
        let number = |word: &[u8]| std::str::from_utf8(word).ok()?.parse::<i64>().ok();
        let (Some(mut start), Some(mut stop)) = (number(start), number(stop)) else {
            return Ok(None);
        };
        if start < 0 || stop < 0 {
            let reply = self.ask(&[length, key]).await?;
            let Reply::Int(total) = reply else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            if start < 0 {
                start = (total + start).max(0);
            }
            if stop < 0 {
                // A stop before the first item stays below the start, so the range is
                // empty, as in Redis.
                stop += total;
            }
        }
        // An array reply has one column, whichever part gives it.
        set_columns(&[text::REDIS_COLUMN_VALUE], sink).await;
        for (first, last) in range_parts(start, stop) {
            let (from, to) = (first.to_string(), last.to_string());
            let mut part = words.to_vec();
            part[2] = from.as_bytes();
            part[3] = to.as_bytes();
            let reply = self.ask(&part).await?;
            let (_, rows) =
                reply_grid(&reply).ok_or_else(|| ExecError::new(text::REDIS_BAD_REPLY))?;
            let full = i64::try_from(rows.len()).unwrap_or(i64::MAX) > last - first;
            if !push_rows(rows, sink).await || !full {
                break;
            }
        }
        sink.close_result().await;
        Ok(Some(true))
    }

    /// Runs `XREAD` or `XREADGROUP` again after each answer, from the last entry of each
    /// stream, until the user stops it. A `$` starts after the last entry that exists now,
    /// so no entry goes between two reads. A `>` of a group stays. A group with another id
    /// is not continuous, so it does not come here.
    async fn tail(
        &mut self,
        mut words: Vec<Vec<u8>>,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let streams = words
            .iter()
            .position(|word| word.eq_ignore_ascii_case(b"STREAMS"))
            .map(|at| at + 1);
        let count = streams.map_or(0, |first| (words.len() - first) / 2);
        let Some(first) =
            streams.filter(|first| count > 0 && (words.len() - first).is_multiple_of(2))
        else {
            // The server reports the syntax error.
            let words: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
            let reply = self.ask(&words).await?;
            return Ok(show(&reply, sink).await);
        };
        for index in 0..count {
            if words[first + count + index] == b"$" {
                let key = words[first + index].clone();
                let last = self
                    .ask(&[b"XREVRANGE", &key, b"+", b"-", b"COUNT", b"1"])
                    .await?;
                words[first + count + index] = items(&last)
                    .first()
                    .and_then(|entry| items(entry).first())
                    .map_or_else(|| b"0-0".to_vec(), |id| reply_text(id).into_bytes());
            }
        }
        set_columns(
            &[
                text::REDIS_COLUMN_STREAM,
                text::REDIS_COLUMN_ID,
                text::REDIS_COLUMN_FIELDS,
            ],
            sink,
        )
        .await;
        let stop = sink.stop_token();
        let canceller = self.canceller.clone();
        loop {
            sink.flush().await;
            let reply = {
                let refs: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
                let ask = self.ask(&refs);
                tokio::pin!(ask);
                tokio::select! {
                    reply = &mut ask => reply,
                    () = stop.cancelled() => {
                        // A failed request leaves the read waiting, and the runner then
                        // closes the session.
                        let _ = canceller.cancel().await;
                        ask.await
                    }
                }
            };
            // The answer that came with the stop still shows: a group already counts its
            // entries as delivered.
            let stopped = stop.is_cancelled();
            let reply = match reply {
                Err(_) if stopped => return Ok(true),
                reply => reply?,
            };
            for (stream, entries) in stream_entries(&reply) {
                let index =
                    (0..count).find(|index| words[first + index] == reply_text(stream).as_bytes());
                for entry in items(entries) {
                    let [id, fields] = items(entry) else {
                        continue;
                    };
                    if stopped {
                        sink.push_received(row(&[stream, id, fields])).await;
                        continue;
                    }
                    if let Some(index) = index
                        && words[first + count + index] != b">"
                    {
                        words[first + count + index] = reply_text(id).into_bytes();
                    }
                    if sink.push(row(&[stream, id, fields])).await != Flow::Continue {
                        return Ok(true);
                    }
                }
            }
            if stopped {
                return Ok(true);
            }
        }
    }

    /// Reads one page of a key, with the command of its type.
    async fn read_value(
        &mut self,
        words: &[Vec<u8>],
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let number = |word: &[u8]| std::str::from_utf8(word).ok()?.parse::<usize>().ok();
        let [_, database, key, offset, count] = words else {
            return Err(ExecError::new(text::REDIS_BAD_PAGE));
        };
        let (Some(offset), Some(count)) = (number(offset), number(count)) else {
            return Err(ExecError::new(text::REDIS_BAD_PAGE));
        };
        let page = Page { offset, count };
        self.select(&String::from_utf8_lossy(database)).await?;
        let kind = reply_text(&self.ask(&[b"TYPE", key]).await?);
        match kind.as_str() {
            "string" => self.read_string(key, page, sink).await,
            "list" => self.read_list(key, page, sink).await,
            "hash" => {
                let columns = [text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE];
                self.read_scan(b"HSCAN", key, &columns, page, sink).await
            }
            "set" => {
                let columns = [text::REDIS_COLUMN_VALUE];
                self.read_scan(b"SSCAN", key, &columns, page, sink).await
            }
            "zset" => self.read_sorted(key, page, sink).await,
            "stream" => self.read_stream(key, page, sink).await,
            "none" => Err(ExecError::new(text::REDIS_NO_KEY)),
            other => Err(ExecError::new(text::redis_unknown_type(other))),
        }
    }

    async fn read_string(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        set_columns(&[text::REDIS_COLUMN_VALUE], sink).await;
        if page.offset == 0 {
            let reply = self.ask(&[b"GET", key]).await?;
            sink.push(row(&[&reply])).await;
        }
        sink.close_result().await;
        Ok(true)
    }

    async fn read_list(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let (first, last) = (page.offset.to_string(), page.last().to_string());
        let reply = self
            .ask(&[b"LRANGE", key, first.as_bytes(), last.as_bytes()])
            .await?;
        Ok(show(&reply, sink).await)
    }

    async fn read_sorted(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let (first, last) = (page.offset.to_string(), page.last().to_string());
        let reply = self
            .ask(&[
                b"ZRANGE",
                key,
                first.as_bytes(),
                last.as_bytes(),
                b"WITHSCORES",
            ])
            .await?;
        let rows = items(&reply)
            .iter()
            .map(|pair| match items(pair) {
                [member, score] => row(&[member, score]),
                _ => row(&[pair, &Reply::Nil]),
            })
            .collect();
        set_columns(&[text::REDIS_COLUMN_MEMBER, text::REDIS_COLUMN_SCORE], sink).await;
        push_rows(rows, sink).await;
        sink.close_result().await;
        Ok(true)
    }

    /// `XRANGE` has no offset, so this page reads the entries before it again, in parts of
    /// `RANGE_STEP` entries. Each part starts after the last id of the part before, so the
    /// skipped entries do not stay in memory.
    async fn read_stream(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let step = usize::try_from(RANGE_STEP).unwrap_or(usize::MAX);
        let (mut start, mut skip) = (b"-".to_vec(), page.offset);
        let mut rows = Vec::new();
        while rows.len() < page.count {
            let wanted = (skip + page.count - rows.len()).min(step);
            let count = wanted.to_string();
            let reply = self
                .ask(&[b"XRANGE", key, &start, b"+", b"COUNT", count.as_bytes()])
                .await?;
            let entries = items(&reply);
            let passed = skip.min(entries.len());
            skip -= passed;
            rows.extend(entries[passed..].iter().map(|entry| match items(entry) {
                [id, fields] => row(&[id, fields]),
                _ => row(&[entry, &Reply::Nil]),
            }));
            let last = entries.last().and_then(|entry| match items(entry).first() {
                Some(Reply::BulkString(id)) => next_stream_id(id),
                _ => None,
            });
            match last {
                Some(next) if entries.len() == wanted => start = next,
                _ => break,
            }
        }
        rows.truncate(page.count);
        set_columns(&[text::REDIS_COLUMN_ID, text::REDIS_COLUMN_FIELDS], sink).await;
        push_rows(rows, sink).await;
        sink.close_result().await;
        Ok(true)
    }

    /// Reads a hash or a set with its `SCAN` command. These commands have no offset, so
    /// a page repeats the steps before it, as `OFFSET` does in SQL.
    async fn read_scan(
        &mut self,
        verb: &[u8],
        key: &[u8],
        columns: &[&str],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        set_columns(columns, sink).await;
        let mut cursor = "0".to_owned();
        let (mut skip, mut left) = (page.offset, page.count);
        loop {
            let reply = self
                .ask(&[verb, key, cursor.as_bytes(), b"COUNT", SCAN_STEP.as_bytes()])
                .await?;
            let [next, found] = items(&reply) else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            let rows: Vec<Row> = scan_rows(items(found), columns.len())
                .into_iter()
                .skip(skip)
                .take(left)
                .collect();
            skip = skip.saturating_sub(items(found).len() / columns.len());
            left -= rows.len();
            let accepted = push_rows(rows, sink).await;
            cursor = reply_text(next);
            if left == 0 || cursor == "0" || !accepted {
                sink.close_result().await;
                return Ok(true);
            }
        }
    }

    /// Reads the keys of the current database, until the limit of the explorer. A key
    /// that is not UTF-8 has no name for the catalog, so it counts as hidden.
    pub(super) async fn read_keys(&mut self) -> Result<(Vec<Relation>, bool), ExecError> {
        let mut names = Vec::new();
        let mut hidden = false;
        let mut cursor = "0".to_owned();
        loop {
            let reply = self
                .ask(&[b"SCAN", cursor.as_bytes(), b"COUNT", SCAN_STEP.as_bytes()])
                .await?;
            let [next, keys] = items(&reply) else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            for key in items(keys) {
                match key {
                    Reply::BulkString(bytes) => match String::from_utf8(bytes.clone()) {
                        Ok(name) => names.push(name),
                        Err(_) => hidden = true,
                    },
                    _ => hidden = true,
                }
            }
            cursor = reply_text(next);
            names.sort_unstable();
            names.dedup();
            if cursor == "0" || names.len() >= MAX_KEYS {
                break;
            }
        }
        let partial = hidden || cursor != "0" || names.len() > MAX_KEYS;
        names.truncate(MAX_KEYS);
        let relations = names
            .into_iter()
            .map(|name| Relation {
                name,
                kind: RelationKind::Table,
                columns: Columns::NotLoaded,
                foreign_keys: Vec::new(),
                referencing: Vec::new(),
                notes: Vec::new(),
                comment: None,
            })
            .collect();
        Ok((relations, partial))
    }
}
