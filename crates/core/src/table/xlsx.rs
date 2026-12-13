//! `.xlsx` in: every worksheet as rows of text and each cell's number format,
//! for 导入 Excel. Formulas are not translated — the result Excel cached is the
//! value; a formula cell saved without one is empty and counted.
//!
//! An `.xlsx` is a ZIP of XML; this reads the parts it needs (workbook, rels,
//! shared strings, styles, worksheets) and nothing else.

use super::{csv, field, model::*};
use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap};

/// What a cell's number format says about its column, beyond its text.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum CellKind {
    #[default]
    General,
    Text,
    Number {
        style: NumberStyle,
        precision: Option<u8>,
    },
    Percent {
        precision: Option<u8>,
    },
    Currency {
        symbol: &'static str,
        precision: Option<u8>,
    },
    Date {
        time: bool,
    },
}

/// One worksheet: rows (the first names the columns), each cell's kind, and how
/// many formula cells had no cached result.
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    pub kinds: Vec<Vec<CellKind>>,
    pub missing: usize,
}

/// Every worksheet of the workbook, in its order.
pub fn read(bytes: &[u8]) -> Result<Vec<Sheet>> {
    let zip = Zip::new(bytes).context("not an .xlsx (zip) file")?;
    let (sheets, date1904) = workbook(&zip).context("reading xl/workbook.xml")?;
    let shared = shared_strings(&zip);
    let styles = styles(&zip);
    let mut out = vec![];
    for (name, target) in sheets {
        let Some(xml) = zip.text(&target) else { continue };
        let (rows, kinds, missing) = worksheet(&xml, &shared, &styles, date1904).with_context(|| format!("reading {target}"))?;
        if rows.is_empty() { continue }
        out.push(Sheet { name, rows, kinds, missing });
    }
    if out.is_empty() { bail!("the workbook has no worksheet with data") }
    Ok(out)
}

/// A worksheet as a table (not yet in `base`): CSV import builds it, then the
/// cells' formats decide 日期, 百分比, 货币 and decimal places.
pub fn table(base: &mut Base, sheet: &Sheet) -> Table {
    let mut t = csv::import_rows(base, &sheet.name, sheet.rows.clone());
    for (ci, f) in t.fields.iter_mut().enumerate() {
        let kinds: Vec<CellKind> = sheet.kinds.iter().skip(1).filter_map(|r| r.get(ci).copied()).collect();
        let Some(kind) = dominant(&kinds) else { continue };
        match kind {
            CellKind::Date { time } => {
                f.ty = FieldType::Date;
                f.opts.date = DateFmt::Dash;
                f.opts.time = time;
            }
            CellKind::Percent { precision } => {
                f.ty = FieldType::Number;
                f.opts.style = NumberStyle::Percent;
                f.opts.precision = precision;
            }
            CellKind::Currency { symbol, precision } => {
                f.ty = FieldType::Currency;
                f.opts.currency = symbol.to_string();
                f.opts.precision = precision;
            }
            CellKind::Number { style, precision } => {
                if f.ty == FieldType::Number {
                    f.opts.style = style;
                    if precision.is_some() { f.opts.precision = precision; }
                }
            }
            CellKind::General | CellKind::Text => {}
        }
    }
    t
}

/// The kind at least half of the column's formatted cells agree on.
fn dominant(kinds: &[CellKind]) -> Option<CellKind> {
    let mut tally: Vec<(CellKind, usize)> = vec![];
    let mut named = 0usize;
    for k in kinds.iter().filter(|k| !matches!(k, CellKind::General | CellKind::Text)) {
        named += 1;
        match tally.iter_mut().find(|(x, _)| x == k) { Some((_, n)) => *n += 1, None => tally.push((*k, 1)) }
    }
    let non_empty = kinds.iter().filter(|k| !matches!(k, CellKind::General)).count().max(named);
    let (kind, n) = tally.into_iter().max_by_key(|(_, n)| *n)?;
    (named > 0 && n * 2 >= non_empty).then_some(kind)
}

// ------------------------------------------------------------------ ZIP

struct Entry {
    method: u16,
    compressed: usize,
    offset: usize,
}

struct Zip<'a> {
    data: &'a [u8],
    entries: HashMap<String, Entry>,
}

fn u16_at(d: &[u8], i: usize) -> Option<u16> { Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?)) }
fn u32_at(d: &[u8], i: usize) -> Option<u32> { Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?)) }

impl<'a> Zip<'a> {
    fn new(data: &'a [u8]) -> Result<Zip<'a>> {
        let start = data.len().saturating_sub(65_557);
        let eocd = (start..data.len().saturating_sub(3)).rev().find(|&i| data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or_else(|| anyhow!("no end-of-central-directory"))?;
        let count = u16_at(data, eocd + 10).ok_or_else(|| anyhow!("truncated zip"))? as usize;
        let mut at = u32_at(data, eocd + 16).ok_or_else(|| anyhow!("truncated zip"))? as usize;
        let mut entries = HashMap::new();
        for _ in 0..count {
            if data.get(at..at + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) { bail!("bad central directory") }
            let method = u16_at(data, at + 10).unwrap_or(0);
            let compressed = u32_at(data, at + 20).unwrap_or(0) as usize;
            let name_len = u16_at(data, at + 28).unwrap_or(0) as usize;
            let extra_len = u16_at(data, at + 30).unwrap_or(0) as usize;
            let comment_len = u16_at(data, at + 32).unwrap_or(0) as usize;
            let offset = u32_at(data, at + 42).unwrap_or(0) as usize;
            let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + name_len).unwrap_or(&[])).into_owned();
            entries.insert(name, Entry { method, compressed, offset });
            at += 46 + name_len + extra_len + comment_len;
        }
        Ok(Zip { data, entries })
    }

    fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.get(name)?;
        let d = self.data;
        if d.get(e.offset..e.offset + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) { return None }
        let name_len = u16_at(d, e.offset + 26)? as usize;
        let extra_len = u16_at(d, e.offset + 28)? as usize;
        let at = e.offset + 30 + name_len + extra_len;
        let comp = d.get(at..at + e.compressed)?;
        match e.method {
            0 => Some(comp.to_vec()),
            // raw deflate; a sheet that would inflate past 128 MB is refused
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(comp, 128 << 20).ok(),
            _ => None,
        }
    }

    fn text(&self, name: &str) -> Option<String> { Some(String::from_utf8_lossy(&self.bytes(name)?).into_owned()) }
}

// --------------------------------------------------------------- XML bits

fn attr(e: &BytesStart, wanted: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let local = key.rsplit(':').next().unwrap_or(&key);
        if local == wanted { return a.unescape_value().ok().map(|v| v.into_owned()) }
    }
    None
}

fn local_name(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name).into_owned();
    name.rsplit(':').next().unwrap_or(&name).to_string()
}

fn local(e: &BytesStart) -> String { local_name(e.name().as_ref()) }
fn local_end(e: &BytesEnd) -> String { local_name(e.name().as_ref()) }

/// Sheet names and their parts, plus the 1904 date system.
fn workbook(zip: &Zip) -> Result<(Vec<(String, String)>, bool)> {
    let xml = zip.text("xl/workbook.xml").ok_or_else(|| anyhow!("no xl/workbook.xml"))?;
    let rels = zip.text("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let mut targets: HashMap<String, String> = HashMap::new();
    let mut reader = Reader::from_str(&rels);
    reader.config_mut().trim_text(false);
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) if local(&e) == "Relationship" => {
                if let (Some(id), Some(t)) = (attr(&e, "Id"), attr(&e, "Target")) { targets.insert(id, t); }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut sheets = vec![];
    let mut date1904 = false;
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => match local(&e).as_str() {
                "workbookPr" => date1904 = matches!(attr(&e, "date1904").as_deref(), Some("1" | "true")),
                "sheet" => {
                    let name = attr(&e, "name").unwrap_or_else(|| "工作表".into());
                    // r:id in the file; producers that write a bare id too
                    let id = attr(&e, "id").or_else(|| e.attributes().flatten().find_map(|a| {
                        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                        k.ends_with(":id").then(|| a.unescape_value().ok().map(|v| v.into_owned())).flatten()
                    }));
                    if let Some(target) = id.and_then(|id| targets.get(&id).cloned()) {
                        let target = target.trim_start_matches('/');
                        let target = if target.starts_with("xl/") { target.to_string() } else { format!("xl/{target}") };
                        if target.contains("/worksheets/") { sheets.push((name, target)); }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((sheets, date1904))
}

fn shared_strings(zip: &Zip) -> Vec<String> {
    let Some(xml) = zip.text("xl/sharedStrings.xml") else { return vec![] };
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    while let Ok(ev) = reader.read_event() {
        match ev {
            Event::Start(e) if local(&e) == "si" => { cur.clear(); in_si = true; }
            Event::Start(e) if local(&e) == "t" && in_si => in_t = true,
            Event::End(e) if local_end(&e) == "t" => in_t = false,
            Event::End(e) if local_end(&e) == "si" => { out.push(std::mem::take(&mut cur)); in_si = false; }
            Event::Text(t) if in_t => { if let Ok(s) = t.unescape() { cur.push_str(&s); } }
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

struct Styles {
    /// Each `<xf>`'s number format id.
    xfs: Vec<u32>,
    /// Custom formats, by id.
    formats: HashMap<u32, String>,
}

impl Styles {
    fn kind(&self, xf: usize) -> CellKind {
        let id = self.xfs.get(xf).copied().unwrap_or(0);
        kind_for(id, self.formats.get(&id).map(String::as_str))
    }
}

fn styles(zip: &Zip) -> Styles {
    let Some(xml) = zip.text("xl/styles.xml") else { return Styles { xfs: vec![], formats: HashMap::new() } };
    let mut formats = HashMap::new();
    let mut xfs = vec![];
    let mut in_cell_xfs = false;
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    while let Ok(ev) = reader.read_event() {
        match ev {
            Event::Start(e) | Event::Empty(e) => match local(&e).as_str() {
                "numFmt" => {
                    if let (Some(id), Some(code)) = (attr(&e, "numFmtId").and_then(|s| s.parse().ok()), attr(&e, "formatCode")) { formats.insert(id, code); }
                }
                "cellXfs" => in_cell_xfs = true,
                "xf" if in_cell_xfs => xfs.push(attr(&e, "numFmtId").and_then(|s| s.parse().ok()).unwrap_or(0)),
                _ => {}
            },
            Event::End(e) if local_end(&e) == "cellXfs" => in_cell_xfs = false,
            Event::Eof => break,
            _ => {}
        }
    }
    Styles { xfs, formats }
}

fn kind_for(id: u32, custom: Option<&str>) -> CellKind {
    use CellKind::*;
    match id {
        0 => General,
        1 => Number { style: NumberStyle::Plain, precision: Some(0) },
        2 => Number { style: NumberStyle::Plain, precision: Some(2) },
        3 => Number { style: NumberStyle::Thousands, precision: Some(0) },
        4 => Number { style: NumberStyle::Thousands, precision: Some(2) },
        9 => Percent { precision: Some(0) },
        10 => Percent { precision: Some(2) },
        11 | 48 | 49 => Number { style: NumberStyle::Plain, precision: None },
        12 | 13 => Number { style: NumberStyle::Plain, precision: None },
        14..=17 => Date { time: false },
        18..=22 | 45..=47 => Date { time: true },
        37..=44 => Currency { symbol: "¥", precision: Some(2) },
        _ => custom.map(from_format).unwrap_or(General),
    }
}

/// A custom number format's code as a kind: 百分比, 货币, 日期/时间, 千分位, 小数位.
fn from_format(code: &str) -> CellKind {
    use CellKind::*;
    let c = strip_literals(code);
    let lower = c.to_ascii_lowercase();
    if c.contains('%') { return Percent { precision: decimals(&c) } }
    if let Some(symbol) = currency_symbol(&c) { return Currency { symbol, precision: decimals(&c) } }
    if lower.contains('y') || lower.contains('d') { return Date { time: has_time(&lower) } }
    if lower.contains('h') || lower.contains('s') { return Date { time: true } }
    if c.contains(',') { return Number { style: NumberStyle::Thousands, precision: decimals(&c) } }
    if c.contains('0') || c.contains('#') { return Number { style: NumberStyle::Plain, precision: decimals(&c) } }
    General
}

/// Quoted text and `[Red]`-style sections do not count as format letters.
fn strip_literals(code: &str) -> String {
    let mut out = String::new();
    let mut quote = false;
    let mut bracket = false;
    for ch in code.chars() {
        match ch {
            '"' => quote = !quote,
            '[' if !quote => bracket = true,
            ']' if bracket => bracket = false,
            _ if quote || bracket => {}
            _ => out.push(ch),
        }
    }
    out
}

fn currency_symbol(c: &str) -> Option<&'static str> {
    if c.contains('¥') || c.contains('￥') { Some("¥") }
    else if c.contains('$') { Some("$") }
    else if c.contains('€') { Some("€") }
    else if c.contains('£') { Some("£") }
    else { None }
}

fn has_time(lower: &str) -> bool { lower.contains('h') || lower.contains('s') || lower.contains(':') }

/// Digits shown after the point (`0.00` → 2, `0` → 0, general → none).
fn decimals(code: &str) -> Option<u8> {
    let first = code.split(';').next().unwrap_or(code);
    let (_, frac) = first.split_once('.')?;
    Some(frac.chars().take_while(|c| *c == '0' || *c == '#').count().min(9) as u8)
}

// ------------------------------------------------------------- worksheet

struct Cell {
    text: String,
    kind: CellKind,
}

fn worksheet(xml: &str, shared: &[String], styles: &Styles, date1904: bool) -> Result<(Vec<Vec<String>>, Vec<Vec<CellKind>>, usize)> {
    let mut rows: BTreeMap<u32, BTreeMap<u32, Cell>> = BTreeMap::new();
    let mut missing = 0usize;
    let mut at_col: Option<u32> = None;
    let mut row = 0u32;
    // the cell being read
    let mut cell: Option<(u32, u32, CellBuilder)> = None;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut mode = Mode::None;
    while let Ok(ev) = reader.read_event() {
        match ev {
            Event::Start(e) | Event::Empty(e) => match local(&e).as_str() {
                "row" => {
                    row = attr(&e, "r").and_then(|s| s.parse().ok()).unwrap_or(row + 1);
                    at_col = None;
                }
                "c" => {
                    let (r, c) = attr(&e, "r").and_then(|s| cell_pos(&s)).unwrap_or((row, at_col.map_or(0, |c| c + 1)));
                    at_col = Some(c);
                    row = r;
                    let style = attr(&e, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                    let t = attr(&e, "t");
                    cell = Some((r, c, CellBuilder { style, t, ..Default::default() }));
                    mode = Mode::None;
                }
                "v" => mode = Mode::Value,
                "f" => mode = Mode::Formula,
                "t" => mode = Mode::Text,
                _ => {}
            },
            Event::Text(t) => {
                if let (Some((_, _, b)), Ok(s)) = (cell.as_mut(), t.unescape()) {
                    match mode {
                        Mode::Value => b.value.push_str(&s),
                        Mode::Text => b.text.push_str(&s),
                        Mode::Formula => b.has_formula = true,
                        Mode::None => {}
                    }
                }
            }
            Event::End(e) => match local_end(&e).as_str() {
                "v" | "f" | "t" => mode = Mode::None,
                "c" => {
                    if let Some((r, c, b)) = cell.take()
                        && let Some(value) = b.finish(shared, styles, date1904, &mut missing) {
                        rows.entry(r).or_default().insert(c, value);
                    }
                    mode = Mode::None;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    // dense rows, empty ones dropped (as CSV import does), trailing cells trimmed
    let mut out_rows = vec![];
    let mut out_kinds = vec![];
    for (_, cells) in rows {
        let width = cells.iter().filter(|(_, c)| !c.text.is_empty()).map(|(c, _)| *c as usize + 1).max().unwrap_or(0);
        if width == 0 { continue }
        let mut line = vec![String::new(); width];
        let mut kinds = vec![CellKind::General; width];
        for (c, cell) in cells {
            if (c as usize) < width { line[c as usize] = cell.text; kinds[c as usize] = cell.kind; }
        }
        out_rows.push(line);
        out_kinds.push(kinds);
    }
    Ok((out_rows, out_kinds, missing))
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    None,
    Value,
    Formula,
    Text,
}

#[derive(Default)]
struct CellBuilder {
    style: usize,
    t: Option<String>,
    value: String,
    text: String,
    has_formula: bool,
}

impl CellBuilder {
    fn finish(self, shared: &[String], styles: &Styles, date1904: bool, missing: &mut usize) -> Option<Cell> {
        let kind = styles.kind(self.style);
        let t = self.t.as_deref();
        let value = self.value.trim();
        let (text, kind) = match t {
            Some("s") => {
                let i: usize = value.parse().ok()?;
                (shared.get(i).cloned().unwrap_or_default(), CellKind::Text)
            }
            Some("inlineStr") => (self.text.trim_end().to_string(), CellKind::Text),
            Some("str") => (value.to_string(), CellKind::Text),
            Some("b") => (if value == "1" { "1".into() } else { "0".into() }, CellKind::Text),
            Some("e") => (value.to_string(), CellKind::Text),
            Some("d") => (value.to_string(), CellKind::Date { time: value.contains('T') }),
            _ => {
                if value.is_empty() {
                    if self.has_formula { *missing += 1; }
                    return None
                }
                match kind {
                    CellKind::Date { time } => match serial_date(value, time, date1904) { Some(s) => (s, kind), None => (value.to_string(), CellKind::Text) },
                    _ => (value.to_string(), kind),
                }
            }
        };
        if text.is_empty() { return None }
        Some(Cell { text, kind })
    }
}

fn serial_date(v: &str, time: bool, date1904: bool) -> Option<String> {
    let n: f64 = v.parse().ok()?;
    let days = if date1904 { n + 1462.0 } else { n };
    let ms = ((days - 25_569.0) * 86_400_000.0).round() as i64;
    Some(field::format_date(ms, DateFmt::Dash, time))
}

/// `AB12` → (row 12, column 27).
fn cell_pos(r: &str) -> Option<(u32, u32)> {
    let split = r.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = r.split_at(split);
    let mut col = 0u32;
    for ch in letters.chars() {
        let v = ch.to_ascii_uppercase() as u32;
        if !(65..=90).contains(&v) { return None }
        col = col * 26 + (v - 64);
    }
    Some((digits.parse().ok()?, col.saturating_sub(1)))
}

// ------------------------------------------------------------------ writing

/// Every table of `base` (in the order given) as a worksheet of one `.xlsx`:
/// all columns and all records, values as they show, formulas and lookups as
/// their results, 日期 as dates. Headers are frozen and columns sized to fit.
pub fn write(base: &Base, tables: &[TableId]) -> Vec<u8> {
    // computed columns (公式, 查找引用, 自动编号, 时间) as this moment has them
    let mut doc = super::Doc::new(base.clone());
    let base = &mut doc.base;
    let mut formats = Formats::default();
    let mut sheets = vec![];
    let mut used = std::collections::HashSet::new();
    for tid in tables {
        let Some(t) = base.table(*tid) else { continue };
        let name = sheet_name(&t.name, &used);
        used.insert(name.to_lowercase());
        sheets.push((name, sheet_xml(base, t, &mut formats)));
    }
    if sheets.is_empty() { sheets.push(("数据表".into(), empty_sheet_xml())) }
    let sheets_xml: String = sheets.iter().enumerate().map(|(i, (name, _))| {
        format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", escape_xml(name), i + 1, i + 1)
    }).collect();
    let workbook = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{sheets_xml}</sheets></workbook>");
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for i in 0..sheets.len() {
        rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>", i + 1, i + 1));
    }
    rels.push_str("</Relationships>");
    let mut types = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    for i in 0..sheets.len() {
        types.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1));
    }
    types.push_str("</Types>");
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let styles = styles_xml(&formats);
    let mut zip = ZipWrite { out: vec![], central: vec![], count: 0 };
    zip.add("[Content_Types].xml", types.as_bytes());
    zip.add("_rels/.rels", root_rels.as_bytes());
    zip.add("xl/workbook.xml", workbook.as_bytes());
    zip.add("xl/_rels/workbook.xml.rels", rels.as_bytes());
    zip.add("xl/styles.xml", styles.as_bytes());
    for (i, (_, xml)) in sheets.iter().enumerate() {
        zip.add(&format!("xl/worksheets/sheet{}.xml", i + 1), xml.as_bytes());
    }
    zip.finish()
}

fn empty_sheet_xml() -> String { "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>".into() }

#[derive(Default)]
struct Formats {
    list: Vec<String>,
    ids: HashMap<String, usize>,
}

impl Formats {
    /// The cell style index for a number format code (2 + its place in `list`).
    fn style(&mut self, code: String) -> usize {
        if let Some(i) = self.ids.get(&code) { return 2 + i }
        let i = self.list.len();
        self.list.push(code.clone());
        self.ids.insert(code, i);
        2 + i
    }
}

fn styles_xml(f: &Formats) -> String {
    let mut num_fmts = String::new();
    for (i, code) in f.list.iter().enumerate() {
        num_fmts.push_str(&format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", 164 + i, escape_xml(code)));
    }
    let n = f.list.len();
    let mut xfs = String::from("<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" applyFont=\"1\"/>");
    for i in 0..n {
        xfs.push_str(&format!("<xf numFmtId=\"{}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" applyNumberFormat=\"1\"/>", 164 + i));
    }
    let num_fmts = if num_fmts.is_empty() { String::new() } else { format!("<numFmts count=\"{n}\">{num_fmts}</numFmts>") };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{num_fmts}<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{xfs}</cellXfs></styleSheet>", n + 2)
}

fn sheet_xml(base: &Base, t: &Table, formats: &mut Formats) -> String {
    let mut widths: Vec<usize> = t.fields.iter().map(|f| f.name.chars().count()).collect();
    let mut rows = String::new();
    rows.push_str("<row r=\"1\">");
    for (i, f) in t.fields.iter().enumerate() {
        rows.push_str(&format!("<c r=\"{}\" s=\"1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", cell_ref(i, 0), escape_xml(&f.name)));
    }
    rows.push_str("</row>");
    for (ri, rec) in t.records.iter().enumerate() {
        rows.push_str(&format!("<row r=\"{}\">", ri + 2));
        for (ci, f) in t.fields.iter().enumerate() {
            let v = rec.get(f.id);
            let Some(cell) = cell_xml(base, f, v, formats) else { continue };
            let r = cell_ref(ci, ri + 1);
            widths[ci] = widths[ci].max(shown_len(base, f, v));
            match cell {
                Out::Text(text) => rows.push_str(&format!("<c r=\"{r}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escape_xml(&text))),
                Out::Number(n, style) => rows.push_str(&format!("<c r=\"{r}\"{}><v>{}</v></c>", style.map_or(String::new(), |s| format!(" s=\"{s}\"")), number(n))),
                Out::Bool(b) => rows.push_str(&format!("<c r=\"{r}\" t=\"b\"><v>{}</v></c>", if b { 1 } else { 0 })),
            }
        }
        rows.push_str("</row>");
    }
    let cols: String = widths.iter().enumerate().map(|(i, w)| {
        let width = (*w as f32 * 1.15 + 3.).clamp(8., 48.);
        format!("<col min=\"{}\" max=\"{}\" width=\"{width:.1}\" customWidth=\"1\"/>", i + 1, i + 1)
    }).collect();
    let cols = if cols.is_empty() { String::new() } else { format!("<cols>{cols}</cols>") };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>{cols}<sheetData>{rows}</sheetData></worksheet>")
}

enum Out {
    Text(String),
    Number(f64, Option<usize>),
    Bool(bool),
}

fn cell_xml(base: &Base, f: &Field, v: &Value, formats: &mut Formats) -> Option<Out> {
    // 自动编号 keeps its prefix: the cell shows SO-12, not 12
    if f.ty == FieldType::AutoNumber && !v.is_empty() { return Some(Out::Text(field::display_in(base, f, v))) }
    match v {
        Value::Empty => None,
        Value::Number(n) => Some(Out::Number(*n, number_format(f).map(|code| formats.style(code)))),
        Value::Date(ms) => {
            let code = if f.opts.time { "yyyy-mm-dd hh:mm" } else { "yyyy-mm-dd" };
            Some(Out::Number(*ms as f64 / 86_400_000.0 + 25_569.0, Some(formats.style(code.to_string()))))
        }
        Value::Bool(b) => Some(Out::Bool(*b)),
        Value::Error(e) => Some(Out::Text(e.clone())),
        Value::List(_) | Value::Select(_) | Value::Links(_) | Value::Files(_) | Value::Text(_) => Some(Out::Text(field::display_in(base, f, v))),
    }
}

/// The Excel number format a field's numbers show in, if not general.
fn number_format(f: &Field) -> Option<String> {
    let decimals = |n: u8| if n == 0 { String::new() } else { format!(".{}", "0".repeat(n as usize)) };
    match f.ty {
        FieldType::Currency => {
            let sym = if f.opts.currency.is_empty() { "¥" } else { f.opts.currency.as_str() };
            Some(format!("{sym}#,##0{}", decimals(f.opts.precision.unwrap_or(2))))
        }
        FieldType::Progress => Some(format!("0{}%", decimals(f.opts.precision.unwrap_or(0)))),
        _ => match f.opts.style {
            NumberStyle::Percent => Some(format!("0{}%", decimals(f.opts.precision.unwrap_or(0)))),
            NumberStyle::Thousands => Some(format!("#,##0{}", decimals(f.opts.precision.unwrap_or(0)))),
            NumberStyle::Plain => f.opts.precision.map(|p| if p == 0 { "0".to_string() } else { format!("0{}", decimals(p)) }),
        },
    }
}

fn shown_len(base: &Base, f: &Field, v: &Value) -> usize {
    field::display_in(base, f, v).chars().count().min(48)
}

fn number(n: f64) -> String {
    if !n.is_finite() { String::new() }
    else if n.fract() == 0. && n.abs() < 1e15 { format!("{n:.0}") }
    else { format!("{n}") }
}

fn cell_ref(col: usize, row: usize) -> String {
    let mut letters = String::new();
    let mut c = col;
    loop {
        letters.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 { break }
        c = c / 26 - 1;
    }
    format!("{letters}{}", row + 1)
}

fn sheet_name(name: &str, used: &std::collections::HashSet<String>) -> String {
    let mut base: String = name.chars().map(|c| if "[]:*?/\\".contains(c) { ' ' } else { c }).collect();
    base = base.trim().to_string();
    if base.is_empty() { base = "数据表".into() }
    let mut take: String = base.chars().take(31).collect();
    let mut n = 2;
    while used.contains(&take.to_lowercase()) {
        let suffix = format!(" {n}");
        let keep = 31usize.saturating_sub(suffix.chars().count());
        take = format!("{}{suffix}", base.chars().take(keep).collect::<String>());
        n += 1;
    }
    take
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

struct ZipWrite {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl ZipWrite {
    fn add(&mut self, name: &str, data: &[u8]) {
        let crc = crc32(data);
        let comp = miniz_oxide::deflate::compress_to_vec(data, 6);
        let offset = self.out.len() as u32;
        let name = name.as_bytes();
        self.out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&20u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&8u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&0x5021u16.to_le_bytes());
        self.out.extend_from_slice(&crc.to_le_bytes());
        self.out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(name);
        self.out.extend_from_slice(&comp);
        self.central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&8u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0x5021u16.to_le_bytes());
        self.central.extend_from_slice(&crc.to_le_bytes());
        self.central.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        self.central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u32.to_le_bytes());
        self.central.extend_from_slice(&offset.to_le_bytes());
        self.central.extend_from_slice(name);
        self.count += 1;
    }

    fn finish(mut self) -> Vec<u8> {
        let cd = self.central.len() as u32;
        let start = self.out.len() as u32;
        self.out.extend_from_slice(&self.central);
        self.out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&cd.to_le_bytes());
        self.out.extend_from_slice(&start.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(xml: &str, shared: &[String]) -> (Vec<Vec<String>>, Vec<Vec<CellKind>>, usize) {
        let styles = Styles { xfs: vec![], formats: HashMap::new() };
        worksheet(xml, shared, &styles, false).unwrap()
    }

    #[test]
    fn explicit_row_and_cell_coordinates_are_sorted_dense() {
        let (rows, kinds, missing) = sheet(r#"
            <worksheet><sheetData>
                <row r="2"><c r="C2" t="inlineStr"><is><t>two</t></is></c></row>
                <row r="1"><c r="A1" t="inlineStr"><is><t>head</t></is></c></row>
            </sheetData></worksheet>"#, &[]);
        assert_eq!(rows, [vec!["head"], vec!["", "", "two"]]);
        assert_eq!(kinds[1][2], CellKind::Text);
        assert_eq!(missing, 0);
    }

    #[test]
    fn cells_without_coordinates_follow_the_last_one() {
        let (rows, _, _) = sheet(r#"
            <worksheet><sheetData>
                <row><c t="inlineStr"><is><t>alpha</t></is></c><c t="inlineStr"><is><t>beta</t></is></c></row>
                <row r="4"><c r="B4" t="inlineStr"><is><t>named</t></is></c><c t="inlineStr"><is><t>next</t></is></c></row>
            </sheetData></worksheet>"#, &[]);
        assert_eq!(rows, [vec!["alpha", "beta"], vec!["", "named", "next"]]);
    }

    #[test]
    fn shared_strings_and_cached_formulas_read_but_uncached_ones_count() {
        let shared = vec!["first".to_string(), "second".to_string()];
        let (rows, kinds, missing) = sheet(r#"
            <worksheet><sheetData>
                <row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
                <row r="2"><c r="A2"><f>x</f></c><c r="B2"><f>y</f><v>7</v></c></row>
            </sheetData></worksheet>"#, &shared);
        assert_eq!(rows, [vec!["first", "second"], vec!["", "7"]]);
        assert_eq!(kinds[0], [CellKind::Text, CellKind::Text]);
        assert_eq!(kinds[1][0], CellKind::General);
        assert_eq!(missing, 1);
    }
}
