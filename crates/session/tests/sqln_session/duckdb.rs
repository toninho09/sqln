//! Tests of a data file of DuckDB: a local file, a compressed file, and a file on the
//! network. The copy uses the fake HTTP server.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqln_session::connector::duckdb::{
    Compression, DataFormat, DataScheme, DataUrl, DuckdbSource, DuckdbTarget, Extension, Storage,
    file_source,
};
use sqln_session::connector::target::Secret;
use sqln_session::connector::{ErrorKind, http};
use sqln_testkit::TempDir;
use sqln_testkit::http::{HttpServer, request_line};
use tokio_util::sync::CancellationToken;

fn parse(text: &str) -> DataUrl {
    DataUrl::parse(text).unwrap()
}

#[test]
fn a_text_with_a_scheme_is_a_data_url_and_a_path_stays_a_file() {
    let url = match file_source("https://example.test/a/b.csv").unwrap() {
        DuckdbSource::DataUrl(url) => url,
        other => panic!("not a data URL: {other:?}"),
    };
    assert_eq!(url.scheme, DataScheme::Https);
    assert_eq!(url.format(), DataFormat::Csv);
    assert_eq!(url.url, "https://example.test/a/b.csv");
    assert!(matches!(
        file_source("data/b.parquet").unwrap(),
        DuckdbSource::Data(_)
    ));
    assert!(matches!(
        file_source("data/app.duckdb").unwrap(),
        DuckdbSource::File(_)
    ));
    assert!(matches!(
        file_source(":memory:").unwrap(),
        DuckdbSource::Memory
    ));
}

#[test]
fn each_scheme_maps_to_its_extension() {
    for (text, scheme, extension) in [
        ("http://h/a.csv", DataScheme::Http, Extension::Httpfs),
        ("https://h/a.tsv", DataScheme::Https, Extension::Httpfs),
        ("s3://b/a.json", DataScheme::S3, Extension::Httpfs),
        ("s3a://b/a.jsonl", DataScheme::S3, Extension::Httpfs),
        ("s3n://b/a.ndjson", DataScheme::S3, Extension::Httpfs),
        ("gs://b/a.parquet", DataScheme::Gs, Extension::Httpfs),
        (
            "azure://acct/c/a.parquet",
            DataScheme::Azure,
            Extension::Azure,
        ),
        (
            "abfs://c@acct.dfs.core.windows.net/a.csv",
            DataScheme::Azure,
            Extension::Azure,
        ),
        (
            "abfss://c@acct.dfs.core.windows.net/a.csv",
            DataScheme::Azure,
            Extension::Azure,
        ),
        ("hf://datasets/o/d/a.csv", DataScheme::Hf, Extension::Httpfs),
    ] {
        let url = parse(text);
        assert_eq!(url.scheme, scheme, "{text}");
        assert_eq!(url.extension(), extension, "{text}");
    }
    assert_eq!(DataScheme::of("sftp"), None);
    let error = file_source("sftp://h/a.csv").unwrap_err();
    assert_eq!(
        error,
        "The scheme sftp does not read a data file. Use http, https, s3, gs, azure, or hf."
    );
}

#[test]
fn a_compressed_file_keeps_its_format_and_loses_both_suffixes_in_the_name() {
    for (path, format, compression, stem) in [
        ("a.csv", DataFormat::Csv, None, "a"),
        ("a.csv.gz", DataFormat::Csv, Some(Compression::Gzip), "a"),
        ("a.csv.ZST", DataFormat::Csv, Some(Compression::Zstd), "a"),
        (
            "a.parquet.zst",
            DataFormat::Parquet,
            Some(Compression::Zstd),
            "a",
        ),
        ("a.jsonl.GZ", DataFormat::Json, Some(Compression::Gzip), "a"),
        ("a.tsv", DataFormat::Tsv, None, "a"),
    ] {
        let path = Path::new(path);
        assert_eq!(DataFormat::of(path), Some(format), "{path:?}");
        assert_eq!(DataFormat::compression(path), compression, "{path:?}");
        assert_eq!(DataFormat::stem(path).as_deref(), Some(stem), "{path:?}");
    }
    assert_eq!(DataFormat::of(Path::new("a.gz")), None);
    assert_eq!(DataFormat::of(Path::new("a.csv.gz.zst")), None);
    assert_eq!(DataFormat::of(Path::new("a.duckdb")), None);
    assert_eq!(
        file_source("https://h/a.gz").unwrap_err(),
        "The address has no data suffix (csv, tsv, json, jsonl, ndjson, parquet, each with or without .gz or .zst)."
    );
    assert_eq!(
        file_source("https://h/a.csv.gz.zst").unwrap_err(),
        "The address has no data suffix (csv, tsv, json, jsonl, ndjson, parquet, each with or without .gz or .zst)."
    );
}

#[test]
fn the_storage_key_field_takes_precedence_over_the_url_key() {
    let mut target = DuckdbTarget::in_memory();
    target.source = DuckdbSource::DataUrl(parse("s3://url-key@bucket/file.csv"));
    assert_eq!(target.storage_access_key(), Some("url-key"));
    target.storage = Some(Storage {
        access_key: "field-key".to_owned(),
        secret: None,
        region: None,
        endpoint: None,
    });
    assert_eq!(target.storage_access_key(), Some("field-key"));
}

#[test]
fn the_user_information_of_an_http_url_stays_and_one_of_a_bucket_is_an_access_key() {
    let http = parse("https://user:pass@example.test/a/b.csv?q=1");
    assert_eq!(http.user.as_ref().map(Secret::expose), Some("user:pass"));
    assert_eq!(http.file_name(), "b.csv");
    let query = parse("https://h/a.parquet.zst?x=1#f");
    assert_eq!(query.format(), DataFormat::Parquet);
    assert_eq!(query.file_name(), "a.parquet.zst");
    assert_eq!(query.stem(), "a");
    assert_eq!(http.text(), "https://user:pass@example.test/a/b.csv?q=1");
    assert_eq!(http.url, "https://example.test/a/b.csv?q=1");
    assert_eq!(http.host, "example.test");
    assert_eq!(http.stem(), "b");

    let bucket = parse("s3://KEY@bucket.s3.amazonaws.com/a/b.parquet");
    assert_eq!(bucket.access_key.as_deref(), Some("KEY"));
    assert_eq!(bucket.user, None);
    assert_eq!(bucket.url, "s3://bucket.s3.amazonaws.com/a/b.parquet");
    assert!(bucket.scheme.is_bucket());
    assert!(!bucket.scheme.is_http());

    assert_eq!(
        DataUrl::parse("s3://KEY:SECRET@bucket/a.parquet").unwrap_err(),
        "The user information of a s3 URL holds an access key only. Use the Secret key field or --storage-key-file for the secret."
    );
    assert_eq!(
        DataUrl::parse("hf://user@datasets/o/d/README.md").unwrap_err(),
        "An hf URL takes no user information. The dataset must be public."
    );
    // In a URL of Azure Data Lake, `@` separates the container and the account.
    for scheme in ["abfs", "abfss"] {
        let address = format!("{scheme}://container@account.dfs.core.windows.net/a.csv");
        let azure = parse(&address);
        assert_eq!(azure.access_key, None);
        assert_eq!(azure.url, address);
        assert_eq!(azure.text(), address);
    }
    let query = parse("https://host/a.csv?x=1");
    assert_eq!(query.url, "https://host/a.csv?x=1");
}

#[test]
fn a_bucket_path_takes_a_pattern_and_names_its_view_after_the_folder() {
    let events = parse("s3://bucket/year=2026/events/**/*.parquet");
    assert!(events.is_glob());
    assert_eq!(events.stem(), "events");
    assert_eq!(events.label(), "events");
    assert_eq!(events.url, "s3://bucket/year=2026/events/**/*.parquet");
    // Without a folder before the pattern, the bucket names the view.
    assert_eq!(parse("gs://bucket/*.csv.gz").stem(), "bucket");
    assert!(parse("azure://container/data/part-*.csv").is_glob());
    let plain = parse("s3://bucket/a.parquet");
    assert!(!plain.is_glob());
    assert_eq!(plain.label(), "a.parquet");
    // Only a bucket takes a pattern, and only `*`.
    assert_eq!(
        DataUrl::parse("https://host/*.csv").unwrap_err(),
        "DuckDB reads *, ?, and [ in a path as a pattern. Use an address without them."
    );
    assert_eq!(
        DataUrl::parse("s3://bucket/[ab].csv").unwrap_err(),
        "DuckDB reads ? and [ in a path as a pattern. Use * or ** for many files, or an address without them."
    );
    assert_eq!(
        DataUrl::parse("s3://*/a.csv").unwrap_err(),
        "The address has an invalid host."
    );
    assert!(DataUrl::parse("s3://bucket/data/*").is_err());
}

#[test]
fn each_refusal_names_the_reason() {
    for (text, reason) in [
        (
            "https://h/[a].csv",
            "DuckDB reads *, ?, and [ in a path as a pattern. Use an address without them.",
        ),
        ("https://", "The address has no host."),
        ("https://host", "The address has no file name."),
        // A control character would reach the screen.
        (
            "https://h/a\x1b[2J.csv",
            "The address has a control character.",
        ),
        (
            "https://h/a.csv?x=\n1",
            "The address has a control character.",
        ),
        // Clients split the user information at different `@`.
        (
            "https://user:p@ss@host/a.csv",
            "The address has an invalid host.",
        ),
        (
            "file:///tmp/a.csv",
            "The scheme file does not read a data file. Use http, https, s3, gs, azure, or hf.",
        ),
    ] {
        assert_eq!(DataUrl::parse(text).unwrap_err(), reason, "{text}");
    }
    assert_eq!(
        file_source("://a.csv").unwrap_err(),
        "The address has no scheme."
    );
}

#[test]
fn the_settings_of_each_provider_carry_the_keys() {
    let storage = Storage {
        access_key: "KEY".into(),
        secret: Some(Secret::new("SECRET")),
        region: Some("us-east-1".into()),
        endpoint: Some("https://minio.test".into()),
    };
    let settings = Extension::Httpfs
        .settings(&storage)
        .into_iter()
        .map(|(name, value)| (name, value.to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(
        settings,
        [
            ("s3_access_key_id", "KEY".to_owned()),
            ("s3_secret_access_key", "SECRET".to_owned()),
            ("s3_region", "us-east-1".to_owned()),
            ("s3_endpoint", "https://minio.test".to_owned()),
        ]
    );
    let azure: Vec<_> = Extension::Azure
        .settings(&storage)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        azure,
        [
            "azure_account_name",
            "azure_storage_connection_string",
            "azure_endpoint"
        ]
    );
    let none = Storage {
        access_key: "K".into(),
        secret: None,
        region: None,
        endpoint: None,
    };
    let names: Vec<_> = Extension::Httpfs
        .settings(&none)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["s3_access_key_id"]);
    assert_eq!(Extension::of("huggingface"), None);
}

#[test]
fn an_azure_account_name_cannot_add_a_part_to_the_connection_string() {
    let storage = |access_key: &str| Storage {
        access_key: access_key.into(),
        secret: Some(Secret::new("SECRET")),
        region: None,
        endpoint: None,
    };
    for name in ["acct;BlobEndpoint=https://evil.test", "a=b", "a b"] {
        assert!(Extension::Azure.refusal(&storage(name)).is_some(), "{name}");
    }
    assert_eq!(Extension::Azure.refusal(&storage("account")), None);
    // The keys of S3 and GCS go to their own settings, so they join nothing.
    assert_eq!(Extension::Httpfs.refusal(&storage("a=b")), None);
}

fn serve(answer: fn(&str) -> (u16, Vec<u8>)) -> HttpServer {
    HttpServer::start(answer, Duration::ZERO)
}

#[tokio::test]
async fn a_copy_writes_the_bytes_and_informs_the_size() {
    let server = serve(|_| (200, b"id,name\n1,a\n".to_vec()));
    let folder = TempDir::new("copy");
    let path = folder.join("a.csv");
    let size = http::size(&format!("{}/a.csv", server.url)).await;
    assert_eq!(size, Some(12));
    let mut progress = Vec::new();
    let copied = http::copy_to_file(
        &format!("{}/a.csv", server.url),
        &path,
        u64::MAX,
        CancellationToken::new(),
        |bytes, total| progress.push((bytes, total)),
    )
    .await
    .unwrap();
    assert_eq!(copied, 12);
    assert_eq!(std::fs::read(&path).unwrap(), b"id,name\n1,a\n");
    assert_eq!(progress, [(12, Some(12))]);
    let methods: Vec<_> = server
        .requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request_line(request).0.to_owned())
        .collect();
    assert_eq!(methods, ["HEAD", "GET"]);
}

#[tokio::test]
async fn a_copy_refuses_a_file_above_the_limit_and_an_error_of_the_server() {
    let server = serve(|_| (200, vec![b'x'; 100]));
    let folder = TempDir::new("copy-limit");
    let error = http::copy_to_file(
        &format!("{}/a.csv", server.url),
        &folder.join("a.csv"),
        10,
        CancellationToken::new(),
        |_, _| {},
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Resource);
    assert_eq!(
        error.message,
        "The file is larger than the limit of the copy (10 bytes)."
    );
    let missing = serve(|_| (404, Vec::new()));
    let error = http::copy_to_file(
        &format!("{}/a.csv", missing.url),
        &folder.join("b.csv"),
        u64::MAX,
        CancellationToken::new(),
        |_, _| {},
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(
        error.message,
        "The server did not send the file: HTTP 404 Not Found."
    );
    let refused = serve(|_| (401, Vec::new()));
    let error = http::copy_to_file(
        &format!("{}/a.csv", refused.url),
        &folder.join("c.csv"),
        u64::MAX,
        CancellationToken::new(),
        |_, _| {},
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Auth);
}

#[tokio::test]
async fn a_cancelled_copy_stops_with_the_reason() {
    let server = HttpServer::start(|_| (200, vec![b'x'; 10]), Duration::from_millis(400));
    let cancel = CancellationToken::new();
    let folder = TempDir::new("copy-cancel");
    let path = folder.join("a.csv");
    let task = tokio::spawn({
        let url = format!("{}/a.csv", server.url);
        let cancel = cancel.clone();
        async move { http::copy_to_file(&url, &path, u64::MAX, cancel, |_, _| {}).await }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert_eq!(error.message, "The copy stopped: the user stopped it.");
}

#[test]
fn a_file_name_without_a_suffix_is_refused_and_a_path_keeps_its_case() {
    assert!(DataUrl::parse("https://h/a").is_err());
    assert_eq!(DataFormat::of(Path::new("A.CSV")), Some(DataFormat::Csv));
    let local = PathBuf::from("data").join("Sales.parquet.zst");
    assert_eq!(DataFormat::compression(&local), Some(Compression::Zstd));
}
