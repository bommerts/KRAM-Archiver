//! Byte-pair tokenizer for the neural archive codec. Vocabulary entries
//! reference a single byte pool. Only the loading pass needs the reverse
//! lookup from a byte string to its token ID.
use crate::*;
use alloc::{boxed::Box, vec, vec::Vec};

const MAX_TOKENS: usize = 1 << 20;
const MISSING: u32 = u32::MAX;

#[derive(Default, Clone, Copy)]
struct Token {
    start: u32,
    end: u32,
}

#[derive(Clone, Copy, Default)]
struct Merge {
    key: u64,
    rank: u32,
    id: u32,
}

pub(crate) struct Vocabulary {
    bytes: Vec<u8>,
    tokens: Vec<Token>,
    singles: [u32; 256],
    rules: Vec<Merge>,
}

// GPT-2 maps printable byte values to their own Unicode code point,
// then maps the remaining byte values from U+0100 upwards in byte order.
const BYTE_MAP: [u16; 512] = {
    let mut map = [u16::MAX; 512];
    let mut extra = 256;
    let mut b = 0;
    while b < 256 {
        if matches!(b,33..=126 | 161..=172 | 174..=255) {
            map[b] = b as u16;
        } else {
            map[extra] = b as u16;
            extra += 1;
        }
        b += 1;
    }
    map
};

struct Json<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Json<'_> {
    fn seek(&mut self, key: &[u8]) -> Option<()> {
        self.pos += self.bytes[self.pos..]
            .windows(key.len())
            .position(|s| s == key)?
            + key.len();
        Some(())
    }
    fn skip(&mut self) {
        while matches!(
            self.bytes.get(self.pos),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b',')
        ) {
            self.pos += 1;
        }
    }
    fn byte(&mut self) -> Option<u8> {
        let value = *self.bytes.get(self.pos)?;
        self.pos += 1;
        Some(value)
    }
    fn number(&mut self) -> Option<usize> {
        let start = self.pos;
        let mut n = 0;
        while let Some(&b @ b'0'..=b'9') = self.bytes.get(self.pos) {
            n = n * 10 + usize::from(b - b'0');
            if n >= MAX_TOKENS {
                return None;
            }
            self.pos += 1;
        }
        (self.pos != start).then_some(n)
    }
    fn escaped(&mut self) -> Option<usize> {
        Some(match self.byte()? {
            b'u' => {
                let mut cp = 0;
                for _ in 0..4 {
                    let digit = (self.byte()? as char).to_digit(16)?;
                    cp = cp * 16 + digit as usize;
                }
                cp
            }
            b @ (b'"' | b'\\' | b'/') => usize::from(b),
            b'b' => 8,
            b'f' => 12,
            b'n' => 10,
            b'r' => 13,
            b't' => 9,
            _ => return None,
        })
    }
    // Append the decoded string directly to the reused byte buffer.
    // Skip entries outside the GPT-2 byte alphabet but consume their
    // complete string, so the ranks of later rules do not move.
    fn string(&mut self, raw: &mut Vec<u8>, pair: bool) -> Option<(bool, Option<usize>)> {
        if self.byte()? != b'"' {
            return None;
        }
        let mut valid = true;
        let mut split = None;
        loop {
            let b = self.byte()?;
            let cp = match b {
                b'"' => break,
                b'\\' => self.escaped()?,
                0..=127 => usize::from(b),
                0xc2..=0xc7 => {
                    let tail = self.byte()?;
                    if tail & 0xc0 != 0x80 {
                        return None;
                    }
                    (usize::from(b & 31) << 6) | usize::from(tail & 63)
                }
                _ => {
                    valid = false;
                    continue;
                }
            };
            if pair && cp == 32 && split.is_none() {
                split = Some(raw.len());
            } else if let Some(&b @ 0..=255) = BYTE_MAP.get(cp) {
                raw.push(b as u8);
            } else {
                valid = false;
            }
        }
        Some((valid, split))
    }
    fn pair(&mut self, raw: &mut Vec<u8>) -> Option<Option<usize>> {
        raw.clear();
        match self.bytes.get(self.pos)? {
            b'"' => {
                let (valid, split) = self.string(raw, true)?;
                Some(split.filter(|_| valid))
            }
            b'[' => {
                self.pos += 1;
                self.skip();
                let (first, _) = self.string(raw, false)?;
                let split = raw.len();
                self.skip();
                let (second, _) = self.string(raw, false)?;
                self.skip();
                if self.byte()? != b']' {
                    return None;
                }
                Some((first && second).then_some(split))
            }
            _ => None,
        }
    }
}

fn byte_hash(bytes: &[u8]) -> usize {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    (h ^ (h >> 32)) as usize
}

#[inline]
fn pair_key(a: u32, b: u32) -> u64 {
    ((u64::from(a) + 1) << 32) | (u64::from(b) + 1)
}

#[inline]
fn pair_slot(key: u64, mask: usize) -> usize {
    let k = key.wrapping_mul(0x9e3779b97f4a7c15);
    ((k >> 32) as usize) & mask
}

impl Vocabulary {
    pub(crate) fn len(&self) -> usize {
        self.tokens.len()
    }

    pub(crate) fn token(&self, id: u32) -> Option<&[u8]> {
        let t = self.tokens.get(id as usize)?;
        if t.start == 0 {
            return None;
        }
        self.bytes.get(t.start as usize..t.end as usize)
    }

    fn token_id(&self, table: &[u32], text: &[u8]) -> Option<u32> {
        let mask = table.len() - 1;
        let mut slot = byte_hash(text) & mask;
        while table[slot] != MISSING {
            let id = table[slot];
            if self.token(id) == Some(text) {
                return Some(id);
            }
            slot = (slot + 1) & mask;
        }
        None
    }

    fn add_rule(&mut self, rule: Merge) -> bool {
        let mask = self.rules.len() - 1;
        let mut slot = pair_slot(rule.key, mask);
        while self.rules[slot].key != 0 {
            if self.rules[slot].key == rule.key {
                return false;
            }
            slot = (slot + 1) & mask;
        }
        self.rules[slot] = rule;
        true
    }

    pub(crate) fn parse(data: &[u8]) -> Option<Self> {
        let mut input = Json {
            bytes: data,
            pos: 0,
        };
        input.seek(b"\"vocab\"")?;
        input.seek(b"{")?;
        let mut raw = Vec::with_capacity(256);
        let mut result = Self {
            bytes: vec![0],
            tokens: Vec::new(),
            singles: [0; 256],
            rules: Vec::new(),
        };
        result.tokens.reserve_exact((data.len() / 24).min(160000));
        result.bytes.reserve_exact((data.len() / 7).min(2 << 20));
        loop {
            input.skip();
            if input.bytes.get(input.pos) == Some(&b'}') {
                input.pos += 1;
                break;
            }
            raw.clear();
            let (valid, _) = input.string(&mut raw, false)?;
            input.skip();
            if input.byte()? != b':' {
                return None;
            }
            input.skip();
            let id = input.number()?;
            if id >= result.tokens.len() {
                result.tokens.resize(id + 1, Token::default());
            }
            if valid {
                let start = result.bytes.len() as u32;
                result.bytes.extend_from_slice(&raw);
                result.tokens[id] = Token {
                    start,
                    end: u32::try_from(result.bytes.len()).ok()?,
                };
                if let [b] = raw.as_slice() {
                    result.singles[*b as usize] = id as u32;
                }
            }
        }
        let len = result.tokens.len();
        if len == 0 {
            return None;
        }
        let mut by_text = vec![MISSING; (len * 2).next_power_of_two()];
        let mask = by_text.len() - 1;
        for id in 0..len as u32 {
            let Some(text) = result.token(id) else {
                continue;
            };
            let mut slot = byte_hash(text) & mask;
            while by_text[slot] != MISSING {
                slot = (slot + 1) & mask;
            }
            by_text[slot] = id;
        }
        input.seek(b"\"merges\"")?;
        input.seek(b"[")?;
        result.rules.resize(
            (len + len / 2).max(16).next_power_of_two(),
            Merge::default(),
        );
        let mut used = 0;
        let mut rank = 0u32;
        loop {
            input.skip();
            if input.bytes.get(input.pos) == Some(&b']') {
                break;
            }
            let position = rank;
            rank = rank.checked_add(1)?;
            let Some(split) = input.pair(&mut raw)? else {
                continue;
            };
            let Some(a) = result.token_id(&by_text, &raw[..split]) else {
                continue;
            };
            let Some(b) = result.token_id(&by_text, &raw[split..]) else {
                continue;
            };
            let Some(id) = result.token_id(&by_text, &raw) else {
                continue;
            };
            if used * 4 >= result.rules.len() * 3 {
                let size = result.rules.len() * 2;
                if size > MAX_TOKENS * 2 {
                    return None;
                }
                let old = core::mem::replace(&mut result.rules, vec![Merge::default(); size]);
                for m in old {
                    if m.key != 0 {
                        result.add_rule(m);
                    }
                }
            }
            used += usize::from(result.add_rule(Merge {
                key: pair_key(a, b),
                rank: position,
                id,
            }));
        }
        Some(result)
    }

    #[inline]
    fn score(&self, a: u32, b: u32) -> u64 {
        let key = pair_key(a, b);
        let mask = self.rules.len() - 1;
        let mut slot = pair_slot(key, mask);
        loop {
            let entry = &self.rules[slot];
            if entry.key == 0 {
                return u64::MAX;
            }
            if entry.key == key {
                return (u64::from(entry.rank) << 32) | u64::from(entry.id);
            }
            slot = (slot + 1) & mask;
        }
    }

    // Replace every disjoint occurrence of the lowest-ranked pair. Only
    // pairs touching a replacement need a new lookup on the next pass.
    fn encode_chunk(&self, text: &[u8], result: &mut Vec<u32>) {
        if text.len() == 1 {
            result.push(self.singles[text[0] as usize]);
            return;
        }
        let mut ids = [0u32; 128];
        let mut prices = [u64::MAX; 128];
        let mut n = text.len();
        ids[0] = self.singles[text[0] as usize];
        for i in 1..n {
            ids[i] = self.singles[text[i] as usize];
            prices[i - 1] = self.score(ids[i - 1], ids[i]);
        }
        while n > 1 {
            let best = prices[..n - 1].iter().copied().min().unwrap_or(u64::MAX);
            if best == u64::MAX {
                break;
            }
            let (mut read, mut write) = (0, 0);
            let mut replaced = false;
            while read < n {
                let hit = read + 1 < n && prices[read] == best;
                let id = if hit { best as u32 } else { ids[read] };
                if write > 0 {
                    prices[write - 1] = if replaced || hit {
                        self.score(ids[write - 1], id)
                    } else {
                        prices[read - 1]
                    };
                }
                ids[write] = id;
                write += 1;
                read += 1 + usize::from(hit);
                replaced = hit;
            }
            n = write;
        }
        result.extend_from_slice(&ids[..n]);
    }

    pub(crate) fn encode(&self, data: &[u8]) -> Vec<u32> {
        let mut ids = Vec::with_capacity(data.len() / 2 + 256);
        // A bounded cache of byte and ID ranges reuses repeated words.
        // Compare the bytes before using a hit, including after collisions.
        let mut cache = [(0usize, 0usize, 0usize, 0usize); 1024];
        let mut pos = 0;
        while pos < data.len() {
            let n = chunk_len(&data[pos..]);
            let word = &data[pos..pos + n];
            if n < 3 {
                self.encode_chunk(word, &mut ids);
            } else {
                let slot = &mut cache[byte_hash(word) & 1023];
                let (start, len, first, end) = *slot;
                if len == n && data[start..start + n] == *word {
                    ids.extend_from_within(first..end);
                } else {
                    let first = ids.len();
                    self.encode_chunk(word, &mut ids);
                    *slot = (pos, n, first, ids.len());
                }
            }
            pos += n;
        }
        ids
    }

    pub(crate) fn matches(&self, ids: &[u32], mut data: &[u8]) -> bool {
        for &id in ids {
            let Some(rest) = self.token(id).and_then(|t| data.strip_prefix(t)) else {
                return false;
            };
            data = rest;
        }
        data.is_empty()
    }

    // The caller owns the output buffer. Never expand a damaged sequence
    // past the raw byte count in the archive.
    pub(crate) unsafe fn decode_into(
        &self,
        ids: &[u32],
        out: &mut KramBuf,
        limit: usize,
    ) -> Result<(), usize> {
        for (index, &id) in ids.iter().enumerate() {
            let token = self.token(id).ok_or(index)?;
            if token.len() > limit.saturating_sub(out.len) {
                return Err(index);
            }
            out.append(token);
        }
        Ok(())
    }
}

// These byte-level boundaries are part of the KRAM neural codec. As in
// the C encoder, every non-ASCII byte is treated as part of a word.
fn chunk_len(data: &[u8]) -> usize {
    fn letter(b: u8) -> bool {
        b.is_ascii_alphabetic() || b >= 128
    }
    fn newline(b: u8) -> bool {
        matches!(b, b'\r' | b'\n')
    }
    fn space(b: u8) -> bool {
        matches!(b, b' ' | b'\t' | 11 | 12)
    }
    fn punct(b: u8) -> bool {
        !letter(b) && !b.is_ascii_digit() && !space(b) && !newline(b)
    }
    let first = data[0];
    if first == b'\'' && data.len() > 1 {
        let next = data[1].to_ascii_lowercase();
        if matches!(next, b's' | b't' | b'm' | b'd') {
            return 2;
        }
        if data.len() > 2
            && matches!(
                (next, data[2].to_ascii_lowercase()),
                (b'r' | b'v', b'e') | (b'l', b'l')
            )
        {
            return 3;
        }
    }
    if first.is_ascii_digit() {
        return 1;
    }
    let max = data.len().min(128);
    if letter(first) || (!newline(first) && max > 1 && letter(data[1])) {
        let mut n = 1;
        while n < max && letter(data[n]) {
            n += 1;
        }
        return n;
    }
    if punct(first) || (first == b' ' && max > 1 && punct(data[1])) {
        let mut n = 1;
        while n < max && punct(data[n]) {
            n += 1;
        }
        while n < max && newline(data[n]) {
            n += 1;
        }
        return n;
    }
    let max = max.min(64);
    let mut n = 0;
    while n < max && space(data[n]) {
        n += 1;
    }
    if n < data.len() && newline(data[n]) {
        while n < max && newline(data[n]) {
            n += 1;
        }
    } else if n > 1 && n < data.len() && !space(data[n]) {
        n -= 1;
    }
    n.max(1)
}

pub(crate) unsafe fn load_bpe(path: *mut i8) -> Option<Box<Vocabulary>> {
    let mut raw = KramBuf::EMPTY;
    let ok = kram_read_file(path, &mut raw);
    let data = raw.take_vec();
    if !ok {
        return None;
    }
    Vocabulary::parse(&data).map(Box::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_order_replaces_all_disjoint_pairs() {
        let source=br#"{"model":{"vocab":{"a":0,"b":1,"ab":2,"aa":3,"aab":4,"abab":5,"\u0120":6,"\u0120a":7},
            "merges":[["a","b"],"a a",["a","ab"], "ab ab", "\u0120 a"]}}"#;
        let bpe = Vocabulary::parse(source).unwrap();
        assert_eq!(bpe.encode(b"aaa"), [3, 0]);
        assert_eq!(bpe.encode(b"aab"), [4]);
        assert_eq!(bpe.encode(b"abab"), [5]);
        assert_eq!(bpe.encode(b" a"), [7]);
        let text = b"abab abab abab abab";
        let ids = bpe.encode(text);
        assert!(bpe.matches(&ids, text));
        assert!(!bpe.matches(&ids, &text[1..]));
        assert!(!bpe.matches(&[8], b""));
        let mut buf = KramBuf::EMPTY;
        unsafe {
            assert_eq!(bpe.decode_into(&[5, 4], &mut buf, 6), Err(1));
            assert_eq!(buf.take_vec(), b"abab");
            assert_eq!(bpe.decode_into(&[u32::MAX], &mut buf, 8), Err(0));
        }
    }

    #[test]
    fn word_boundaries_follow_the_archive_tokenizer() {
        let mut data = &b"one's I'LL 77   a  \r\n !?\n\xee\xab\xad"[..];
        for word in [
            &b"one"[..],
            b"'s",
            b" I",
            b"'LL",
            b" ",
            b"7",
            b"7",
            b"  ",
            b" a",
            b"  \r\n",
            b" !?\n",
            b"\xee\xab\xad",
        ] {
            let (actual, rest) = data.split_at(chunk_len(data));
            assert_eq!(actual, word);
            data = rest;
        }
        assert!(data.is_empty());
        assert_eq!(chunk_len(&[b'a'; 129]), 128);
        assert_eq!(chunk_len(&[b' '; 65]), 64);
        let mut at_limit = [b' '; 65];
        at_limit[64] = b'z';
        assert_eq!(chunk_len(&at_limit), 63);
    }

    #[test]
    fn partial_or_oversized_tokens_fail_without_unbounded_tables() {
        let source = br#"{"vocab":{"a":0,"\u0100":1},"merges":[["a","a"]]}"#;
        for cut in 0..source.len() - 2 {
            assert!(Vocabulary::parse(&source[..cut]).is_none());
        }
        let bpe = Vocabulary::parse(source).unwrap();
        assert_eq!(bpe.token(1), Some(&b"\0"[..]));
        assert!(Vocabulary::parse(br#"{"vocab":{"a":999999999},"merges":[]}"#).is_none());
        assert!(Vocabulary::parse(br#"{"vocab":{"a":0},"merges":["\u0g00"]}"#).is_none());
    }
}
