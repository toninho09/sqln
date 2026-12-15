//! A minimal XLSX workbook: one sheet, rows written as XML inside a ZIP stream.
//! The output needs `Write + Seek`, so the zip central directory stays out of memory.

use std::io::{self, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::grid::{Value, hex};
use crate::sql::literal::is_number;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs></styleSheet>"#;

const SHEET_OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#;

const SHEET_CLOSE: &str = "</sheetData></worksheet>";

pub(crate) struct XlsxSink<W: Write + Seek> {
    zip: ZipWriter<W>,
    row: usize,
}

impl<W: Write + Seek + Send> XlsxSink<W> {
    pub(crate) fn new(
        writer: W,
        columns: &[String],
        header: bool,
        sheet: &str,
    ) -> io::Result<Self> {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(writer);
        let name = sanitize_sheet(sheet);
        let workbook = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
        );
        part(&mut zip, "[Content_Types].xml", CONTENT_TYPES, options)?;
        part(&mut zip, "_rels/.rels", RELS, options)?;
        part(&mut zip, "xl/workbook.xml", &workbook, options)?;
        part(
            &mut zip,
            "xl/_rels/workbook.xml.rels",
            WORKBOOK_RELS,
            options,
        )?;
        part(&mut zip, "xl/styles.xml", STYLES, options)?;
        zip.start_file("xl/worksheets/sheet1.xml", options)
            .map_err(zip_error)?;
        zip.write_all(SHEET_OPEN.as_bytes())?;
        let mut sink = Self { zip, row: 0 };
        if header {
            let names = columns.iter().map(|name| Value::Text(name.as_str()));
            sink.write_row(names, true)?;
        }
        Ok(sink)
    }

    pub(crate) fn push<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        self.write_row(row, false)
    }

    fn write_row<'a>(
        &mut self,
        row: impl Iterator<Item = Value<'a>>,
        header: bool,
    ) -> io::Result<()> {
        self.row += 1;
        let number = self.row;
        write!(self.zip, "<row r=\"{number}\">")?;
        for (index, value) in row.enumerate() {
            let reference = format!("{}{number}", column_name(index));
            match value {
                Value::Null => {}
                Value::Binary(bytes) => {
                    write_text(&mut self.zip, &reference, &hex(&bytes), header)?;
                }
                Value::Number(text) if is_number(text) => {
                    write!(self.zip, "<c r=\"{reference}\"><v>{text}</v></c>")?;
                }
                Value::Text(text) | Value::Number(text) => {
                    write_text(&mut self.zip, &reference, text, header)?;
                }
            }
        }
        self.zip.write_all(b"</row>")
    }

    pub(crate) fn finish(mut self) -> io::Result<W> {
        self.zip.write_all(SHEET_CLOSE.as_bytes())?;
        self.zip.finish().map_err(zip_error)
    }
}

fn part<W: Write + Seek + Send>(
    zip: &mut ZipWriter<W>,
    name: &str,
    content: &str,
    options: SimpleFileOptions,
) -> io::Result<()> {
    zip.start_file(name, options).map_err(zip_error)?;
    zip.write_all(content.as_bytes())
}

fn write_text(out: &mut impl Write, reference: &str, text: &str, header: bool) -> io::Result<()> {
    let style = if header { " s=\"1\"" } else { "" };
    write!(
        out,
        "<c r=\"{reference}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        xml_text(text)
    )
}

fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(ch),
            ch if (ch as u32) < 0x20 => out.push('\u{fffd}'),
            ch => out.push(ch),
        }
    }
    out
}

fn sanitize_sheet(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|ch| !matches!(ch, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
        .take(31)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "Sheet1".to_owned()
    } else {
        xml_text(name)
    }
}

fn column_name(mut index: usize) -> String {
    index += 1;
    let mut name = Vec::new();
    while index > 0 {
        let rest = (index - 1) % 26;
        name.push(char::from(b'A' + rest as u8));
        index = (index - 1) / 26;
    }
    name.into_iter().rev().collect()
}

fn zip_error(error: zip::result::ZipError) -> io::Error {
    io::Error::other(error.to_string())
}
