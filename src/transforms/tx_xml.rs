//! XML, HTML and SVG templates. The writer assigns IDs in order of first use.
//! A zero in the template stands for the contents of one quoted attribute.
//! Text and attribute values each go into their own length and value columns.
use crate::*;
use alloc::{vec, vec::Vec};

const TAG_LIMIT: usize = 2048;
const SLOT_LIMIT: usize = 64;
const GROUP_LIMIT: usize = 512;
const DICT_LIMIT: usize = 4096;

type Attributes = [(usize, usize); SLOT_LIMIT];

/// Return the length including '>' and the positions of the quoted fields.
/// A tag past the size limit is emitted as text. Bound the lookahead even
/// for a long string of '<' characters with no closing delimiter.
fn scan_tag(input: &[u8], fields: &mut Attributes) -> Option<(usize, usize)> {
    let special = matches!(input.get(1)?, b'!' | b'?');
    let mut quote = 0;
    let mut start = 0;
    let mut slots = 0;
    for (i, &b) in input.iter().take(TAG_LIMIT).enumerate().skip(1) {
        if b == 0 {
            return None;
        }
        if quote != 0 {
            if b == quote {
                if !special && slots < SLOT_LIMIT {
                    fields[slots] = (start, i);
                    slots += 1;
                }
                quote = 0;
            }
        } else if b == b'>' {
            return Some((i + 1, slots));
        } else if b == b'"' || b == b'\'' {
            start = i + 1;
            quote = b;
        }
    }
    if input.len() > TAG_LIMIT || input.last() != Some(&b'>') {
        return None;
    }
    // Legacy encoders accept a final '>' inside an unterminated quote.
    // They leave that quote literal but still recognize complete pairs of
    // the opposite delimiter inside it.
    if !special && quote != 0 {
        let other = if quote == b'"' { b'\'' } else { b'"' };
        let mut positions = (start..input.len()).filter(|&i| input[i] == other);
        while slots < SLOT_LIMIT {
            let (Some(a), Some(b)) = (positions.next(), positions.next()) else {
                break;
            };
            fields[slots] = (a + 1, b);
            slots += 1;
        }
    }
    Some((input.len(), slots))
}

#[derive(Default)]
struct Column {
    lengths: Vec<u8>,
    values: Vec<u8>,
}

impl Column {
    #[inline]
    fn push(&mut self, value: &[u8]) {
        self.lengths.put_size(value.len());
        if !value.is_empty() {
            self.values.extend_from_slice(value);
        }
    }
}

#[derive(Clone, Copy)]
struct Groups {
    text: u16,
    first: u16,
}

impl Groups {
    fn assign(tag: &[u8], slots: usize, columns: &mut Vec<Column>) -> Self {
        let reset = matches!(tag[1], b'/' | b'?' | b'!') || tag[tag.len() - 2] == b'/';
        let text = if reset || columns.len() == GROUP_LIMIT {
            0
        } else {
            columns.push(Column::default());
            (columns.len() - 1) as u16
        };
        let first = if slots != 0 && columns.len() + slots <= GROUP_LIMIT {
            let start = columns.len();
            columns.resize_with(start + slots, Column::default);
            start as u16
        } else {
            0
        };
        Self { text, first }
    }

    #[inline]
    fn column(self, slot: usize) -> usize {
        if self.first == 0 {
            0
        } else {
            usize::from(self.first) + slot
        }
    }
}

struct Tag {
    off: u32,
    len: u32,
    hash: usize,
    groups: Groups,
}

struct Dictionary {
    pool: Vec<u8>,
    tags: Vec<Tag>,
    ids: Vec<u16>,
}

impl Dictionary {
    fn new() -> Self {
        Self {
            pool: Vec::with_capacity(4096),
            tags: Vec::new(),
            ids: vec![0; 64],
        }
    }

    // Only the ID is serialized. Always compare the entire template before
    // reusing it, including on hash collisions.
    fn hash(bytes: &[u8]) -> usize {
        let (words, tail) = bytes.as_chunks::<8>();
        let mut h = bytes.len() as u64;
        for &word in words {
            h = (h ^ u64::from_le_bytes(word)).wrapping_mul(0x9E3779B185EBCA87);
        }
        let mut last = [0u8; 8];
        last[..tail.len()].copy_from_slice(tail);
        h = (h ^ u64::from_le_bytes(last)).wrapping_mul(0xC2B2AE3D27D4EB4F);
        (h ^ (h >> 32)) as usize
    }

    fn intern(
        &mut self,
        template: &[u8],
        slots: usize,
        columns: &mut Vec<Column>,
    ) -> Option<(usize, Groups)> {
        if self.tags.len() * 10 >= self.ids.len() * 7 {
            self.ids = vec![0; self.ids.len() * 2];
            let mask = self.ids.len() - 1;
            for (i, tag) in self.tags.iter().enumerate() {
                let mut slot = tag.hash & mask;
                while self.ids[slot] != 0 {
                    slot = (slot + 1) & mask;
                }
                self.ids[slot] = (i + 1) as u16;
            }
        }
        let h = Self::hash(template);
        let mask = self.ids.len() - 1;
        let mut slot = h & mask;
        while self.ids[slot] != 0 {
            let id = usize::from(self.ids[slot]);
            let tag = &self.tags[id - 1];
            if tag.hash == h && tag.len as usize == template.len() {
                let start = tag.off as usize;
                if &self.pool[start..start + tag.len as usize] == template {
                    return Some((id, tag.groups));
                }
            }
            slot = (slot + 1) & mask;
        }
        if self.tags.len() == DICT_LIMIT {
            return None;
        }
        let groups = Groups::assign(template, slots, columns);
        let off = self.pool.len() as u32;
        self.pool.extend_from_slice(template);
        self.tags.push(Tag {
            off,
            len: template.len() as u32,
            hash: h,
            groups,
        });
        let id = self.tags.len();
        self.ids[slot] = id as u16;
        Some((id, groups))
    }

    fn encode(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.pool.len() + self.tags.len() * 6 + 4);
        bytes.put_size(self.tags.len());
        for tag in &self.tags {
            let start = tag.off as usize;
            bytes.put_field(&self.pool[start..start + tag.len as usize]);
            bytes.put_size(usize::from(tag.groups.text));
            bytes.put_size(usize::from(tag.groups.first));
        }
        bytes
    }
}

struct Markup {
    header: Vec<u8>,
    streams: [Vec<u8>; 4],
}

fn split_markup(mut input: &[u8]) -> Option<Markup> {
    let mut ops = Vec::with_capacity(input.len() / 8 + 64);
    let mut columns = vec![Column::default()];
    let mut dictionary = Dictionary::new();
    let mut fields = [(0, 0); SLOT_LIMIT];
    let mut scratch = Vec::with_capacity(128);
    let mut active = 0;
    let mut hits = 0;
    while let Some(&first) = input.first() {
        if first == b'<' {
            if let Some((len, slots)) = scan_tag(input, &mut fields) {
                let tag = &input[..len];
                let attrs = &fields[..slots];
                let template = if slots == 0 {
                    tag
                } else {
                    scratch.clear();
                    let mut start = 0;
                    for &(a, b) in attrs {
                        scratch.extend_from_slice(&tag[start..a]);
                        scratch.push(0);
                        start = b;
                    }
                    scratch.extend_from_slice(&tag[start..]);
                    &scratch
                };
                if let Some((id, groups)) = dictionary.intern(template, slots, &mut columns) {
                    ops.put_size(id);
                    for (i, &(a, b)) in attrs.iter().enumerate() {
                        columns[groups.column(i)].push(&tag[a..b]);
                    }
                    active = usize::from(groups.text);
                    hits += 1;
                    input = &input[len..];
                    continue;
                }
            }
        }
        let len = crate::find_byte(&input[1..], b'<').map_or(input.len(), |i| i + 1);
        ops.push(0);
        columns[active].push(&input[..len]);
        input = &input[len..];
    }
    if hits < 16 {
        return None;
    }
    let dictionary = dictionary.encode();
    let mut header = Vec::new();
    header.put_size(columns.len());
    let mut lengths = Vec::with_capacity(columns.iter().map(|c| c.lengths.len()).sum());
    let mut values = Vec::with_capacity(columns.iter().map(|c| c.values.len()).sum());
    for c in columns {
        header.put_size(c.lengths.len());
        header.put_size(c.values.len());
        lengths.extend_from_slice(&c.lengths);
        values.extend_from_slice(&c.values);
    }
    Some(Markup {
        header,
        streams: [dictionary, ops, lengths, values],
    })
}

pub(crate) unsafe fn tx_xml_forward(data: *mut u8, len: usize, out: *mut KramTxOut) -> bool {
    if len < 128 {
        return false;
    }
    let Some(xml) = split_markup(core::slice::from_raw_parts(data, len)) else {
        return false;
    };
    *out = KramTxOut::new(TX_XML_SPLIT);
    (*out).meta = xml.header;
    let classes = [
        SCLASS_SKELETON,
        SCLASS_COLUMN_SMALL_IDS,
        SCLASS_COLUMN_NUMERIC,
        SCLASS_XML_MARKUP,
    ];
    for (class, stream) in classes.into_iter().zip(xml.streams) {
        (*out).push(class, stream);
    }
    true
}

#[derive(Clone, Copy)]
struct Reader {
    len_pos: usize,
    len_end: usize,
    val_pos: usize,
    val_end: usize,
}

impl Reader {
    #[inline]
    fn append(&mut self, lengths: &[u8], values: &[u8], out: &mut Restored) -> Option<()> {
        let len = usize::try_from(read_varint(&lengths[..self.len_end], &mut self.len_pos)?).ok()?;
        let next = self.val_pos.checked_add(len)?;
        if next > self.val_end {
            return None;
        }
        if len != 0 {
            out.append(&values[self.val_pos..next])?;
            self.val_pos = next;
        }
        Some(())
    }
}

// A single set of offsets per template avoids rescanning repeated markup.
// Keep a bounded fallback for older templates outside the writer's limits.
struct Template<'a> {
    bytes: &'a [u8],
    slot_start: u32,
    slot_end: u32,
    groups: Groups,
    indexed: bool,
}

pub(crate) fn restore_markup(header: &[u8], streams: [&[u8]; 4], out: &mut Restored) -> Option<()> {
    let mut meta = Decoder::new(header);
    let count = usize::try_from(meta.varint()?).ok()?;
    if !(1..=4096).contains(&count) || count > meta.remaining() / 2 {
        return None;
    }
    let mut dictionary = Decoder::new(streams[0]);
    let mut ops = Decoder::new(streams[1]);
    let lengths_all = streams[2];
    let values_all = streams[3];
    let n = usize::try_from(dictionary.varint()?).ok()?;
    if n > 8192 || n > dictionary.remaining() / 3 {
        return None;
    }
    let mut tags = Vec::with_capacity(n);
    let mut offsets = Vec::<u16>::new();
    for _ in 0..n {
        let bytes = dictionary.field()?;
        let text = usize::try_from(dictionary.varint()?).ok()?;
        let first = usize::try_from(dictionary.varint()?).ok()?;
        if text >= count || first >= count {
            return None;
        }
        let start = offsets.len();
        let mut indexed = bytes.len() <= TAG_LIMIT;
        if indexed {
            let mut scan = 0;
            while let Some(rel) = crate::find_byte(&bytes[scan..], 0) {
                let pos = scan + rel;
                if offsets.len() - start == SLOT_LIMIT {
                    offsets.truncate(start);
                    indexed = false;
                    break;
                }
                offsets.push(pos as u16);
                scan = pos + 1;
            }
        }
        tags.push(Template {
            bytes,
            slot_start: start as u32,
            slot_end: offsets.len() as u32,
            groups: Groups {
                text: text as u16,
                first: first as u16,
            },
            indexed,
        });
    }
    let mut readers = Vec::with_capacity(count);
    let mut lpos = 0usize;
    let mut vpos = 0usize;
    for _ in 0..count {
        let ll = usize::try_from(meta.varint()?).ok()?;
        let vl = usize::try_from(meta.varint()?).ok()?;
        if ll > lengths_all.len() - lpos || vl > values_all.len() - vpos {
            return None;
        }
        readers.push(Reader {
            len_pos: lpos,
            len_end: lpos + ll,
            val_pos: vpos,
            val_end: vpos + vl,
        });
        lpos += ll;
        vpos += vl;
    }
    if lpos != lengths_all.len() || vpos != values_all.len() {
        return None;
    }

    let mut active = 0usize;
    while ops.remaining() != 0 {
        let op = usize::try_from(ops.varint()?).ok()?;
        if op == 0 {
            readers[active].append(lengths_all, values_all, out)?;
            continue;
        }
        let tag = tags.get(op - 1)?;
        let mut start = 0;
        if tag.indexed {
            for (slot, &offset) in offsets[tag.slot_start as usize..tag.slot_end as usize]
                .iter()
                .enumerate()
            {
                let i = usize::from(offset);
                if i > start {
                    out.append(&tag.bytes[start..i])?;
                }
                readers
                    .get_mut(tag.groups.column(slot))?
                    .append(lengths_all, values_all, out)?;
                start = i + 1;
            }
        } else {
            let mut slot = 0;
            while let Some(rel) = crate::find_byte(&tag.bytes[start..], 0) {
                if rel != 0 {
                    out.append(&tag.bytes[start..start + rel])?;
                }
                readers
                    .get_mut(tag.groups.column(slot))?
                    .append(lengths_all, values_all, out)?;
                slot += 1;
                start += rel + 1;
            }
        }
        if start < tag.bytes.len() {
            out.append(&tag.bytes[start..])?;
        }
        active = usize::from(tag.groups.text);
    }
    readers
        .iter()
        .all(|r| r.len_pos == r.len_end && r.val_pos == r.val_end)
        .then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restore(markup: &Markup) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        restore_markup(
            &markup.header,
            markup.streams.each_ref().map(|s| s.as_slice()),
            &mut Restored::buffer(&mut bytes),
        )?;
        Some(bytes)
    }

    #[test]
    fn stream_markup_with_large_text_and_repeated_slots() {
        let mut bytes = b"<x id='34'>content</x>".repeat(16384);
        bytes.extend(core::iter::repeat_n(b'x', Restored::BLOCK + 13));
        bytes.extend_from_slice(b"<end/>");
        let markup = split_markup(&bytes).unwrap();
        check_streaming(&bytes, |out| {
            restore_markup(
                &markup.header,
                markup.streams.each_ref().map(Vec::as_slice),
                out,
            )
        });
    }

    #[test]
    fn quoted_slots_and_literal_boundaries() {
        let mut input = b"<?xml version=\"1.0\"?>\r\n".to_vec();
        for n in [0, 1, 15, 16, 17, 31, 32, 33, 63, 64, 65, 2047, 2048, 2049] {
            input.extend_from_slice(b"<row attr='a>b' second=\"\">");
            input.extend(core::iter::repeat_n(b'x', n));
            input.extend_from_slice(b"</row><item");
            for _ in 0..n.min(65) {
                input.extend_from_slice(b" a=\"value\"");
            }
            input.extend_from_slice(b"/>");
        }
        input.extend_from_slice(b"<bad\0tag><missing a='b\"c\">");
        let mut split = split_markup(&input).unwrap();
        assert_eq!(restore(&split), Some(input));
        for i in 0..4 {
            let last = split.streams[i].pop().unwrap();
            assert!(restore(&split).is_none());
            split.streams[i].push(last);
        }
    }

    #[test]
    fn context_and_dictionary_limits_preserve_text() {
        let mut input = Vec::new();
        for i in 0..(DICT_LIMIT + 16) {
            input.extend_from_slice(
                alloc::format!("<tag{i} x='{i}' y=\"\"><child/>data</tag{i}>").as_bytes(),
            );
        }
        let split = split_markup(&input).unwrap();
        assert_eq!(
            Decoder::new(&split.header).varint(),
            Some(GROUP_LIMIT as u64)
        );
        assert_eq!(
            Decoder::new(&split.streams[0]).varint(),
            Some(DICT_LIMIT as u64)
        );
        assert_eq!(restore(&split), Some(input));
    }

    #[test]
    fn restore_unindexed_legacy_template() {
        let mut tmpl = b"<wide".to_vec();
        let mut expected = b"<wide".to_vec();
        let mut lengths = Vec::new();
        let mut values = Vec::new();
        for _ in 0..66 {
            tmpl.extend_from_slice(b" k=\"\0\"");
            expected.extend_from_slice(b" k=\"ok\"");
            lengths.put_size(2);
            values.extend_from_slice(b"ok");
        }
        tmpl.extend_from_slice(b"/>");
        expected.extend_from_slice(b"/>");

        let mut dict = Vec::new();
        dict.put_size(1);
        dict.put_field(&tmpl);
        dict.put_size(0);
        dict.put_size(0);

        let mut ops = Vec::new();
        ops.put_size(1);

        let mut header = Vec::new();
        header.put_size(1);
        header.put_size(lengths.len());
        header.put_size(values.len());

        let mut out = Vec::new();
        restore_markup(
            &header,
            [&dict, &ops, &lengths, &values],
            &mut Restored::buffer(&mut out),
        )
        .unwrap();
        assert_eq!(out, expected);
    }
}
