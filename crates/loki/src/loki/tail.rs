//! The live tail of a log selector.

use futures_util::StreamExt;
use reqwest::header::{
    AUTHORIZATION, CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION,
    UPGRADE,
};
use serde_json::Value;
use sqln_core::chart::ChartHint;
use sqln_core::grid::row_cost;
use sqln_core::message::MessageLevel;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::error::Error as SocketError;
use tokio_tungstenite::tungstenite::protocol::frame::{CloseFrame, coding::CloseCode};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_util::sync::CancellationToken;

use super::*;
use crate::connector::api;
use crate::connector::http;
use crate::connector::samples::{self as grids, Cell};
use crate::connector::{ErrorKind, ExecError};
use crate::sink::{Flow, ResultSink};
use crate::text;
use sqln_rest_lang::elasticsearch::encode;

impl LokiSession {
    /// Follows the live tail of a log selector until the user stops it or the server
    /// ends it. The backlog of the limit arrives first.
    pub(super) async fn tail(
        &self,
        expression: &str,
        limit: Option<u32>,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let stop = sink.stop_token().child_token();
        self.base.canceller.set_running(Some(stop.clone()));
        let result = self.follow_tail(expression, limit, sink, &stop).await;
        self.base.canceller.set_running(None);
        result
    }

    async fn follow_tail(
        &self,
        expression: &str,
        limit: Option<u32>,
        sink: &mut ResultSink,
        stop: &CancellationToken,
    ) -> Result<Option<u64>, ExecError> {
        let prepared = async {
            sink.set_chart_hint(Some(ChartHint::Events { time: 0 }));
            sink.set_columns(vec!["time".into(), "line".into(), "labels".into()])
                .await;

            // The live query holds its own connection.
            let (_, client) = http::endpoint(&self.target, crate::text::VALUE_LOKI, None)
                .map_err(|error| ExecError::with_kind(ErrorKind::Connection, error.message))?;
            let (base, _) = self.base.api.endpoint();
            let mut path = format!("/loki/api/v1/tail?query={}", encode(expression));
            if let Some(limit) = limit {
                path.push_str(&format!("&limit={limit}"));
            }
            let key =
                base64::engine::general_purpose::STANDARD.encode(uuid::Uuid::new_v4().as_bytes());
            let mut request = client
                .get(format!("{base}{path}"))
                .header(CONNECTION, "Upgrade")
                .header(UPGRADE, "websocket")
                .header(SEC_WEBSOCKET_VERSION, "13")
                .header(SEC_WEBSOCKET_KEY, &key);
            if let Some(value) = self.base.api.authorization() {
                request = request.header(AUTHORIZATION, value.clone());
            }
            if let Some((name, value)) = self.base.api.header() {
                request = request.header(name.clone(), value.clone());
            }
            let response = request.send().await.map_err(http::network_error)?;
            // A success of the upgrade is 101, which is not in the range of a success.
            if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS {
                return Err(refusal(response).await);
            }
            let expected =
                tokio_tungstenite::tungstenite::handshake::derive_accept_key(key.as_bytes());
            if response
                .headers()
                .get(SEC_WEBSOCKET_ACCEPT)
                .and_then(|value| value.to_str().ok())
                != Some(expected.as_str())
            {
                return Err(ExecError::with_kind(
                    ErrorKind::Connection,
                    text::LOKI_BAD_ANSWER,
                ));
            }
            let upgraded = response
                .upgrade()
                .await
                .map_err(|error| http::network_error(error.without_url()))?;
            let mut config = WebSocketConfig::default();
            config.max_message_size = Some(sink.memory_limit());
            config.max_frame_size = Some(
                config
                    .max_frame_size
                    .unwrap_or(usize::MAX)
                    .min(sink.memory_limit()),
            );
            let socket =
                WebSocketStream::from_raw_socket(upgraded, Role::Client, Some(config)).await;
            Ok::<_, ExecError>(socket)
        };
        let mut socket = tokio::select! {
            biased;
            () = stop.cancelled() => return Ok(None),
            result = prepared => result?,
        };
        loop {
            tokio::select! {
                biased;
                () = stop.cancelled() => {
                    // A server that stops reading cannot hold the stop: the close has
                    // a short limit, and then the socket drops.
                    let close = socket.close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: "".into(),
                    }));
                    let _ = tokio::time::timeout(TAIL_CLOSE_LIMIT, close).await;
                    return Ok(None);
                }
                message = socket.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        let limit = sink.memory_limit();
                        let frame = api::decode_json(text.as_bytes(), limit, MESSAGES)?;
                        // Each row copies the labels of its stream. Limit the expanded rows too.
                        let mut remaining = limit;
                        if frame.get("dropped_entries").and_then(Value::as_array).is_some_and(|entries| !entries.is_empty()) {
                            sink.notice(MessageLevel::Warning, crate::text::LOKI_TAIL_DROPPED.to_owned()).await;
                        }
                        for stream in frame
                            .get("streams")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                        {
                            let labels = stream
                                .get("stream")
                                .and_then(Value::as_object)
                                .map_or_else(String::new, label_pairs);
                            for line in stream.get("values").and_then(Value::as_array).into_iter().flatten() {
                                if stop.is_cancelled() {
                                    break;
                                }
                                let [time, line] = log_cells(line);
                                let row = grids::row(&[time, line, Cell::Text(labels.clone())]);
                                remaining = remaining.checked_sub(row_cost(&row)).ok_or_else(|| {
                                    ExecError::with_kind(ErrorKind::Resource, text::LOKI_TOO_LARGE)
                                })?;
                                if sink.push(row).await != Flow::Continue {
                                    return Ok(None);
                                }
                            }
                        }
                        // A live result shows each frame. The rows do not wait for a batch.
                        sink.flush().await;
                    }
                    Some(Ok(Message::Close(frame))) => {
                        // Answer the close frame, so the close handshake of the two sides ends.
                        let _ = socket.close(None).await;
                        if let Some(frame) = frame
                            && !matches!(frame.code, CloseCode::Normal | CloseCode::Away)
                        {
                            return Err(ExecError::with_kind(
                                ErrorKind::Other,
                                text::loki_tail_closed(frame.code.into(), frame.reason.as_str()),
                            ));
                        }
                        break;
                    }
                    None => break,
                    Some(Ok(_)) => {}
                    Some(Err(SocketError::ConnectionClosed)) => break,
                    Some(Err(error)) => return Err(socket_error(error)),
                }
            }
        }
        sink.notice(MessageLevel::Info, text::LOKI_TAIL_ENDED.to_owned())
            .await;
        Ok(None)
    }
}
