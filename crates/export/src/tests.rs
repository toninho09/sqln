//! The end of an export file after a failed write: the file keeps its rows and its
//! lock until the user chooses.

use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Duration;

use arrow_array::{
    Array, BinaryArray, BooleanArray, Date32Array, Decimal128Array, Float64Array, Int64Array,
    RecordBatchReader, StringArray, TimestampMicrosecondArray,
};
use arrow_schema::{DataType, TimeUnit};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use sqln_testkit::TempDir;

use super::{Encoder, ExportFormat, ExportOptions, ExportWriter};
use crate::grid::Value;
use crate::store::file;

fn encode(options: ExportOptions, columns: &[String], rows: &[Vec<Value<'_>>]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut encoder = Encoder::new(&mut out, options);
        encoder.start(columns).unwrap();
        for row in rows {
            encoder.row(row.iter().copied()).unwrap();
        }
        encoder.finish().unwrap();
    }
    out.into_inner()
}

fn text(value: &str) -> Value<'_> {
    Value::Text(value)
}

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Creates a writer whose file takes `room` bytes, then fails as a full disk does.
fn writer_with_room(destination: &Path, room: usize) -> ExportWriter {
    let options = ExportOptions {
        format: ExportFormat::Csv,
        ..ExportOptions::default()
    };
    let writer = ExportWriter::create(destination, options).unwrap();
    if let Some(encoder) = writer.state().encoder.as_mut()
        && let Some(out) = encoder.stream_mut()
    {
        out.get_mut().room = Some(room);
    }
    writer
}

fn temporaries(folder: &Path) -> usize {
    fs::read_dir(folder)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".tmp")
        })
        .count()
}

/// Returns true when the cleanup of another export keeps the file.
fn kept_by_the_cleanup(folder: &Path) -> bool {
    file::remove_orphan_temporaries(folder, Duration::ZERO);
    temporaries(folder) == 1
}

#[test]
fn a_failed_write_stops_the_rows_and_keeps_the_file_locked() {
    let base = TempDir::new("export-write");
    let destination = base.join("out.csv");
    let writer = writer_with_room(&destination, 1000);
    writer.start(&["a".to_owned()]);
    let long = "x".repeat(1024);
    let written = (0..10_000)
        .take_while(|_| writer.write_row([Value::Text(&long)].into_iter()))
        .count();
    assert!(written < 10_000, "the full disk stops the rows");
    assert!(
        writer
            .error()
            .is_some_and(|error| error.contains("no space"))
    );
    writer.seal();
    assert!(kept_by_the_cleanup(&base));
    writer.promote_new(&destination).unwrap();
    assert!(destination.exists());
    assert_eq!(temporaries(&base), 0);
}

#[test]
fn a_failed_flush_at_the_seal_keeps_the_file_locked() {
    // Regression: the seal closed the file after a failed flush, so the cleanup of
    // another export removed the part while its question waited.
    let base = TempDir::new("export-flush");
    let destination = base.join("out.csv");
    let writer = writer_with_room(&destination, 0);
    writer.start(&["a".to_owned()]);
    assert!(writer.write_row([Value::Text("1")].into_iter()));
    writer.seal();
    assert!(
        writer
            .error()
            .is_some_and(|error| error.contains("no space"))
    );
    assert!(kept_by_the_cleanup(&base));
    writer.discard();
    assert_eq!(temporaries(&base), 0);
}

#[test]
fn a_failed_name_keeps_the_file_locked() {
    let base = TempDir::new("export-name");
    let destination = base.join("out.csv");
    fs::write(&destination, "other").unwrap();
    let writer = writer_with_room(&destination, usize::MAX);
    writer.start(&["a".to_owned()]);
    assert!(writer.write_row([Value::Text("1")].into_iter()));
    assert!(writer.promote_new(&destination).is_err());
    assert_eq!(fs::read_to_string(&destination).unwrap(), "other");
    assert!(kept_by_the_cleanup(&base));
    writer.promote(&destination).unwrap();
    assert_eq!(fs::read_to_string(&destination).unwrap(), "a\n1\n");
}

#[test]
fn markdown_keeps_cells_on_one_line_and_separates_result_sets() {
    let options = ExportOptions {
        format: ExportFormat::Markdown,
        null: "NULL",
        ..ExportOptions::default()
    };
    let columns = named(&["name", "note|bold"]);
    let rows = vec![
        vec![text("a|b"), Value::Null],
        vec![text("line\nnext"), Value::binary(&[0x00, 0xff])],
    ];
    let bytes = encode(options, &columns, &rows);
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "| name | note\\|bold |\n| --- | --- |\n| a\\|b | NULL |\n| line next | 0x00FF |\n"
    );

    let options = ExportOptions {
        format: ExportFormat::Markdown,
        ..ExportOptions::default()
    };
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut encoder = Encoder::new(&mut out, options);
        encoder.start_set(&named(&["a"])).unwrap();
        encoder.row([text("1")].into_iter()).unwrap();
        encoder.start_set(&named(&["b"])).unwrap();
        encoder.row([text("2")].into_iter()).unwrap();
        encoder.finish().unwrap();
    }
    assert_eq!(
        String::from_utf8(out.into_inner()).unwrap(),
        "| a |\n| --- |\n| 1 |\n\n| b |\n| --- |\n| 2 |\n"
    );
}

#[test]
fn parquet_keeps_text_numbers_nulls_and_bytes() {
    let base = TempDir::new("export-parquet");
    let path = base.join("out.parquet");
    let options = ExportOptions {
        format: ExportFormat::Parquet,
        types: vec![
            Some("bigint".to_owned()),
            Some("text".to_owned()),
            Some("bytea".to_owned()),
        ],
        ..ExportOptions::default()
    };
    let columns = named(&["id", "name", "data"]);
    let rows = vec![
        vec![
            Value::Number("1"),
            text("alpha"),
            Value::binary(&[0x00, 0xff]),
        ],
        vec![Value::Number("2"), Value::Null, Value::binary(&[0x41])],
    ];
    let bytes = encode(options, &columns, &rows);
    assert_eq!(&bytes[..4], b"PAR1");
    fs::write(&path, bytes).unwrap();
    let builder = ParquetRecordBatchReaderBuilder::try_new(fs::File::open(&path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let schema = builder.schema().clone();
    assert_eq!(schema.field(0).data_type(), &DataType::Int64);
    assert_eq!(schema.field(1).data_type(), &DataType::Utf8);
    assert_eq!(schema.field(2).data_type(), &DataType::Binary);
    let batches = builder.collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!(batch.num_rows(), 2);
    let ids = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .unwrap();
    assert_eq!(ids.value(0), 1);
    assert_eq!(ids.value(1), 2);
    let names = batch
        .column(1)
        .as_any()
        .downcast_ref::<StringArray>()
        .unwrap();
    assert_eq!(names.value(0), "alpha");
    assert!(names.is_null(1));
    let data = batch
        .column(2)
        .as_any()
        .downcast_ref::<BinaryArray>()
        .unwrap();
    assert_eq!(data.value(0), &[0x00, 0xff]);
    assert_eq!(data.value(1), &[0x41]);
}

#[test]
fn parquet_writes_decimal_and_keeps_undeclared_numbers_as_text() {
    let base = TempDir::new("export-parquet-numeric");
    let path = base.join("out.parquet");
    let options = ExportOptions {
        format: ExportFormat::Parquet,
        types: vec![
            Some("numeric(10,2)".to_owned()),
            None,
            Some("double precision".to_owned()),
        ],
        ..ExportOptions::default()
    };
    let columns = named(&["amount", "count", "ratio"]);
    let rows = vec![
        vec![
            Value::Number("12.5"),
            Value::Number("1"),
            Value::Number("1.5"),
        ],
        vec![
            Value::Number("12.50"),
            Value::Number("2"),
            Value::Number("2.25"),
        ],
        // Regression: a zero with a large exponent overflowed and failed.
        vec![
            Value::Number("0E50"),
            Value::Number("3"),
            Value::Number("3.5"),
        ],
    ];
    let bytes = encode(options, &columns, &rows);
    fs::write(&path, bytes).unwrap();
    let builder = ParquetRecordBatchReaderBuilder::try_new(fs::File::open(&path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let schema = builder.schema().clone();
    assert_eq!(schema.field(0).data_type(), &DataType::Decimal128(10, 2));
    assert_eq!(schema.field(1).data_type(), &DataType::Utf8);
    assert_eq!(schema.field(2).data_type(), &DataType::Float64);
    let batches = builder.collect::<Result<Vec<_>, _>>().unwrap();
    let batch = &batches[0];
    let amounts = batch
        .column(0)
        .as_any()
        .downcast_ref::<Decimal128Array>()
        .unwrap();
    assert_eq!(amounts.value(0), 1250);
    assert_eq!(amounts.value(1), 1250);
    assert_eq!(amounts.value(2), 0);
    let counts = batch
        .column(1)
        .as_any()
        .downcast_ref::<StringArray>()
        .unwrap();
    assert_eq!(counts.value(0), "1");
    assert_eq!(counts.value(1), "2");
    let ratios = batch
        .column(2)
        .as_any()
        .downcast_ref::<Float64Array>()
        .unwrap();
    assert_eq!(ratios.value(0), 1.5);
    assert_eq!(ratios.value(1), 2.25);
}

fn parquet_batch(types: &[&str], rows: &[Vec<Value<'_>>]) -> arrow_array::RecordBatch {
    let options = ExportOptions {
        format: ExportFormat::Parquet,
        types: types.iter().map(|ty| Some((*ty).to_owned())).collect(),
        ..ExportOptions::default()
    };
    let names = (0..types.len())
        .map(|index| format!("c{index}"))
        .collect::<Vec<_>>();
    let base = TempDir::new("export-parquet-types");
    let path = base.join("out.parquet");
    fs::write(&path, encode(options, &names, rows)).unwrap();
    let mut batches = ParquetRecordBatchReaderBuilder::try_new(fs::File::open(&path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    batches.next().unwrap().unwrap()
}

#[test]
fn parquet_types_booleans_dates_and_timestamps_of_each_driver() {
    let types = [
        "boolean",
        "date",
        "timestamp without time zone",
        "timestamptz",
        "Nullable(DateTime64(3))",
        "bigint unsigned",
        "LowCardinality(Nullable(UInt32))",
    ];
    let rows = vec![
        // PostgreSQL.
        vec![
            text("t"),
            text("2024-01-02"),
            text("2024-01-02 03:04:05.123"),
            text("2024-01-02 03:04:05.123+00"),
            Value::Null,
            Value::Null,
            Value::Null,
        ],
        // MySQL and ClickHouse.
        vec![
            Value::Number("0"),
            text("1970-01-01"),
            text("2024-01-02T03:04:05"),
            text("2024-01-02 00:04:05-03:00"),
            text("2024-01-02 03:04:05.5"),
            Value::Number("18446744073709551615"),
            Value::Number("4294967295"),
        ],
    ];
    let batch = parquet_batch(&types, &rows);
    let schema = batch.schema();
    let micros = |utc: bool| DataType::Timestamp(TimeUnit::Microsecond, utc.then(|| "UTC".into()));
    assert_eq!(schema.field(0).data_type(), &DataType::Boolean);
    assert_eq!(schema.field(1).data_type(), &DataType::Date32);
    assert_eq!(schema.field(2).data_type(), &micros(false));
    assert_eq!(schema.field(3).data_type(), &micros(true));
    assert_eq!(schema.field(4).data_type(), &micros(false));
    assert_eq!(schema.field(5).data_type(), &DataType::Decimal128(20, 0));
    assert_eq!(schema.field(6).data_type(), &DataType::Int64);
    let flags = batch
        .column(0)
        .as_any()
        .downcast_ref::<BooleanArray>()
        .unwrap();
    assert!(flags.value(0));
    assert!(!flags.value(1));
    let dates = batch
        .column(1)
        .as_any()
        .downcast_ref::<Date32Array>()
        .unwrap();
    assert_eq!(dates.value(0), 19_724);
    assert_eq!(dates.value(1), 0);
    let at = 1_704_164_645_000_000;
    let naive = batch
        .column(2)
        .as_any()
        .downcast_ref::<TimestampMicrosecondArray>()
        .unwrap();
    assert_eq!(naive.value(0), at + 123_000);
    assert_eq!(naive.value(1), at);
    let zoned = batch
        .column(3)
        .as_any()
        .downcast_ref::<TimestampMicrosecondArray>()
        .unwrap();
    assert_eq!(zoned.value(0), at + 123_000);
    assert_eq!(zoned.value(1), at);
    let big = batch
        .column(5)
        .as_any()
        .downcast_ref::<Decimal128Array>()
        .unwrap();
    assert_eq!(big.value(1), 18_446_744_073_709_551_615);
}

#[test]
fn a_value_that_its_declared_parquet_type_refuses_fails_with_a_hint() {
    for (ty, value) in [
        ("numeric(10,2)", "NaN"),
        ("date", "infinity"),
        ("timestamptz", "2024-01-02 03:04:05"),
        ("boolean", "maybe"),
    ] {
        let options = ExportOptions {
            format: ExportFormat::Parquet,
            types: vec![Some(ty.to_owned())],
            ..ExportOptions::default()
        };
        let mut out = Cursor::new(Vec::new());
        let mut encoder = Encoder::new(&mut out, options);
        encoder.start(&named(&["price"])).unwrap();
        encoder.row([text(value)].into_iter()).unwrap();
        let error = encoder.finish().unwrap_err().to_string();
        assert!(
            error.contains(&format!("Column price: {value} does not fit")),
            "{error}"
        );
        assert!(error.contains("CAST(price AS text)"), "{error}");
    }
}

#[test]
fn xlsx_is_a_zip_workbook_with_escaped_cells() {
    let options = ExportOptions {
        format: ExportFormat::Xlsx,
        table: "sales/2026".to_owned(),
        ..ExportOptions::default()
    };
    let columns = named(&["id", "name"]);
    let rows = vec![
        vec![Value::Number("1"), text("<a & b>")],
        vec![Value::Number("1.5"), Value::Null],
    ];
    let bytes = encode(options, &columns, &rows);
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut sheet = String::new();
    archive
        .by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet)
        .unwrap();
    assert!(
        sheet.contains(
            r#"<c r="A1" s="1" t="inlineStr"><is><t xml:space="preserve">id</t></is></c>"#
        )
    );
    assert!(sheet.contains(r#"<c r="A2"><v>1</v></c>"#));
    assert!(sheet.contains("&lt;a &amp; b&gt;"));
    assert!(sheet.contains(r#"<c r="A3"><v>1.5</v></c>"#));
    let mut workbook = String::new();
    archive
        .by_name("xl/workbook.xml")
        .unwrap()
        .read_to_string(&mut workbook)
        .unwrap();
    assert!(workbook.contains(r#"name="sales2026""#));
}

#[test]
fn xlsx_keeps_large_numbers_as_text_and_reports_cut_cells() {
    let options = ExportOptions {
        format: ExportFormat::Xlsx,
        ..ExportOptions::default()
    };
    let long = "x".repeat(40_000);
    let mut out = Cursor::new(Vec::new());
    let mut encoder = Encoder::new(&mut out, options);
    encoder.start(&named(&["id", "note"])).unwrap();
    encoder
        .row([Value::Number("12345678901234567890"), text(&long)].into_iter())
        .unwrap();
    encoder.finish().unwrap();
    assert_eq!(
        encoder.warnings(),
        ["1 cell was cut to 32,767 characters, the size of an Excel cell."]
    );
    drop(encoder);
    let mut archive = zip::ZipArchive::new(Cursor::new(out.into_inner())).unwrap();
    let mut sheet = String::new();
    archive
        .by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet)
        .unwrap();
    assert!(sheet.contains(
        r#"<c r="A2" t="inlineStr"><is><t xml:space="preserve">12345678901234567890</t></is></c>"#
    ));
    assert!(sheet.contains(&"x".repeat(32_767)));
    assert!(!sheet.contains(&"x".repeat(32_768)));
}

#[test]
fn a_binary_format_refuses_a_second_result_set() {
    for format in [ExportFormat::Parquet, ExportFormat::Xlsx] {
        let options = ExportOptions {
            format,
            ..ExportOptions::default()
        };
        let mut out = std::io::Cursor::new(Vec::new());
        let mut encoder = Encoder::new(&mut out, options);
        encoder.start_set(&named(&["a"])).unwrap();
        let error = encoder.start_set(&named(&["b"])).unwrap_err();
        assert!(error.to_string().contains("one result set"));
    }
}
