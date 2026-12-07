#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.
// Root of the test binary of sqln-sql: SQL statements and structure queries. Each file
// in this folder is a mod below; scripts/check-test-files.sh enforces it.

mod cql;
mod elasticsearch;
mod literals;
mod loki;
mod mongodb;
mod prometheus;
mod properties;
mod read_only;
mod sql_statements;
mod structure;
