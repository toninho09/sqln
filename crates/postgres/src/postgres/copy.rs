//! `COPY ... TO STDOUT` and `COPY ... FROM STDIN` on the connection of the session.
//!
//! The server sends one `CopyData` message for each row of the text and CSV formats, so
//! one message is one row of the result. The rows of a `FROM STDIN` come from a file that
//! the user chose, in blocks, and a stop closes the copy before its end.

use super::*;
use bytes::Bytes;
use futures_util::SinkExt;
use tokio::io::AsyncReadExt;

use crate::grid::Binary;
use crate::sink::CopyInput;
use crate::sql::{CopyDirection, CopyStdio};
use crate::text;
use crate::{ErrorKind, StatementEnd};

/// The size of a block that the file sends.
const BLOCK: usize = 64 * 1024;

impl PostgresSession {
    /// Runs the `COPY` that `copy` describes, and answers like `run`.
    pub(super) async fn run_copy(
        &mut self,
        sql: &str,
        copy: CopyStdio,
        mut sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        if copy.direction == CopyDirection::Out && copy.binary {
            return Err(ExecError::new(text::COPY_REFUSED));
        }
        self.take_notices();
        let outcome = match copy.direction {
            CopyDirection::Out => self.copy_out(sql, copy, &mut sink).await.map(|()| None),
            CopyDirection::In => self.copy_in(sql, &mut sink).await.map(Some),
        };
        let notices = self.statement_notices();
        sink.notices(notices.texts, notices.more).await;
        let (rows, limit) = sink.finish().await;
        outcome.map(|changed| StatementEnd {
            rows,
            has_columns: changed.is_none(),
            changed,
            limit,
        })
    }

    /// Sends the rows of `COPY ... TO STDOUT` to the sink, in one column named `data`.
    async fn copy_out(
        &self,
        sql: &str,
        copy: CopyStdio,
        sink: &mut ResultSink,
    ) -> Result<(), ExecError> {
        crate::trace::observe(self.trace.clone(), sql, async {
            check_stop(sink)?;
            let stream = self
                .client
                .copy_out(sql)
                .await
                .map_err(|error| exec_error(&error, sql))?;
            let mut stream = pin!(stream);
            sink.set_typed_columns(vec![text::COPY_COLUMN.to_owned()], Vec::new())
                .await;
            let mut writer = RowWriter::default();
            let mut storing = true;
            let mut stopped_at_cap = false;
            loop {
                let chunk = match stream.try_next().await {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) => return Ok(()),
                    // The cancellation of the row cap is not an error of the statement.
                    Err(error)
                        if stopped_at_cap && error.code() == Some(&SqlState::QUERY_CANCELED) =>
                    {
                        return Ok(());
                    }
                    Err(error) => return Err(exec_error(&error, sql)),
                };
                if !storing {
                    continue;
                }
                writer.push(copy_value(&chunk));
                let flow = sink.push(writer.finish()).await;
                storing = flow == Flow::Continue;
                // A cancellation undoes the writes of a query, so only the copy of a table
                // cancels, and a transaction would end in an error state, so only a free
                // session does.
                if flow == Flow::Stop && copy.table && self.transaction == TransactionState::None {
                    stopped_at_cap = self.canceller().cancel().await.is_ok();
                }
            }
        })
        .await
    }

    /// Sends the file of the user to `COPY ... FROM STDIN` and returns the rows copied.
    async fn copy_in(&self, sql: &str, sink: &mut ResultSink) -> Result<u64, ExecError> {
        let Some(input) = sink.copy_input().cloned() else {
            return Err(ExecError::new(text::COPY_NEEDS_FILE));
        };
        check_stop(sink)?;
        let stop = sink.stop_token();
        crate::trace::observe(self.trace.clone(), sql, async move {
            let mut source = match input {
                CopyInput::File(path) => {
                    let file = tokio::fs::File::open(&path).await.map_err(|error| {
                        ExecError::new(text::copy_file_unreadable(&path, &error))
                    })?;
                    Source::File(file, path)
                }
                CopyInput::Bytes(bytes) => Source::Bytes(bytes, 0),
            };
            let target = self
                .client
                .copy_in::<_, Bytes>(sql)
                .await
                .map_err(|error| exec_error(&error, sql))?;
            let mut target = pin!(target);
            let mut block = vec![0_u8; BLOCK];
            loop {
                if stop.is_cancelled() {
                    // The drop of the copy tells the server to abort it.
                    return Err(ExecError::with_kind(
                        ErrorKind::Canceled,
                        text::COPY_STOPPED,
                    ));
                }
                let read = source.read(&mut block).await?;
                if read == 0 {
                    break;
                }
                target
                    .send(Bytes::copy_from_slice(&block[..read]))
                    .await
                    .map_err(|error| exec_error(&error, sql))?;
            }
            target
                .as_mut()
                .finish()
                .await
                .map_err(|error| exec_error(&error, sql))
        })
        .await
    }
}

/// One line of `COPY ... TO STDOUT`. Bytes that are not UTF-8 stay binary, so the
/// grid shows their hexadecimal bytes instead of replacing them.
fn copy_value(chunk: &[u8]) -> Value<'_> {
    let bytes = chunk.strip_suffix(b"\n").unwrap_or(chunk);
    match std::str::from_utf8(bytes) {
        Ok(line) => Value::Text(line),
        Err(_) => Value::Binary(Binary::new(bytes)),
    }
}

/// Where `COPY ... FROM STDIN` reads its data.
enum Source {
    File(tokio::fs::File, std::path::PathBuf),
    Bytes(std::sync::Arc<[u8]>, usize),
}

impl Source {
    /// Fills `block` with the next bytes and returns how many, or 0 at the end.
    async fn read(&mut self, block: &mut [u8]) -> Result<usize, ExecError> {
        match self {
            Source::File(file, path) => file
                .read(block)
                .await
                .map_err(|error| ExecError::new(text::copy_file_unreadable(path, &error))),
            Source::Bytes(bytes, at) => {
                let count = block.len().min(bytes.len() - *at);
                block[..count].copy_from_slice(&bytes[*at..*at + count]);
                *at += count;
                Ok(count)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_bytes_and_strips_only_the_line_break() {
        assert_eq!(copy_value(b"1\tx\n"), Value::Text("1\tx"));
        assert_eq!(
            copy_value(b"\xff\xfe\n"),
            Value::Binary(Binary::new(b"\xff\xfe"))
        );
    }
}
