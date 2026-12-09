#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.
// Root of the test binary of sqln-lang. Each file in this folder is a mod below;
// scripts/check-test-files.sh enforces it.

mod elasticsearch;
mod kafka;
mod loki;
mod mongodb;
mod prometheus;
