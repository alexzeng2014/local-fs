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
    let mut at_row: Option<u32> = None;
    let mut at_col: Option<u32> = None;
    let mut row = 0u32;
    let mut col = 0u32;
    // the cell being read
    let mut cell: Option<(u32, u32, CellBuilder)> = None;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut mode = Mode::None;
    while let Ok(ev) = reader.read_event() {
        match ev {
            Event::Start(e) | Event::Empty(e) => match local(&e).as_str() {
                "row" => {
                    at_row = attr(&e, "r").and_then(|s| s.parse().ok());
                    row = at_row.unwrap_or(row + 1);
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
                if let Some((_, _, b)) = cell.as_mut() {
                    if let Ok(s) = t.unescape() {
                        match mode {
                            Mode::Value => b.value.push_str(&s),
                            Mode::Text => b.text.push_str(&s),
                            Mode::Formula => b.has_formula = true,
                            Mode::None => {}
                        }
                    }
                }
            }
            Event::End(e) => match local_end(&e).as_str() {
                "v" | "f" | "t" => mode = Mode::None,
                "c" => {
                    if let Some((r, c, b)) = cell.take() {
                        if let Some(value) = b.finish(shared, styles, date1904, &mut missing) {
                            rows.entry(r).or_default().insert(c, value);
                        }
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
    let max_col = rows.values().flat_map(|r| r.keys().copied()).max();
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
    let _ = max_col;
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
