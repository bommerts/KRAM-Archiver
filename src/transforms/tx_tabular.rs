//! Lossless column transforms for flat JSON records, CSV/TSV and server logs.
//! Keep the exact separators, including the final line ending, in the skeleton.
//! A parser that can't describe a file exactly declines the transform.
use crate::*;
use alloc::vec::Vec;

const CONSTANT: u8 = 0;
const DICTIONARY: u8 = 1;
const INTEGER: u8 = 2;
const TIMESTAMP: u8 = 3;
const IPV4: u8 = 4;
const HEX: u8 = 5;
const RAW: u8 = 6;

const ABSOLUTE: u8 = 0;
const DELTA: u8 = 1;
const DELTA2: u8 = 2;
const BY_KEY: u8 = 3;
const DIFFERENCE: u8 = 4;

const MAX_COLS: usize = 128;
const SCALE: [i64; 7] = [1, 10, 100, 1000, 10_000, 100_000, 1_000_000];

fn dimensions(rows: usize, cols: usize) -> bool {
    (1..=16_000_000).contains(&rows) && (1..=MAX_COLS).contains(&cols) && rows * cols <= 32_000_000
}

// A field always starts a fixed distance after the preceding field.
// Retaining only the end uses four bytes per cell, even for JSON.
struct Table<'a> {
    data: &'a [u8],
    first: usize,
    rows: usize,
    cols: usize,
    gap: [usize; MAX_COLS],
    ends: Vec<u32>,
    skeleton: Vec<u8>,
}

#[inline]
fn cell_span(ends: &[u32], first: usize, col_gap: usize, idx: usize) -> (usize, usize) {
    let start = if idx == 0 {
        first
    } else {
        ends[idx - 1] as usize + col_gap
    };
    (start, ends[idx] as usize)
}

impl<'a> Table<'a> {
    fn new(data: &'a [u8], cols: usize) -> Option<Self> {
        let rows = crate::count_byte(data, b'\n') + usize::from(!data.ends_with(b"\n"));
        if rows < 16 || !dimensions(rows, cols) {
            return None;
        }
        let mut ends = Vec::new();
        ends.try_reserve_exact(rows * cols).ok()?;
        Some(Self {
            data,
            rows,
            cols,
            first: 0,
            gap: [1; MAX_COLS],
            ends,
            skeleton: Vec::new(),
        })
    }

    #[inline]
    fn cell(&self, row: usize, col: usize) -> &'a [u8] {
        let (start, end) = cell_span(
            &self.ends,
            self.first,
            self.gap[col],
            row * self.cols + col,
        );
        &self.data[start..end]
    }

    fn is_constant(&self, col: usize, first: &[u8]) -> bool {
        let data = self.data;
        let ends = self.ends.as_slice();
        let cols = self.cols;
        let col_gap = self.gap[col];
        let mut idx = col + cols;
        for _ in 1..self.rows {
            let start = ends[idx - 1] as usize + col_gap;
            let end = ends[idx] as usize;
            if &data[start..end] != first {
                return false;
            }
            idx += cols;
        }
        true
    }

    fn delimited(data: &'a [u8], csv: bool) -> Option<Self> {
        let first = &data[..=crate::find_byte(data, b'\n')?];
        let crlf = first.ends_with(b"\r\n");
        let (delimiter, cols, body) = if csv {
            let tabs = crate::count_byte(first, b'\t');
            let commas = crate::count_byte(first, b',');
            let cols = tabs.max(commas) + 1;
            if !(2..=MAX_COLS).contains(&cols) {
                return None;
            }
            (
                if tabs > commas { b'\t' } else { b',' },
                cols,
                &data[first.len()..],
            )
        } else {
            let cols = crate::count_byte(first, b' ') + 1;
            if !(3..=64).contains(&cols) {
                return None;
            }
            (b' ', cols, data)
        };
        let mut table = Self::new(body, cols)?;
        let terminated = data.ends_with(b"\n");
        table.gap[0] = 1 + crlf as usize;

        let mut line_start = 0;
        let mut fields = 1;
        let mut scan = 0;
        if csv {
            while let Some(rel) = crate::find_byte3(&body[scan..], delimiter, b'\n', b'"') {
                let i = scan + rel;
                let b = body[i];
                if b == delimiter {
                    fields += 1;
                    if fields > cols {
                        return None;
                    }
                    table.ends.push(i as u32);
                } else if b == b'\n' {
                    let has_cr = i > line_start && body[i - 1] == b'\r';
                    if has_cr != crlf || fields != cols {
                        return None;
                    }
                    let end = i - has_cr as usize;
                    table.ends.push(end as u32);
                    line_start = i + 1;
                    fields = 1;
                } else {
                    return None;
                }
                scan = i + 1;
            }
        } else {
            while let Some(rel) = crate::find_byte2(&body[scan..], b' ', b'\n') {
                let i = scan + rel;
                if body[i] == b' ' {
                    fields += 1;
                    if fields > cols {
                        return None;
                    }
                    table.ends.push(i as u32);
                } else {
                    let has_cr = i > line_start && body[i - 1] == b'\r';
                    if has_cr != crlf || fields != cols {
                        return None;
                    }
                    let end = i - has_cr as usize;
                    if end > line_start && body[end - 1] == b' ' {
                        return None;
                    }
                    table.ends.push(end as u32);
                    line_start = i + 1;
                    fields = 1;
                }
                scan = i + 1;
            }
        }
        if !terminated {
            if fields != cols || (!csv && body.ends_with(b" ")) {
                return None;
            }
            table.ends.push(body.len() as u32);
        }
        if csv {
            table.skeleton.push(delimiter);
        }
        table.skeleton.push(crlf as u8 | ((terminated as u8) << 1));
        if csv {
            table.skeleton.put_field(first);
        }
        Some(table)
    }

    fn json(data: &'a [u8]) -> Option<Self> {
        if !data.starts_with(b"{") {
            return None;
        }
        let first_end = crate::find_byte(data, b'\n').map_or(data.len(), |i| i + 1);
        let first = &data[..first_end];
        let mut schema: [(&'a [u8], bool); MAX_COLS] = [(&[], false); MAX_COLS];
        let mut ncols = 0usize;
        let mut ends = [0u32; MAX_COLS];
        let mut line = first;
        // Only the first record needs a key parser. Other records must use
        // exactly the same whitespace, key bytes and quotation marks.
        loop {
            if ncols == MAX_COLS {
                return None;
            }
            let key = whitespace(&line[1..]).strip_prefix(b"\"")?;
            let colon = whitespace(&key[quoted_end(key)? + 1..]);
            let mut value = whitespace(colon.strip_prefix(b":")?);
            let quoted = value.starts_with(b"\"");
            if quoted {
                value = &value[1..];
            }
            let prefix = &line[..line.len() - value.len()];
            let n = json_value_len(value, quoted)?;
            ends[ncols] = (first.len() - value.len() + n) as u32;
            schema[ncols] = (prefix, quoted);
            ncols += 1;
            line = &value[n + quoted as usize..];
            match line.first()? {
                b'}' => break,
                b',' => {}
                _ => return None,
            }
        }
        let schema = &schema[..ncols];
        let tail = line;
        let mut table = Self::new(data, ncols)?;
        table.first = schema[0].0.len();
        table.ends.extend_from_slice(&ends[..ncols]);
        table.skeleton.put_size(ncols);
        let mut previous = schema.last()?.1 as usize + tail.len();
        for (col, &(prefix, quoted)) in schema.iter().enumerate() {
            table.gap[col] = previous + prefix.len();
            previous = quoted as usize;
            table.skeleton.push(quoted as u8);
            table.skeleton.put_field(prefix);
        }
        let mut rec_start = first_end;
        let mut last = tail;
        while rec_start < data.len() {
            let rec_end = crate::find_byte(&data[rec_start..], b'\n')
                .map_or(data.len(), |i| rec_start + i + 1);
            let mut record = &data[rec_start..rec_end];
            for &(prefix, quoted) in schema {
                let value = record.strip_prefix(prefix)?;
                let n = json_value_len(value, quoted)?;
                table.ends.push((rec_end - value.len() + n) as u32);
                record = &value[n + quoted as usize..];
            }
            if !record.starts_with(b"}") || (rec_end < data.len() && record != tail) {
                return None;
            }
            last = record;
            rec_start = rec_end;
        }
        table.skeleton.put_field(tail);
        table.skeleton.put_field(last);
        Some(table)
    }
}

fn whitespace(mut s: &[u8]) -> &[u8] {
    while matches!(s.first(), Some(b' ' | b'\t')) {
        s = &s[1..];
    }
    s
}

#[inline]
fn quoted_end(s: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < s.len() {
        let hit = i + crate::find_byte2(&s[i..], b'"', b'\\')?;
        if s[hit] == b'"' {
            return Some(hit);
        }
        i = hit + 2;
    }
    None
}

#[inline]
fn json_value_len(s: &[u8], quoted: bool) -> Option<usize> {
    if quoted {
        return quoted_end(s);
    }
    if matches!(s.first()?, b' ' | b'\t' | b'"' | b'{' | b'[') {
        return None;
    }
    crate::find_byte2(s, b',', b'}')
}

// A numeric column is usable only if its spelling can be recovered from
// the scale, trimming rule and suffix alone. Leave other spellings as text.
#[derive(Clone, Copy)]
struct NumberFormat<'a> {
    digits: usize,
    trimmed: bool,
    suffix: &'a [u8],
}

impl<'a> NumberFormat<'a> {
    fn detect(table: &Table<'a>, col: usize) -> Option<(Self, bool)> {
        let data = table.data;
        let ends = table.ends.as_slice();
        let cols = table.cols;
        let col_gap = table.gap[col];
        let first_off = table.first;
        let (cs0, ce0) = cell_span(ends, first_off, col_gap, col);
        let first = &data[cs0..ce0];
        if !matches!(first.first(), Some(b'-' | b'0'..=b'9')) {
            return None;
        }
        let at = first
            .iter()
            .rposition(|b| !b.is_ascii_alphabetic() && *b != b'%')?
            + 1;
        let suffix = &first[at..];
        if suffix.len() > 8 {
            return None;
        }
        let mut min = usize::MAX;
        let mut max = 0;
        let sample = table.rows.min(256);
        let mut idx = col;
        for _ in 0..sample {
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            let number = data[cs..ce].strip_suffix(suffix)?;
            let digits = crate::find_byte(number, b'.').map_or(0, |dot| number.len() - dot - 1);
            if digits > 6 {
                return None;
            }
            min = min.min(digits);
            max = max.max(digits);
        }
        Some((
            Self {
                digits: max,
                trimmed: min != max,
                suffix,
            },
            min == max && max != 0,
        ))
    }

    fn parse(&self, field: &[u8], limit: i64) -> Option<i64> {
        let number = field.strip_suffix(self.suffix)?;
        if number.len() > 24 {
            return None;
        }
        let negative = number.starts_with(b"-");
        let mut rest = &number[negative as usize..];
        if !rest.first()?.is_ascii_digit() || (rest[0] == b'0' && rest.len() > 1 && rest[1] != b'.')
        {
            return None;
        }
        let mut whole = 0i64;
        while let Some(&b @ b'0'..=b'9') = rest.first() {
            if whole > 900_000_000_000_000_000 {
                return None;
            }
            whole = whole * 10 + i64::from(b - b'0');
            rest = &rest[1..];
        }
        if whole > limit {
            return None;
        }
        let mut value = whole;
        if self.digits != 0 {
            let fraction = rest.strip_prefix(b".")?;
            if fraction.is_empty()
                || fraction.len() > self.digits
                || (!self.trimmed && fraction.len() != self.digits)
                || (self.trimmed && fraction.len() > 1 && fraction.ends_with(b"0"))
            {
                return None;
            }
            for &digit in fraction {
                if !digit.is_ascii_digit() {
                    return None;
                }
                value = value * 10 + i64::from(digit - b'0');
            }
            value *= SCALE[self.digits - fraction.len()];
        } else if !rest.is_empty() {
            return None;
        }
        if negative && value == 0 {
            return None;
        }
        Some(if negative { -value } else { value })
    }

    fn write(&self, value: i64, out: &mut Vec<u8>) {
        let mut bytes = [0u8; 24];
        let mut n = bytes.len();
        let mut magnitude = value.unsigned_abs();
        let mut end = n;
        if self.digits != 0 {
            for _ in 0..self.digits {
                n -= 1;
                bytes[n] = b'0' + (magnitude % 10) as u8;
                magnitude /= 10;
            }
            if self.trimmed {
                while end > n + 1 && bytes[end - 1] == b'0' {
                    end -= 1;
                }
            }
            n -= 1;
            bytes[n] = b'.';
        }
        while magnitude >= 100 {
            n -= 2;
            let pair = (magnitude % 100) as u8;
            bytes[n] = b'0' + pair / 10;
            bytes[n + 1] = b'0' + pair % 10;
            magnitude /= 100;
        }
        n -= 1;
        bytes[n] = b'0' + (magnitude % 10) as u8;
        if magnitude >= 10 {
            n -= 1;
            bytes[n] = b'0' + (magnitude / 10) as u8;
        }
        if value < 0 {
            n -= 1;
            bytes[n] = b'-';
        }
        out.extend_from_slice(&bytes[n..end]);
        if !self.suffix.is_empty() {
            out.extend_from_slice(self.suffix);
        }
    }
}

// The Gregorian calendar repeats every 400 years. March is month zero
// in Howard Hinnant's civil date algorithm, so leap days end the year.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let year = y - era * 400;
    let month = if month > 2 { month - 3 } else { month + 9 };
    let ordinal = (153 * month + 2) / 5 + day - 1;
    era * 146097 + year * 365 + year / 4 - year / 100 + ordinal - 719468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let d = z - era * 146097;
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let day = ordinal - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (era * 400 + y + i64::from(month <= 2), month, day)
}

fn timestamp(s: &[u8]) -> Option<i64> {
    if s.len() != 20
        || s[4] != b'-'
        || s[7] != b'-'
        || s[10] != b'T'
        || s[13] != b':'
        || s[16] != b':'
        || s[19] != b'Z'
    {
        return None;
    }
    let pair = |i: usize| {
        let hi = s[i].wrapping_sub(b'0');
        let lo = s[i + 1].wrapping_sub(b'0');
        (hi < 10 && lo < 10).then_some(10 * i64::from(hi) + i64::from(lo))
    };
    let (y, m, d) = (pair(0)? * 100 + pair(2)?, pair(5)?, pair(8)?);
    let (h, min, sec) = (pair(11)?, pair(14)?, pair(17)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || sec > 59 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if d > 28 && civil_from_days(days) != (y, m, d) {
        return None;
    }
    Some(days * 86400 + h * 3600 + min * 60 + sec)
}

#[inline]
fn write_timestamp(seconds: i64, out: &mut Vec<u8>) -> Option<()> {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86400));
    if !(0..=9999).contains(&year) {
        return None;
    }
    let time = seconds.rem_euclid(86400) as u32;
    let yhi = (year / 100) as u8;
    let ylo = (year % 100) as u8;
    let mo = month as u8;
    let da = day as u8;
    let hr = (time / 3600) as u8;
    let rem = time % 3600;
    let mi = (rem / 60) as u8;
    let sc = (rem % 60) as u8;
    let text = [
        b'0' + yhi / 10,
        b'0' + yhi % 10,
        b'0' + ylo / 10,
        b'0' + ylo % 10,
        b'-',
        b'0' + mo / 10,
        b'0' + mo % 10,
        b'-',
        b'0' + da / 10,
        b'0' + da % 10,
        b'T',
        b'0' + hr / 10,
        b'0' + hr % 10,
        b':',
        b'0' + mi / 10,
        b'0' + mi % 10,
        b':',
        b'0' + sc / 10,
        b'0' + sc % 10,
        b'Z',
    ];
    out.extend_from_slice(&text);
    Some(())
}

fn ipv4(s: &[u8]) -> Option<[u8; 4]> {
    if !(7..=15).contains(&s.len()) {
        return None;
    }
    let mut parts = s.split(|&b| b == b'.');
    let mut octets = [0; 4];
    for octet in &mut octets {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || (part[0] == b'0' && part.len() > 1) {
            return None;
        }
        let mut v = 0u16;
        for &b in part {
            if !b.is_ascii_digit() {
                return None;
            }
            v = v * 10 + u16::from(b - b'0');
        }
        *octet = u8::try_from(v).ok()?;
    }
    parts.next().is_none().then_some(octets)
}

fn write_ipv4(planes: &[u8], rows: usize, row: usize, out: &mut Vec<u8>) {
    let mut text = [0u8; 16];
    let mut n = 0;
    for k in 0..4 {
        let v = planes[k * rows + row];
        if v >= 100 {
            text[n] = b'0' + v / 100;
            n += 1;
        }
        if v >= 10 {
            text[n] = b'0' + v / 10 % 10;
            n += 1;
        }
        text[n] = b'0' + v % 10;
        text[n + 1] = b'.';
        n += 2;
    }
    out.extend_from_slice(&text[..n - 1]);
}

enum Reference {
    None,
    Keys(usize),
    Numbers(usize, Vec<i64>),
}

#[derive(Default)]
struct Columns {
    meta: Vec<u8>,
    ids: Vec<u8>,
    numbers: Vec<u8>,
    binary: Vec<u8>,
    strings: Vec<u8>,
}

impl Columns {
    fn encode(table: &Table) -> Option<Self> {
        let mut out = Self::default();
        out.meta.put_size(table.rows);
        out.meta.put_size(table.cols);
        let mut refs = Vec::with_capacity(table.cols);
        let mut scratch = Vec::new();
        for c in 0..table.cols {
            let first = table.cell(0, c);
            let mut reference = Reference::None;
            if table.is_constant(c, first) {
                out.meta.push(CONSTANT);
                out.meta.put_field(first);
            } else if timestamp(first).is_some() && out.times(table, c, &mut scratch)? {
                out.meta.push(TIMESTAMP);
                let size = out.coded(&scratch)?;
                out.meta.put_size(size);
            } else if ipv4(first).is_some() && out.addresses(table, c) {
                out.meta.push(IPV4);
            } else if out.hex(table, c, first.len()) {
                // Binary values go directly to the fourth stream.
            } else if let Some(offset) = out.dictionary(table, c) {
                reference = Reference::Keys(offset);
            } else if let Some((format, values)) = parse_numbers(table, c) {
                let (method, source) =
                    predict(&values, format.digits, &refs, &out.ids, &mut scratch)?;
                let residuals = if method == ABSOLUTE {
                    &values
                } else {
                    &scratch
                };
                let size = out.coded(residuals)?;
                out.meta.extend_from_slice(&[
                    INTEGER,
                    format.digits as u8,
                    format.trimmed as u8,
                    method,
                    source,
                    format.suffix.len() as u8,
                ]);
                out.meta.extend_from_slice(format.suffix);
                out.meta.put_size(size);
                reference = Reference::Numbers(format.digits, values);
            } else {
                let lengths = out.numbers.len();
                let bytes = out.strings.len();
                let data = table.data;
                let ends = table.ends.as_slice();
                let cols = table.cols;
                let col_gap = table.gap[c];
                let first_off = table.first;
                let mut idx = c;
                for _ in 0..table.rows {
                    let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
                    idx += cols;
                    let field = &data[cs..ce];
                    out.numbers.put_size(field.len());
                    if !field.is_empty() {
                        out.strings.extend_from_slice(field);
                    }
                }
                out.meta.push(RAW);
                out.meta.put_size(out.numbers.len() - lengths);
                out.meta.put_size(out.strings.len() - bytes);
            }
            refs.push(reference);
        }
        Some(out)
    }

    fn coded(&mut self, values: &[i64]) -> Option<usize> {
        let start = self.numbers.len();
        encode_integers(values, &mut self.numbers).then_some(self.numbers.len() - start)
    }

    fn times(&self, table: &Table, col: usize, deltas: &mut Vec<i64>) -> Option<bool> {
        deltas.clear();
        deltas.try_reserve_exact(table.rows).ok()?;
        let data = table.data;
        let ends = table.ends.as_slice();
        let cols = table.cols;
        let col_gap = table.gap[col];
        let first_off = table.first;
        let mut previous = 0;
        let mut idx = col;
        for _ in 0..table.rows {
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            let Some(time) = timestamp(&data[cs..ce]) else {
                return Some(false);
            };
            deltas.push(time - previous);
            previous = time;
        }
        Some(true)
    }

    fn addresses(&mut self, table: &Table, col: usize) -> bool {
        let rows = table.rows;
        let start = self.ids.len();
        self.ids.resize(start + 4 * rows, 0);
        let ok = {
            let (p0, rest) = self.ids[start..].split_at_mut(rows);
            let (p1, rest) = rest.split_at_mut(rows);
            let (p2, p3) = rest.split_at_mut(rows);
            let data = table.data;
            let ends = table.ends.as_slice();
            let cols = table.cols;
            let col_gap = table.gap[col];
            let first_off = table.first;
            let mut idx = col;
            let mut all_ok = true;
            for row in 0..rows {
                let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
                idx += cols;
                let Some(octets) = ipv4(&data[cs..ce]) else {
                    all_ok = false;
                    break;
                };
                p0[row] = octets[0];
                p1[row] = octets[1];
                p2[row] = octets[2];
                p3[row] = octets[3];
            }
            all_ok
        };
        if !ok {
            self.ids.truncate(start);
        }
        ok
    }

    fn hex(&mut self, table: &Table, col: usize, width: usize) -> bool {
        if !(8..=128).contains(&width) || !width.is_multiple_of(2) {
            return false;
        }
        // Pure decimal IDs belong in a numeric column. Resolve case once,
        // and reject mixed-case hex since one bit describes the whole column.
        let data = table.data;
        let ends = table.ends.as_slice();
        let rows = table.rows;
        let cols = table.cols;
        let col_gap = table.gap[col];
        let first_off = table.first;
        let mut case = 0;
        let mut idx = col;
        for _ in 0..rows {
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            let field = &data[cs..ce];
            if field.len() != width {
                return false;
            }
            for &b in field {
                match b {
                    b'0'..=b'9' => {}
                    b'a'..=b'f' => case |= 1,
                    b'A'..=b'F' => case |= 2,
                    _ => return false,
                }
            }
        }
        if !matches!(case, 1 | 2) {
            return false;
        }
        self.meta.extend_from_slice(&[HEX, (case == 2) as u8]);
        self.meta.put_size(width / 2);
        self.binary.reserve(rows * (width / 2));
        let nibble = |b: u8| (b & 15) + (b >> 6) * 9;
        idx = col;
        for _ in 0..rows {
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            for pair in data[cs..ce].as_chunks::<2>().0 {
                self.binary.push((nibble(pair[0]) << 4) | nibble(pair[1]));
            }
        }
        true
    }

    fn dictionary(&mut self, table: &Table, col: usize) -> Option<usize> {
        let data = table.data;
        let ends = table.ends.as_slice();
        let rows = table.rows;
        let cols = table.cols;
        let col_gap = table.gap[col];
        let first_off = table.first;
        let (cs0, ce0) = cell_span(ends, first_off, col_gap, col);
        let numeric = matches!(data[cs0..ce0].first(), Some(b'-' | b'0'..=b'9'));
        let limit = ((rows - 1) / 8).min(if numeric { 24 } else { 128 });
        if limit < 2 {
            return None;
        }
        let start = self.ids.len();
        self.ids.reserve(rows.min(4096));
        let mut slots = [u8::MAX; 256];
        let mut word_starts = [0u32; 128];
        let mut word_ends = [0u32; 128];
        let mut total = 0usize;
        let mut idx = col;
        for r in 0..rows {
            if r == 256 && rows > 4096 {
                self.ids.reserve(rows - r);
            }
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            let field = &data[cs..ce];
            // Hashing only picks a starting slot. Full byte comparison and
            // insertion order define the dictionary stored in the archive.
            let mut hash = field.len() as u32;
            for &b in field.iter().take(8) {
                hash = (hash ^ u32::from(b)).wrapping_mul(16_777_619);
            }
            let mut index = (hash ^ (hash >> 16)) as u8;
            loop {
                let slot = &mut slots[index as usize];
                if *slot == u8::MAX {
                    if total == limit {
                        self.ids.truncate(start);
                        return None;
                    }
                    *slot = total as u8;
                    word_starts[total] = cs as u32;
                    word_ends[total] = ce as u32;
                    total += 1;
                } else {
                    let s = *slot as usize;
                    let ws = word_starts[s] as usize;
                    let we = word_ends[s] as usize;
                    if &data[ws..we] != field {
                        index = index.wrapping_add(1);
                        continue;
                    }
                }
                self.ids.push(*slot);
                break;
            }
        }
        self.meta.extend_from_slice(&[DICTIONARY, total as u8]);
        for w in 0..total {
            self.meta
                .put_field(&data[word_starts[w] as usize..word_ends[w] as usize]);
        }
        Some(start)
    }
}

fn parse_numbers<'a>(table: &Table<'a>, col: usize) -> Option<(NumberFormat<'a>, Vec<i64>)> {
    let (mut format, mut retry) = NumberFormat::detect(table, col)?;
    let limit = i64::MAX / SCALE[format.digits] - 2;
    let mut values = Vec::new();
    values.try_reserve_exact(table.rows).ok()?;
    let data = table.data;
    let ends = table.ends.as_slice();
    let rows = table.rows;
    let cols = table.cols;
    let col_gap = table.gap[col];
    let first_off = table.first;
    'attempt: loop {
        let mut idx = col;
        for _ in 0..rows {
            let (cs, ce) = cell_span(ends, first_off, col_gap, idx);
            idx += cols;
            if let Some(value) = format.parse(&data[cs..ce], limit) {
                values.push(value);
            } else if retry {
                format.trimmed = true;
                retry = false;
                values.clear();
                continue 'attempt;
            } else {
                return None;
            }
        }
        return Some((format, values));
    }
}

#[inline]
fn price(value: i64) -> u32 {
    65 - zigzag_enc(value).leading_zeros()
}

fn predict(
    values: &[i64],
    scale: usize,
    refs: &[Reference],
    ids: &[u8],
    scratch: &mut Vec<i64>,
) -> Option<(u8, u8)> {
    // At most 16 million rows and 65 bits per row. A u32 score suffices.
    // Score the candidates without retaining a column for each predictor.
    let mut raw = 0;
    let mut delta = 0;
    let mut delta2 = 0;
    let mut previous = 0;
    let mut last_delta = 0;
    for (r, &v) in values.iter().enumerate() {
        let d = v.wrapping_sub(previous);
        raw += price(v);
        delta += price(d);
        delta2 += price(d.wrapping_sub(last_delta));
        previous = v;
        if r != 0 {
            last_delta = d;
        }
    }
    let (mut best, mut method, mut source) = (raw, ABSOLUTE, 0);
    if delta < best {
        best = delta;
        method = DELTA;
    }
    if delta2 < best {
        best = delta2;
        method = DELTA2;
    }
    let penalty = values.len() as u32 / 4;
    for (c, column) in refs.iter().enumerate() {
        if let Reference::Keys(start) = column {
            let mut last = [0i64; 128];
            let mut score = 0;
            for (&v, &id) in values.iter().zip(&ids[*start..]) {
                let old = core::mem::replace(&mut last[id as usize], v);
                score += price(v.wrapping_sub(old));
                if score + penalty >= best {
                    break;
                }
            }
            if score + penalty < best {
                best = score;
                method = BY_KEY;
                source = c;
            }
        }
    }
    for (c, column) in refs.iter().enumerate() {
        if let Reference::Numbers(digits, base) = column {
            if *digits != scale {
                continue;
            }
            // price(v) is in 1..=65 and rows <= 16M, so score + penalty <= 1.044e9 < u32::MAX.
            let mut score = 0u32;
            for (&v, &b) in values.iter().zip(base) {
                score += price(v.wrapping_sub(b));
                if score + penalty >= best {
                    break;
                }
            }
            if score + penalty < best {
                best = score;
                method = DIFFERENCE;
                source = c;
            }
        }
    }
    if method == ABSOLUTE {
        return Some((method, 0));
    }
    scratch.clear();
    scratch.try_reserve_exact(values.len()).ok()?;
    match method {
        DELTA | DELTA2 => {
            scratch.push(values[0]);
            let mut old = 0;
            for pair in values.windows(2) {
                let d = pair[1].wrapping_sub(pair[0]);
                scratch.push(d.wrapping_sub(old));
                if method == DELTA2 {
                    old = d;
                }
            }
        }
        BY_KEY => {
            let Reference::Keys(start) = refs[source] else {
                return None;
            };
            let mut last = [0i64; 128];
            for (&v, &id) in values.iter().zip(&ids[start..]) {
                let old = core::mem::replace(&mut last[id as usize], v);
                scratch.push(v.wrapping_sub(old));
            }
        }
        DIFFERENCE => {
            let Reference::Numbers(_, base) = &refs[source] else {
                return None;
            };
            scratch.extend(values.iter().zip(base).map(|(&v, &b)| v.wrapping_sub(b)));
        }
        _ => return None,
    }
    Some((method, source as u8))
}

pub(crate) unsafe fn encode_table(data: &[u8], kind: i32, out: *mut KramTxOut) -> bool {
    if data.is_empty() || data.len() > u32::MAX as usize {
        return false;
    }
    let table = match kind {
        TX_JSON_COL => Table::json(data),
        TX_CSV_COL | TX_LOG_TEMPLATE => Table::delimited(data, kind == TX_CSV_COL),
        _ => return false,
    };
    let Some(table) = table else {
        return false;
    };
    let Some(columns) = Columns::encode(&table) else {
        return false;
    };
    *out = KramTxOut::new(kind);
    (*out).meta = columns.meta;
    for (class, stream) in [
        (SCLASS_SKELETON, table.skeleton),
        (SCLASS_COLUMN_SMALL_IDS, columns.ids),
        (SCLASS_COLUMN_NUMERIC, columns.numbers),
        (SCLASS_COLUMN_BINARY, columns.binary),
        (SCLASS_STRUCTURED_TEXT, columns.strings),
    ] {
        (*out).push(class, stream);
    }
    true
}

// Column data stays borrowed from the streams. Only the decoded numbers,
// dictionary entries and variable-length offsets require auxiliary storage.
enum Column<'a> {
    Constant(&'a [u8]),
    Dictionary {
        words_start: usize,
        words_len: usize,
        ids: &'a [u8],
    },
    Integer(NumberFormat<'a>, Vec<i64>),
    Timestamp(Vec<i64>),
    Ipv4(&'a [u8]),
    Hex {
        bytes: &'a [u8],
        width: usize,
        alphabet: &'static [u8; 16],
    },
    Raw {
        text: &'a [u8],
        ends: Vec<u32>,
    },
}

struct Sources<'a> {
    meta: Decoder<'a>,
    ids: Decoder<'a>,
    numbers: Decoder<'a>,
    binary: Decoder<'a>,
    strings: Decoder<'a>,
}

impl<'a> Sources<'a> {
    fn integers(&mut self, rows: usize) -> Option<Vec<i64>> {
        let len = usize::try_from(self.meta.varint()?).ok()?;
        if len == 0 {
            return None;
        }
        decode_integers(self.numbers.read(len)?, rows)
    }

    fn column(
        &mut self,
        rows: usize,
        previous: &[Column<'a>],
        dict_words: &mut Vec<&'a [u8]>,
    ) -> Option<(Column<'a>, usize)> {
        Some(match self.meta.byte()? as u8 {
            CONSTANT => {
                let bytes = self.meta.field()?;
                let max_len = bytes.len();
                (Column::Constant(bytes), max_len)
            }
            DICTIONARY => {
                let count = self.meta.byte()? as usize;
                let ids = self.ids.read(rows)?;
                if count == 0 || ids.iter().any(|&id| id as usize >= count) {
                    return None;
                }
                let words_start = dict_words.len();
                dict_words.reserve(count);
                let mut max_len = 0;
                for _ in 0..count {
                    let word = self.meta.field()?;
                    max_len = max_len.max(word.len());
                    dict_words.push(word);
                }
                (
                    Column::Dictionary {
                        words_start,
                        words_len: count,
                        ids,
                    },
                    max_len,
                )
            }
            INTEGER => {
                let head = self.meta.read(5)?;
                if head[0] > 6 || head[4] > 8 {
                    return None;
                }
                let format = NumberFormat {
                    digits: head[0] as usize,
                    trimmed: head[1] != 0,
                    suffix: self.meta.read(head[4] as usize)?,
                };
                let max_len = 24 + format.suffix.len();
                let mut values = self.integers(rows)?;
                restore(&mut values, head[2], previous.get(head[3] as usize))?;
                (Column::Integer(format, values), max_len)
            }
            TIMESTAMP => {
                let mut values = self.integers(rows)?;
                restore(&mut values, DELTA, None)?;
                (Column::Timestamp(values), 20)
            }
            IPV4 => (Column::Ipv4(self.ids.read(rows * 4)?), 15),
            HEX => {
                let upper = self.meta.byte()? != 0;
                let width = usize::try_from(self.meta.varint()?).ok()?;
                if width == 0 || width > self.binary.remaining() / rows {
                    return None;
                }
                let alphabet = if upper {
                    b"0123456789ABCDEF"
                } else {
                    b"0123456789abcdef"
                };
                let max_len = width.saturating_mul(2);
                (
                    Column::Hex {
                        bytes: self.binary.read(width * rows)?,
                        width,
                        alphabet,
                    },
                    max_len,
                )
            }
            RAW => {
                let size = usize::try_from(self.meta.varint()?).ok()?;
                let len = u32::try_from(self.meta.varint()?).ok()?;
                if size < rows {
                    return None;
                }
                let mut lengths = Decoder::new(self.numbers.read(size)?);
                let text = self.strings.read(len as usize)?;
                let mut ends = Vec::new();
                ends.try_reserve_exact(rows).ok()?;
                let mut end = 0u32;
                let mut max_len = 0usize;
                for _ in 0..rows {
                    let clen = u32::try_from(lengths.varint()?).ok()?;
                    end = end.checked_add(clen)?;
                    if end > len {
                        return None;
                    }
                    max_len = max_len.max(clen as usize);
                    ends.push(end);
                }
                if end != len || lengths.remaining() != 0 {
                    return None;
                }
                (Column::Raw { text, ends }, max_len)
            }
            _ => return None,
        })
    }
}

fn restore(values: &mut [i64], method: u8, base: Option<&Column>) -> Option<()> {
    match method {
        ABSOLUTE => {}
        DELTA => {
            let mut previous = 0i64;
            for v in values {
                previous = previous.wrapping_add(*v);
                *v = previous;
            }
        }
        DELTA2 => {
            let mut previous = values[0];
            let mut delta = 0i64;
            for v in &mut values[1..] {
                delta = delta.wrapping_add(*v);
                previous = previous.wrapping_add(delta);
                *v = previous;
            }
        }
        BY_KEY => {
            let Column::Dictionary { ids, .. } = base? else {
                return None;
            };
            let mut last = [0i64; 256];
            for (v, &key) in values.iter_mut().zip(*ids) {
                let stored = &mut last[key as usize];
                *v = v.wrapping_add(*stored);
                *stored = *v;
            }
        }
        DIFFERENCE => {
            let Column::Integer(_, other) = base? else {
                return None;
            };
            for (v, &b) in values.iter_mut().zip(other) {
                *v = v.wrapping_add(b);
            }
        }
        _ => return None,
    }
    Some(())
}

#[inline]
fn write_hex_direct(part: &[u8], alphabet: &[u8; 16], buf: &mut Vec<u8>) {
    let out_len = 2 * part.len();
    buf.reserve(out_len);
    let new_len = buf.len() + out_len;
    let dst = &mut buf.spare_capacity_mut()[..out_len];
    for (&b, pair) in part.iter().zip(dst.chunks_exact_mut(2)) {
        pair[0].write(alphabet[(b >> 4) as usize]);
        pair[1].write(alphabet[(b & 15) as usize]);
    }
    // SAFETY: Every pair in `dst[..out_len]` was initialized in the loop above.
    unsafe {
        buf.set_len(new_len);
    }
}

#[inline]
fn write_slice_streaming(slice: &[u8], sep: Option<u8>, out: &mut Restored) -> Option<()> {
    if let Some(b) = sep {
        if slice.len() < Restored::BLOCK {
            let buf = out.block(slice.len() + 1)?;
            buf.push(b);
            if !slice.is_empty() {
                buf.extend_from_slice(slice);
            }
        } else {
            out.block(1)?.push(b);
            out.append(slice)?;
        }
    } else if !slice.is_empty() {
        out.append(slice)?;
    }
    Some(())
}

impl Column<'_> {
    #[inline]
    fn write_direct(
        &self,
        row: usize,
        rows: usize,
        dict_words: &[&[u8]],
        buf: &mut Vec<u8>,
    ) -> Option<()> {
        match self {
            Self::Constant(bytes) => {
                if !bytes.is_empty() {
                    buf.extend_from_slice(bytes);
                }
            }
            Self::Dictionary {
                words_start,
                words_len,
                ids,
            } => {
                let word = dict_words[*words_start..*words_start + *words_len][ids[row] as usize];
                if !word.is_empty() {
                    buf.extend_from_slice(word);
                }
            }
            Self::Integer(format, values) => format.write(values[row], buf),
            Self::Timestamp(values) => write_timestamp(values[row], buf)?,
            Self::Ipv4(planes) => write_ipv4(planes, rows, row, buf),
            Self::Hex {
                bytes,
                width,
                alphabet,
            } => write_hex_direct(&bytes[row * width..(row + 1) * width], alphabet, buf),
            Self::Raw { text, ends } => {
                let start = if row == 0 { 0 } else { ends[row - 1] as usize };
                let cell = &text[start..ends[row] as usize];
                if !cell.is_empty() {
                    buf.extend_from_slice(cell);
                }
            }
        }
        Some(())
    }

    #[inline]
    fn write_streaming(
        &self,
        row: usize,
        rows: usize,
        dict_words: &[&[u8]],
        sep: Option<u8>,
        out: &mut Restored,
    ) -> Option<()> {
        match self {
            Self::Constant(bytes) => write_slice_streaming(bytes, sep, out)?,
            Self::Dictionary {
                words_start,
                words_len,
                ids,
            } => {
                let word = dict_words[*words_start..*words_start + *words_len][ids[row] as usize];
                write_slice_streaming(word, sep, out)?;
            }
            // Up to 24 numeric characters, an eight-byte suffix, and an optional delimiter.
            Self::Integer(format, values) => {
                let buf = out.block(33)?;
                if let Some(b) = sep {
                    buf.push(b);
                }
                format.write(values[row], buf);
            }
            Self::Timestamp(values) => {
                let buf = out.block(21)?;
                if let Some(b) = sep {
                    buf.push(b);
                }
                write_timestamp(values[row], buf)?;
            }
            Self::Ipv4(planes) => {
                let buf = out.block(16)?;
                if let Some(b) = sep {
                    buf.push(b);
                }
                write_ipv4(planes, rows, row, buf);
            }
            Self::Hex {
                bytes,
                width,
                alphabet,
            } => {
                let data = &bytes[row * width..(row + 1) * width];
                if let Some(b) = sep {
                    if *width < Restored::BLOCK / 2 {
                        let buf = out.block(2 * width + 1)?;
                        buf.push(b);
                        write_hex_direct(data, alphabet, buf);
                        return Some(());
                    }
                    out.block(1)?.push(b);
                }
                for part in data.chunks(Restored::BLOCK / 2) {
                    let buf = out.block(2 * part.len())?;
                    write_hex_direct(part, alphabet, buf);
                }
            }
            Self::Raw { text, ends } => {
                let start = if row == 0 { 0 } else { ends[row - 1] as usize };
                write_slice_streaming(&text[start..ends[row] as usize], sep, out)?;
            }
        }
        Some(())
    }
}

pub(crate) fn expand_table(
    kind: i32,
    meta: &[u8],
    streams: [&[u8]; 5],
    out: &mut Restored,
) -> Option<()> {
    if meta.is_empty() || meta.len() > u32::MAX as usize {
        return None;
    }
    let [mut sk, ids, numbers, binary, strings] = streams.map(Decoder::new);
    let mut input = Sources {
        meta: Decoder::new(meta),
        ids,
        numbers,
        binary,
        strings,
    };
    let rows = usize::try_from(input.meta.varint()?).ok()?;
    let cols = usize::try_from(input.meta.varint()?).ok()?;
    // Every row ends a line, so there are never more rows than bytes.
    if !dimensions(rows, cols) || rows > out.limit {
        return None;
    }
    let mut columns = Vec::with_capacity(cols);
    let mut dict_words = Vec::new();
    let mut cols_max = 0usize;
    for _ in 0..cols {
        let (col, max_len) = input.column(rows, &columns, &mut dict_words)?;
        cols_max = cols_max.saturating_add(max_len);
        columns.push(col);
    }

    if kind == TX_JSON_COL {
        if sk.varint()? != cols as u64 {
            return None;
        }
        let mut schema = Vec::with_capacity(cols);
        let mut frame_max = 0usize;
        for _ in 0..cols {
            let quoted = sk.byte()? != 0;
            let prefix = sk.field()?;
            frame_max = frame_max.saturating_add(prefix.len() + usize::from(quoted));
            schema.push((prefix, quoted));
        }
        let tail = sk.field()?;
        let last = sk.field()?;
        let row_max = cols_max
            .saturating_add(frame_max)
            .saturating_add(tail.len().max(last.len()));
        if row_max <= Restored::BLOCK {
            for row in 0..rows {
                let buf = out.block(row_max)?;
                for (column, &(prefix, quoted)) in columns.iter().zip(&schema) {
                    if !prefix.is_empty() {
                        buf.extend_from_slice(prefix);
                    }
                    column.write_direct(row, rows, &dict_words, buf)?;
                    if quoted {
                        buf.push(b'"');
                    }
                }
                let end = if row + 1 < rows { tail } else { last };
                if !end.is_empty() {
                    buf.extend_from_slice(end);
                }
            }
        } else {
            for row in 0..rows {
                for (column, &(prefix, quoted)) in columns.iter().zip(&schema) {
                    if !prefix.is_empty() {
                        out.append(prefix)?;
                    }
                    column.write_streaming(row, rows, &dict_words, None, out)?;
                    if quoted {
                        out.block(1)?.push(b'"');
                    }
                }
                let end = if row + 1 < rows { tail } else { last };
                if !end.is_empty() {
                    out.append(end)?;
                }
            }
        }
    } else {
        let delimiter = if kind == TX_CSV_COL {
            sk.byte()? as u8
        } else {
            b' '
        };
        let flags = sk.byte()?;
        if kind == TX_CSV_COL {
            let header = sk.field()?;
            if !header.is_empty() {
                out.append(header)?;
            }
        }
        let newline: &[u8] = if flags & 1 != 0 { b"\r\n" } else { b"\n" };
        let terminated = flags & 2 != 0;
        let row_max = cols_max
            .saturating_add(cols - 1)
            .saturating_add(newline.len());
        if row_max <= Restored::BLOCK {
            for row in 0..rows {
                let buf = out.block(row_max)?;
                for (col, column) in columns.iter().enumerate() {
                    if col != 0 {
                        buf.push(delimiter);
                    }
                    column.write_direct(row, rows, &dict_words, buf)?;
                }
                if row + 1 < rows || terminated {
                    buf.extend_from_slice(newline);
                }
            }
        } else {
            for row in 0..rows {
                for (col, column) in columns.iter().enumerate() {
                    let sep = (col != 0).then_some(delimiter);
                    column.write_streaming(row, rows, &dict_words, sep, out)?;
                }
                if row + 1 < rows || terminated {
                    out.append(newline)?;
                }
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(data: &[u8], kind: i32) {
        let table = if kind == TX_JSON_COL {
            Table::json(data)
        } else {
            Table::delimited(data, kind == TX_CSV_COL)
        }
        .unwrap();
        let c = Columns::encode(&table).unwrap();
        let streams = [
            &table.skeleton[..],
            &c.ids,
            &c.numbers,
            &c.binary,
            &c.strings,
        ];
        let mut output = Vec::new();
        expand_table(kind, &c.meta, streams, &mut Restored::buffer(&mut output)).unwrap();
        assert_eq!(data, output);
        for i in 0..c.meta.len() {
            output.clear();
            assert!(expand_table(
                kind,
                &c.meta[..i],
                streams,
                &mut Restored::buffer(&mut output)
            )
            .is_none());
        }
    }

    #[test]
    fn tables_stream_across_rows_and_oversized_fields() {
        let mut csv = String::from("id,ip,hex,comment\r\n");
        let mut json = String::new();
        let mut log = String::new();
        for i in 0..8192 {
            let note = if i == 4095 {
                "a".repeat(Restored::BLOCK + 1)
            } else {
                format!("row-{i}")
            };
            csv.push_str(&format!(
                "{i},10.0.0.{},{:08x},{note}\r\n",
                i % 256,
                0xabc00000u32 + i
            ));
            json.push_str(&format!("{{\"id\":{i},\"text\":\"{note}\"}}\n"));
            log.push_str(&format!("2024-03-01T00:00:{:02}Z {i} {note}\n", i % 60));
        }
        for (data, kind) in [
            (csv, TX_CSV_COL),
            (json, TX_JSON_COL),
            (log, TX_LOG_TEMPLATE),
        ] {
            let bytes = data.trim_end().as_bytes();
            let table = if kind == TX_JSON_COL {
                Table::json(bytes)
            } else {
                Table::delimited(bytes, kind == TX_CSV_COL)
            }
            .unwrap();
            let c = Columns::encode(&table).unwrap();
            check_streaming(bytes, |out| {
                expand_table(
                    kind,
                    &c.meta,
                    [&table.skeleton, &c.ids, &c.numbers, &c.binary, &c.strings],
                    out,
                )
            });
        }
    }

    #[test]
    fn canonical_and_literal_numbers() {
        let trimmed = NumberFormat {
            digits: 2,
            trimmed: true,
            suffix: b"ms",
        };
        let fixed = NumberFormat {
            trimmed: false,
            ..trimmed
        };
        let limit = i64::MAX / 100 - 2;
        for text in [
            "-0.0ms", "+5.1ms", "12.10ms", ".5ms", "007.1ms", "5.ms", "5ms", "5.123ms", "1.0s",
        ] {
            assert_eq!(trimmed.parse(text.as_bytes(), limit), None);
        }
        assert_eq!(fixed.parse(b"12.10ms", limit), Some(1210));
        assert_eq!(trimmed.parse(b"-0.5ms", limit), Some(-50));
        for value in [-500, -1, 0, 1, 9, 11, 105, 300, limit * 100] {
            for fmt in [trimmed, fixed] {
                let mut text = Vec::new();
                fmt.write(value, &mut text);
                assert_eq!(fmt.parse(&text, limit), Some(value));
            }
        }
    }

    #[test]
    fn tables_preserve_spelling_and_line_endings() {
        let mut csv = String::from("id,group,time,ip,bid,ask,tag,value,other\r\n");
        let mut log = String::new();
        let mut json = String::new();
        for i in 0..512 {
            let ip = format!(
                "{}.{}.{}.{}",
                i % 256,
                (i * 3) % 256,
                (i * 13) % 256,
                255 - i % 256
            );
            let date = format!("2000-02-29T20:45:{:02}Z", i % 60);
            csv.push_str(&format!(
                "{i},g{},{date},{ip},{i}.01,{i}.02,{:08x},{i}ms,{}\r\n",
                i % 3,
                0xa0000000u32 + i,
                if i == 511 { "-0" } else { "1" }
            ));
            log.push_str(&format!("{date}  {ip} {i} event\n"));
            json.push_str(&format!(
                "{{\"field\" : \"str\\\"{i}\", \"n\":{i},\"empty\":\"\"}}\r\n"
            ));
        }
        for (text, kind, nl) in [
            (csv, TX_CSV_COL, 2),
            (log, TX_LOG_TEMPLATE, 1),
            (json, TX_JSON_COL, 2),
        ] {
            round_trip(text.as_bytes(), kind);
            round_trip(&text.as_bytes()[..text.len() - nl], kind);
        }
        assert!(timestamp(b"1900-02-29T12:00:00Z").is_none());
        assert!(timestamp(b"2000-02-29T12:00:00Z").is_some());
    }

    #[test]
    fn unsupported_tables_fall_back_to_text() {
        let mut records = "{\"field\":\"ok\"}\n".repeat(16);
        records.push_str("{\"field\":[0]}\n");
        assert!(Table::json(records.as_bytes()).is_none());
        let mut rows = "a,b\r\n".repeat(17);
        rows.push_str("1,2\n");
        assert!(Table::delimited(rows.as_bytes(), true).is_none());
        assert!(Table::delimited(&b"1 2 3 \n".repeat(16), false).is_none());
    }

    #[test]
    fn tables_stream_bounded_rows() {
        let mut csv = String::from("id,group,ip,hex,note\r\n");
        let mut json = String::new();
        let mut log = String::new();
        for i in 0..6000 {
            csv.push_str(&format!(
                "{i},g{},10.0.0.{},{:08x},row-{i}\r\n",
                i % 4,
                i % 256,
                0xabc00000u32 + i
            ));
            json.push_str(&format!(
                "{{\"id\":{i},\"group\":\"g{}\",\"text\":\"row-{i}\"}}\n",
                i % 4
            ));
            log.push_str(&format!(
                "2024-03-01T00:00:{:02}Z g{} {i} row-{i}\n",
                i % 60,
                i % 4
            ));
        }
        for (data, kind) in [
            (csv, TX_CSV_COL),
            (json, TX_JSON_COL),
            (log, TX_LOG_TEMPLATE),
        ] {
            let bytes = data.as_bytes();
            let table = if kind == TX_JSON_COL {
                Table::json(bytes)
            } else {
                Table::delimited(bytes, kind == TX_CSV_COL)
            }
            .unwrap();
            let c = Columns::encode(&table).unwrap();
            check_streaming(bytes, |out| {
                expand_table(
                    kind,
                    &c.meta,
                    [&table.skeleton, &c.ids, &c.numbers, &c.binary, &c.strings],
                    out,
                )
            });
        }
    }
}
