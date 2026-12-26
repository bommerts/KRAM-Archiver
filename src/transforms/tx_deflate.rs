//! Reverse the Deflate streams that Kram can reproduce exactly. Metadata
//! describes their positions and recipes. Unmatched data stays verbatim.
use crate::*;
use alloc::vec::Vec;
use core::ffi::CStr;

#[derive(Clone, Copy)]
struct DeflateRecipe {
    level: i32,
    mem_level: i32,
    strategy: i32,
}

// KRAM stores a three-byte recipe only after regenerating the exact input.
// Failed trials release all native state before the next recipe starts.
pub(crate) const MAX_PLAIN: usize = 64 << 20;
const PROBE_STEP: usize = 64;
const PROBE_COUNT: usize = 16;
const PROBE_BYTES: usize = 2048;
const Z_OK: i32 = 0;
const Z_STREAM_END: i32 = 1;
const Z_FINISH: i32 = 4;
const RAW_WINDOW: i32 = -15;
const Z_DEFLATED: i32 = 8;
const STREAM_SIZE: i32 = size_of::<z_stream_s>() as i32;

unsafe fn raw_inflate(
    input: &[u8],
    plain: &mut KramBuf,
    search: &mut Search<'_>,
    limit: usize,
) -> bool {
    let (comp, len) = (input.as_ptr().cast_mut(), input.len());
    // All nonzero recipes fill 16,383 or 32,767 symbol slots before
    // ending a non-final Huffman block. Every symbol emits at least one
    // byte. Level zero uses stored blocks and never takes this branch.
    let mut first_block = matches!(input[0] & 7, 2 | 4);
    const Z_BLOCK: i32 = 5;
    let mut zs: z_stream_s = core::mem::zeroed();
    if inflateInit2_(&mut zs, RAW_WINDOW, cstr!("1.4"), STREAM_SIZE) != Z_OK {
        return false;
    }
    let mut offset = 0;
    let mut sentinel = 0;
    let ok = loop {
        if zs.avail_in == 0 && offset < len {
            let n = (len - offset).min(u32::MAX as usize);
            zs.next_in = comp.add(offset);
            zs.avail_in = n as u32;
            offset += n;
        }
        let (data, space) = plain.decode_window(limit, &mut sentinel);
        zs.next_out = data;
        zs.avail_out = space as u32;
        let ret = inflate(&mut zs, if first_block { Z_BLOCK } else { 0 });
        let have = space - zs.avail_out as usize;
        if have > limit - plain.len {
            search.needs_retry = limit < MAX_PLAIN;
            break false;
        }
        let before = plain.len;
        plain.len += have;
        if first_block {
            if plain.len >= 16383 {
                first_block = false;
            } else if zs.data_type & 128 != 0 {
                break false;
            }
        }
        if before < 65536 && plain.len >= 65536 && !search.advance(&plain.bytes()[..65536], false) {
            break false;
        }
        if ret == Z_STREAM_END {
            break offset == len && zs.avail_in == 0;
        }
        if ret != Z_OK || (zs.avail_in == 0 && offset == len && have == 0) {
            break false;
        }
    };
    inflateEnd(&mut zs);
    ok
}

impl DeflateRecipe {
    const fn new(level: i32, mem_level: i32, strategy: i32) -> Self {
        Self {
            level,
            mem_level,
            strategy,
        }
    }

    unsafe fn open(&self, zs: &mut z_stream_s) -> bool {
        deflateInit2_(
            zs,
            self.level,
            Z_DEFLATED,
            RAW_WINDOW,
            self.mem_level,
            self.strategy,
            cstr!("1.4"),
            STREAM_SIZE,
        ) == Z_OK
    }

    unsafe fn encode(
        &self,
        plain: *mut u8,
        len: usize,
        dest: *mut KramBuf,
        expected: Option<&[u8]>,
    ) -> bool {
        let mut zs: z_stream_s = core::mem::zeroed();
        if !self.open(&mut zs) {
            return false;
        }
        // Stored blocks depend on avail_out, so level zero must keep 64 KiB.
        // Other levels can compare short slices without forcing a flush.
        let ok = if self.level == 0 {
            run_deflate::<65536>(&mut zs, plain, len, dest, expected)
        } else {
            run_deflate::<4096>(&mut zs, plain, len, dest, expected)
        };
        deflateEnd(&mut zs);
        ok
    }
}

// Keeping the two stack frames separate matters when a folder has many
// workers. zlib initializes exactly the bytes preceding its output cursor.
#[inline(never)]
unsafe fn run_deflate<const N: usize>(
    zs: &mut z_stream_s,
    plain: *mut u8,
    len: usize,
    dest: *mut KramBuf,
    expected: Option<&[u8]>,
) -> bool {
    let mut tmp = core::mem::MaybeUninit::<[u8; N]>::uninit();
    let mut offset = 0;
    let mut matched = 0;
    loop {
        if zs.avail_in == 0 && offset < len {
            let n = (len - offset).min(i32::MAX as usize);
            zs.next_in = plain.add(offset);
            zs.avail_in = n as u32;
            offset += n;
        }
        zs.next_out = tmp.as_mut_ptr().cast();
        zs.avail_out = N as u32;
        let status = deflate(zs, if offset == len { Z_FINISH } else { 0 });
        if status != Z_OK && status != Z_STREAM_END {
            return false;
        }
        let n = N - zs.avail_out as usize;
        let written = core::slice::from_raw_parts(tmp.as_ptr().cast::<u8>(), n);
        if let Some(original) = expected {
            if n > original.len() - matched || written != &original[matched..matched + n] {
                return false;
            }
            matched += n;
        } else {
            (*dest).append(written);
        }
        if status == Z_STREAM_END {
            return expected.is_none_or(|s| matched == s.len());
        }
    }
}

// Adding a nonzero recipe with memory level below 8 requires revisiting
// the minimum non-final Huffman block size in raw_inflate.
const RECIPES: [DeflateRecipe; 16] = {
    let mut table = [DeflateRecipe::new(6, 8, 0); 16];
    let levels = [6, 9, 1, 2, 3, 4, 5, 7, 8];
    let mut i = 0;
    while i < levels.len() {
        table[i].level = levels[i];
        i += 1;
    }
    table[9] = DeflateRecipe::new(6, 9, 0);
    table[10] = DeflateRecipe::new(9, 9, 0);
    table[11] = DeflateRecipe::new(6, 8, 1);
    table[12] = DeflateRecipe::new(9, 8, 1);
    table[13] = DeflateRecipe::new(6, 8, 3);
    table[14] = DeflateRecipe::new(6, 8, 2);
    table[15] = DeflateRecipe::new(0, 8, 0);
    table
};

unsafe fn match_positions(input: &[u8]) -> Option<[u16; PROBE_COUNT]> {
    let mut zs: z_stream_s = core::mem::zeroed();
    if input.is_empty()
        || input.len() > u32::MAX as usize
        || input[0] & 6 == 0
        || inflateInit2_(&mut zs, RAW_WINDOW, cstr!("1.4"), STREAM_SIZE) != Z_OK
    {
        return None;
    }
    zs.next_in = input.as_ptr().cast_mut();
    zs.avail_in = input.len() as u32;
    let mut scratch = [0; PROBE_STEP];
    let mut marks = [0; PROBE_COUNT];
    for mark in &mut marks {
        zs.next_out = scratch.as_mut_ptr();
        zs.avail_out = PROBE_STEP as u32;
        let ok = inflate(&mut zs, 0) == Z_OK && zs.avail_out == 0;
        let pos = if ok { inflateMark(&mut zs) } else { -1 };
        if pos < 0 {
            inflateEnd(&mut zs);
            return None;
        }
        *mark = pos as u16;
    }
    inflateEnd(&mut zs);
    Some(marks)
}

type Recipe = [u8; 3];

/// How much may still be unwrapped. Unwrapped parts stay in memory until the
/// archive is complete, and every level can expand a thousand times. So the
/// limits follow the size of the input, whatever is inside it.
pub(crate) struct Allowance<'a> {
    // Bytes left for one input file, on all levels together.
    file: usize,
    // As many again for streams that KRAM reads but cannot recreate. They
    // only take time. How soon it gives up can differ from run to run, but
    // even all streams of a real file together stay below this.
    vain: usize,
    // Bytes left for all files. Below zero as soon as one part did not fit.
    archive: &'a AtomicI64,
}

impl<'a> Allowance<'a> {
    // Real files stay below 30 times their size.
    pub(crate) const GROWTH: usize = 64;

    /// Every file may use 64 MiB, like a single container. A file that unpacks
    /// to more than a block stays as it is, so nothing needs more than that
    /// and some room for the packed containers inside, which count as well.
    pub(crate) fn most(file_size: usize) -> usize {
        (MAX_PLAIN + Self::GROWTH * file_size).min(MAX_BLOCK as usize + 2 * MAX_PLAIN)
    }

    pub(crate) fn new(file_size: usize, archive: &'a AtomicI64) -> Self {
        Self {
            file: Self::most(file_size),
            vain: Self::most(file_size),
            archive,
        }
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.file == 0 || self.vain == 0 || self.archive.load(Ordering::Relaxed) < 0
    }

    // The first part that does not fit ends the unwrapping. What follows it
    // stays packed.
    pub(crate) fn take(&mut self, bytes: usize) -> bool {
        let fits = bytes <= self.file
            && self.archive.fetch_sub(bytes as i64, Ordering::Relaxed) >= bytes as i64;
        self.file = if fits { self.file - bytes } else { 0 };
        fits
    }

    pub(crate) fn unwrap(&mut self, input: &[u8]) -> Option<(Vec<u8>, Recipe)> {
        if self.is_spent() {
            return None;
        }
        self.settle(try_stream(input, MAX_PLAIN))
    }

    fn settle(&mut self, trial: Trial) -> Option<(Vec<u8>, Recipe)> {
        match trial {
            Trial::Accepted(plain, recipe) if !self.is_spent() => return Some((plain, recipe)),
            Trial::Declined(bytes) => self.vain = self.vain.saturating_sub(bytes),
            _ => (),
        }
        None
    }
}

// Reads a Deflate stream bit by bit, lowest bit first.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    // At least 57 bits. Zeros follow the end of the stream.
    #[inline(always)]
    fn peek(&self) -> u64 {
        let rest = self.data.get(self.pos / 8..).unwrap_or_default();
        let word = rest.first_chunk().copied().unwrap_or_else(|| {
            let mut tail = [0; 8];
            tail[..rest.len()].copy_from_slice(rest);
            tail
        });
        u64::from_le_bytes(word) >> (self.pos % 8)
    }

    #[inline(always)]
    fn take(&mut self, count: u16) -> u16 {
        let value = self.peek() as u16 & ((1 << count) - 1);
        self.pos += usize::from(count);
        value
    }

    // Huffman codes alone start with their highest bit.
    #[inline(always)]
    fn code(&mut self, lookup: impl Fn(u16) -> Option<(u16, u32)>) -> Option<u16> {
        let (symbol, count) = lookup((self.peek() as u16).reverse_bits())?;
        self.pos += count as usize;
        Some(symbol)
    }
}

// The literals and matches of a stream's first block, in the form zlib keeps
// them until it writes a block: two bytes of distance, zero for a literal,
// then the literal or the match length less three.
struct FirstBlock {
    symbols: Vec<u8>,
    last: bool,
}

impl FirstBlock {
    // None means that there is nothing to compare. Stored blocks have no
    // symbols, and damage is left for inflate to report.
    #[inline(never)]
    fn read(input: &[u8]) -> Option<Self> {
        const ORDER: [u8; 19] = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        let mut bits = Bits {
            data: input,
            pos: 0,
        };
        let last = bits.take(1) == 1;
        let mut small = KramHuffDecSmall::EMPTY;
        let mut lengths = [0; 320];
        let (mut literals, mut total) = (288, 320);
        match bits.take(2) {
            1 => {
                lengths[..144].fill(8);
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                lengths[280..288].fill(8);
                lengths[288..].fill(5);
            }
            2 => {
                literals = usize::from(257 + bits.take(5));
                total = literals + usize::from(1 + bits.take(5));
                let mut codes = [0; 19];
                let count = usize::from(4 + bits.take(4));
                for &i in &ORDER[..count] {
                    codes[usize::from(i)] = bits.take(3) as u8;
                }
                if !small.build(&codes, 7) {
                    return None;
                }
                let mut at = 0;
                while at < total {
                    let (length, run) = match bits.code(|p| small.lookup(p))? {
                        16 => (lengths[at.checked_sub(1)?], 3 + bits.take(2)),
                        17 => (0, 3 + bits.take(3)),
                        18 => (0, 11 + bits.take(7)),
                        length => (length as u8, 1),
                    };
                    let end = at + usize::from(run);
                    lengths[..total].get_mut(at..end)?.fill(length);
                    at = end;
                }
            }
            _ => return None,
        }
        let mut large = core::mem::MaybeUninit::uninit();
        if !KramHuffDec::build_uninit(&mut large, &lengths[..literals], 15)
            || !small.build(&lengths[literals..total], 15)
        {
            return None;
        }
        let large = unsafe { large.assume_init_ref() };
        // No recipe puts more than 32,767 symbols in a block. One more is
        // enough to rule out all of them.
        let mut symbols = Vec::with_capacity(3 * input.len().min(16384));
        while symbols.len() <= 3 * 32767 {
            let length = match bits.code(|p| large.lookup(p))? {
                literal @ 0..256 => {
                    symbols.extend_from_slice(&[0, 0, literal as u8]);
                    continue;
                }
                256 => break,
                code @ 257..265 => code - 257,
                code @ 265..285 => {
                    let extra = (code - 261) / 4;
                    ((4 + (code - 257) % 4) << extra) + bits.take(extra)
                }
                285 => 255,
                _ => return None,
            };
            let distance = match bits.code(|p| small.lookup(p))? {
                code @ 0..4 => 1 + code,
                code @ 4..30 => {
                    let extra = code / 2 - 1;
                    1 + ((2 + code % 2) << extra) + bits.take(extra)
                }
                _ => return None,
            };
            let [low, high] = distance.to_le_bytes();
            symbols.extend_from_slice(&[low, high, length as u8]);
        }
        (bits.pos <= 8 * input.len()).then_some(Self { symbols, last })
    }

    // zlib ends a block when its symbol store is full, never earlier. Only
    // the last block can be shorter.
    fn fits(&self, recipe: &DeflateRecipe) -> bool {
        let (count, room) = (self.symbols.len() / 3, (64 << recipe.mem_level) - 1);
        recipe.level != 0 && (count == room || self.last && count < room)
    }
}

// What zlib has chosen so far for the block it is working on. Only the
// bundled zlib shows this. Without it, the written bytes alone decide.
unsafe fn pending_symbols(zs: &mut z_stream_s) -> &[u8] {
    #[cfg(windows)]
    {
        let mut symbols = ptr::null();
        let len = kram_deflate_symbols(zs, &mut symbols) as usize;
        core::slice::from_raw_parts(symbols, len)
    }
    #[cfg(not(windows))]
    {
        let _ = zs;
        &[]
    }
}

// Most files use the default settings throughout. After a stream that did,
// try them on the next one before reading its symbols, which would add about
// a tenth to the whole check. This only changes how soon a mismatch shows.
static LAST_WAS_DEFAULT: AtomicBool = AtomicBool::new(false);

// Finds the first recipe that turns the plain data back into the input. zlib
// writes nothing until a block is full, which can take megabytes. Comparing
// its choices with the original stops a wrong recipe at the first difference.
struct Search<'a> {
    input: &'a [u8],
    needs_retry: bool,
    // Whether zlib shows its choices, and the ones to compare them with.
    watch: bool,
    block: Option<FirstBlock>,
    marks: Option<[u16; PROBE_COUNT]>,
    // The recipe being tried, and how far it got.
    next: usize,
    fed: usize,
    seen: usize,
    matched: usize,
    zs: z_stream_s,
    mem_level: i32,
}

impl Drop for Search<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

impl<'a> Search<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            needs_retry: false,
            watch: cfg!(windows),
            block: None,
            marks: None,
            next: 0,
            fed: 0,
            seen: 0,
            matched: 0,
            zs: unsafe { core::mem::zeroed() },
            mem_level: 0,
        }
    }

    fn read_block(&mut self) {
        if self.watch && self.block.is_none() {
            self.block = FirstBlock::read(self.input);
        }
    }

    // Creating a compressor costs more than most failed trials, so keep it
    // for the next recipe. An older system zlib cannot do that safely.
    unsafe fn open(&mut self, recipe: &DeflateRecipe) -> bool {
        self.zs.avail_in = 0;
        (self.seen, self.matched) = (0, 0);
        if self.watch && self.mem_level == recipe.mem_level {
            return deflateReset(&mut self.zs) == Z_OK
                && deflateParams(&mut self.zs, recipe.level, recipe.strategy) == Z_OK;
        }
        self.close();
        let ok = recipe.open(&mut self.zs);
        if ok {
            self.mem_level = recipe.mem_level;
        }
        ok
    }

    fn close(&mut self) {
        if self.mem_level != 0 {
            unsafe { deflateEnd(&mut self.zs) };
            self.mem_level = 0;
        }
    }

    // Rule out a recipe without a trial. Never accept one here.
    fn possible(&self, recipe: &DeflateRecipe, plain: &[u8]) -> bool {
        if let Some(block) = &self.block {
            return block.fits(recipe);
        }
        let Some(expected) = self.marks else {
            return true;
        };
        if recipe.level == 0 {
            return false;
        }
        // A Huffman-only trial cannot encode a length-distance match.
        if recipe.strategy == 2 && expected.iter().any(|&p| p != 0) {
            return false;
        }
        let mut bytes = KramBuf::EMPTY;
        unsafe {
            let ok = !recipe.encode(plain.as_ptr().cast_mut(), PROBE_BYTES, &mut bytes, None)
                || match_positions(bytes.bytes()).is_none_or(|trial| trial == expected);
            buf_free(&mut bytes);
            ok
        }
    }

    // Go on with the current recipe, or a later one, over the plain data
    // known so far. False means that no recipe is left.
    unsafe fn advance(&mut self, plain: &[u8], last: bool) -> bool {
        if !last && !self.watch {
            self.marks = match_positions(self.input);
        }
        while let Some(recipe) = RECIPES.get(self.next) {
            if self.agrees(recipe, plain, last) {
                return true;
            }
            self.read_block();
            self.next += 1;
            self.fed = 0;
        }
        false
    }

    unsafe fn agrees(&mut self, recipe: &DeflateRecipe, plain: &[u8], last: bool) -> bool {
        if self.fed == 0 && !self.possible(recipe, plain) {
            return false;
        }
        if recipe.level == 0 {
            let (data, len) = (plain.as_ptr().cast_mut(), plain.len());
            return self.input[0] & 6 == 0
                && (!last || recipe.encode(data, len, ptr::null_mut(), Some(self.input)));
        }
        // Restoring gives zlib everything at once. In parts, a system zlib such
        // as zlib-ng can write other bytes, so wait until all of it is known.
        if !last && !self.watch {
            return true;
        }
        if self.fed == 0 && !self.open(recipe) {
            return false;
        }
        let mut tmp = core::mem::MaybeUninit::<[u8; 4096]>::uninit();
        loop {
            let compare = self.matched == 0 && self.block.is_some();
            // Restoring feeds everything at once. Smaller steps lead zlib to
            // the same choices as long as they end on whole KiB, because it
            // then moves its 64 KiB window at the same places.
            if self.zs.avail_in == 0 && self.fed < plain.len() {
                let step = if compare {
                    self.fed.clamp(1024, 16384)
                } else {
                    1 << 30
                };
                let n = step.min(plain.len() - self.fed);
                self.zs.next_in = plain.as_ptr().add(self.fed).cast_mut();
                self.zs.avail_in = n as u32;
                self.fed += n;
            }
            let end = self.fed == plain.len();
            // Look at the last choices before zlib builds the last block.
            let finish = end && last && !(compare && self.zs.avail_in != 0);
            self.zs.next_out = tmp.as_mut_ptr().cast();
            self.zs.avail_out = 4096;
            let status = deflate(&mut self.zs, if finish { Z_FINISH } else { 0 });
            if status != Z_OK && status != Z_STREAM_END {
                return false;
            }
            let n = 4096 - self.zs.avail_out as usize;
            let written = core::slice::from_raw_parts(tmp.as_ptr().cast::<u8>(), n);
            if !self.input[self.matched..].starts_with(written) {
                return false;
            }
            self.matched += n;
            if status == Z_STREAM_END {
                return self.matched == self.input.len();
            }
            if let (0, Some(block)) = (self.matched, &self.block) {
                let symbols = pending_symbols(&mut self.zs);
                if block.symbols.get(self.seen..symbols.len()) != Some(&symbols[self.seen..]) {
                    return false;
                }
                self.seen = symbols.len();
            }
            if end && !last && self.zs.avail_in == 0 && self.zs.avail_out != 0 {
                return true;
            }
        }
    }
}

enum Trial {
    Accepted(Vec<u8>, Recipe),
    // How many bytes were unpacked in vain.
    Declined(usize),
    Retry,
}

fn try_stream(input: &[u8], limit: usize) -> Trial {
    if input.is_empty() {
        return Trial::Declined(0);
    }
    let mut search = Search::new(input);
    if !LAST_WAS_DEFAULT.load(Ordering::Relaxed) {
        search.read_block();
        // Other encoders end their blocks elsewhere. Nothing to inflate then.
        if !RECIPES.iter().any(|recipe| search.possible(recipe, &[])) {
            return Trial::Declined(0);
        }
    }
    let mut raw = KramBuf::EMPTY;
    unsafe {
        let ok = raw_inflate(input, &mut raw, &mut search, limit);
        let plain = raw.take_vec();
        let found = ok && search.advance(&plain, true);
        LAST_WAS_DEFAULT.store(found && search.next == 0, Ordering::Relaxed);
        if search.needs_retry {
            Trial::Retry
        } else if found {
            let recipe = RECIPES[search.next];
            let settings = (recipe.mem_level << 4 | recipe.strategy) as u8;
            Trial::Accepted(plain, [1, recipe.level as u8, settings])
        } else {
            Trial::Declined(plain.len())
        }
    }
}

pub(crate) fn recreate_stream(plain: &[u8], recipe: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let &[1, level, params] = recipe else {
        return None;
    };
    let config = DeflateRecipe::new(level.into(), (params >> 4).into(), (params & 15).into());
    let mut packed = KramBuf::from_vec(core::mem::take(out));
    unsafe {
        let ok = config.encode(plain.as_ptr().cast_mut(), plain.len(), &mut packed, None);
        *out = packed.take_vec();
        ok.then_some(())
    }
}

fn word(src: &[u8]) -> usize {
    u16::from_le_bytes([src[0], src[1]]) as usize
}

fn dword(src: &[u8]) -> usize {
    u32::from_le_bytes([src[0], src[1], src[2], src[3]]) as usize
}

struct ZipEntry<'a> {
    start: usize,
    end: usize,
    name: &'a [u8],
    index: usize,
    size_hint: usize,
}

fn zip_entries(data: &[u8]) -> Option<Vec<ZipEntry<'_>>> {
    if data.len() < 30 || !data.starts_with(b"PK\x03\x04") {
        return None;
    }
    let end = (data.len().saturating_sub(65557)..=data.len() - 22)
        .rev()
        .find(|&i| {
            data[i..].starts_with(b"PK\x05\x06") && i + 22 + word(&data[i + 20..]) == data.len()
        })?;
    let count = word(&data[end + 10..]);
    let size = dword(&data[end + 12..]);
    let offset = dword(&data[end + 16..]);
    let mut directory = data[..end].get(offset..offset + size)?;
    let mut spans = Vec::new();
    for index in 0..count {
        if directory.len() < 46 {
            break;
        }
        if !directory.starts_with(b"PK\x01\x02") {
            return None;
        }
        let method = word(&directory[10..]);
        let compressed = dword(&directory[20..]);
        let size_hint = dword(&directory[24..]);
        let name_len = word(&directory[28..]);
        let extra_len = word(&directory[30..]) + word(&directory[32..]);
        let local = dword(&directory[42..]);
        let name = directory.get(46..46 + name_len)?;
        directory = directory.get(46 + name_len + extra_len..)?;
        if method != 8
            || compressed == 0
            || compressed == u32::MAX as usize
            || local == u32::MAX as usize
        {
            continue;
        }
        let Some(hdr) = data.get(local..local + 30) else {
            continue;
        };
        if !hdr.starts_with(b"PK\x03\x04") {
            continue;
        }
        let start = local + 30 + word(&hdr[26..]) + word(&hdr[28..]);
        if start + compressed <= offset {
            spans.push(ZipEntry {
                start,
                end: start + compressed,
                name,
                index,
                size_hint,
            });
        }
    }
    // A central directory can list files in any order. Preserve directory
    // order at equal positions without a second array or insertion sort.
    if !spans.is_sorted_by_key(|s| s.start) {
        spans.sort_unstable_by_key(|s| (s.start, s.index));
    }
    (!spans.is_empty()).then_some(spans)
}

// Keep only the accepted spans. A ZIP child consumes the inflated buffer
// immediately. A PDF appends it to its text stream instead.
#[derive(Default)]
struct Parts {
    count: usize,
    cursor: usize,
    layout: Vec<u8>,
    skeleton: Vec<u8>,
    recipes: Vec<u8>,
    total: usize,
}

impl Parts {
    fn push(
        &mut self,
        data: &[u8],
        span: core::ops::Range<usize>,
        recipe: Recipe,
        plain_len: usize,
        pdf: bool,
        room: &mut Allowance,
    ) -> bool {
        if !room.take(plain_len) || plain_len > MAX_PLAIN - self.total {
            return false;
        }
        self.total += plain_len;
        self.layout.put_size(span.start - self.cursor);
        if pdf {
            self.layout.put_size(plain_len);
        }
        self.layout.put_size(recipe.len());
        self.skeleton
            .extend_from_slice(&data[self.cursor..span.start]);
        self.recipes.extend_from_slice(&recipe);
        self.cursor = span.end;
        self.count += 1;
        true
    }

    unsafe fn finish(mut self, data: &[u8], text: Option<Vec<u8>>, out: *mut KramTxOut) {
        (*out).meta.put_size(self.count);
        (*out).meta.extend_from_slice(&self.layout);
        (*out).meta.put_size(data.len() - self.cursor);
        self.skeleton.extend_from_slice(&data[self.cursor..]);
        (*out).push(SCLASS_SKELETON, self.skeleton);
        if let Some(text) = text {
            (*out).push(SCLASS_TEXT_PROSE, text);
        }
        (*out).push(SCLASS_PREFLATE_CORR, self.recipes);
    }
}

unsafe fn add_child(
    out: *mut KramTxOut,
    name: &mut Vec<u8>,
    mut plain: Vec<u8>,
    depth: i32,
    room: &mut Allowance,
) {
    name.push(0);
    // An untouched entry may keep its input until the parent is ingested.
    // Avoid retaining a 4 KiB inflate buffer for every tiny ZIP member.
    if plain.capacity() > plain.len() + 1024 {
        plain.shrink_to_fit();
    }
    let mut child = KramTxOut::default();
    tx_forward(
        name.as_mut_ptr().cast(),
        &mut KramBuf::from_vec(plain),
        depth + 1,
        false,
        room,
        &mut child,
    );
    (*out).children.push(child);
}

// A single top-level document can make use of spare cores. Never wait
// for the slot, since the caller may itself be an archive worker.
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};
static ZIP_BUSY: AtomicBool = AtomicBool::new(false);
const ZIP_WINDOW: usize = 8 << 20;

struct ZipWorkers(i32);

impl ZipWorkers {
    fn acquire(bytes: usize) -> Option<Self> {
        if !(1 << 20..=MAX_PLAIN).contains(&bytes) {
            return None;
        }
        let workers = unsafe { kram_cpu_count() }.min(8);
        if workers < 2 || unsafe { kram_work_mib(128) } < 128 {
            return None;
        }
        ZIP_BUSY
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Self(workers))
    }
}

impl Drop for ZipWorkers {
    fn drop(&mut self) {
        ZIP_BUSY.store(false, Ordering::Release);
    }
}

// Small members are charged at least one inflate page. For a member
// larger than the whole window we always use the original sequential path.
fn window_len<T>(items: &[T], size: impl Fn(&T) -> usize) -> usize {
    let mut left = ZIP_WINDOW;
    for (i, item) in items.iter().enumerate() {
        let bytes = size(item).max(4096);
        if bytes > left {
            return i.max(1);
        }
        left -= bytes;
    }
    items.len()
}

pub(crate) unsafe fn tx_zip_forward(
    data: *const u8,
    len: usize,
    depth: i32,
    room: &mut Allowance,
    out: *mut KramTxOut,
) -> bool {
    if len < 30 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let Some(entries) = zip_entries(data) else {
        return false;
    };
    let team =
        if depth == 0 && entries.len() >= 4 && entries.windows(2).all(|p| p[0].end <= p[1].start) {
            ZipWorkers::acquire(entries.iter().map(|e| e.size_hint).sum())
        } else {
            None
        };
    let mut parts = Parts::default();
    let mut name = Vec::new();
    let mut declined = None;
    let mut next = entries.as_slice();
    let mut prepared = Vec::new();
    'batches: while !next.is_empty() && !room.is_spent() {
        let width = if team.is_some() {
            window_len(next, |e| e.size_hint)
        } else {
            1
        };
        let (batch, rest) = next.split_at(width);
        next = rest;
        if let Some(workers) = &team {
            if width > 1 {
                prepared.resize_with(width, || Trial::Retry);
                parallel_items(&mut prepared, workers.0, |i, result| {
                    let entry = &batch[i];
                    *result = try_stream(&data[entry.start..entry.end], entry.size_hint);
                });
            }
        }
        // Commit in offset order, retaining the sequential expansion cap.
        // The declared size only bounds a trial. If it was too small, free
        // the later results and use the normal full check from here.
        for (i, item) in batch.iter().enumerate() {
            let span = item.start..item.end;
            if item.start < parts.cursor || declined.as_ref() == Some(&span) {
                continue;
            }
            let trial = prepared
                .get_mut(i)
                .map(|p| core::mem::replace(p, Trial::Retry))
                .unwrap_or(Trial::Retry);
            let found = if let Trial::Retry = trial {
                prepared.clear();
                room.unwrap(&data[span.clone()])
            } else {
                room.settle(trial)
            };
            let Some((plain, recipe)) = found else {
                declined = Some(span);
                continue;
            };
            if !parts.push(data, span, recipe, plain.len(), false, room) {
                break 'batches;
            }
            if parts.count == 1 {
                *out = KramTxOut::new(TX_ZIP_DEFLATE);
            }
            name.clear();
            name.extend_from_slice(item.name);
            add_child(out, &mut name, plain, depth, room);
        }
        prepared.clear();
    }
    if parts.count == 0 {
        return false;
    }
    parts.finish(data, None, out);
    true
}

fn gzip_header<'a>(data: &'a [u8], fallback: &'a [u8]) -> Option<(usize, &'a [u8])> {
    if data.len() < 18 || !data.starts_with(b"\x1f\x8b\x08") {
        return None;
    }
    let flags = data[3];
    let mut pos = 10;
    if flags & 4 != 0 {
        pos += 2 + word(&data[pos..]);
    }
    let mut name = None;
    if flags & 8 != 0 {
        let size = data.get(pos..)?.iter().position(|&v| v == 0)?;
        if (1..256).contains(&size) {
            name = Some(&data[pos..pos + size]);
        }
        pos += size + 1;
    }
    if flags & 16 != 0 {
        pos += data.get(pos..)?.iter().position(|&v| v == 0)? + 1;
    }
    if flags & 2 != 0 {
        pos += 2;
    }
    if pos + 8 >= data.len() {
        return None;
    }
    let name = name.unwrap_or_else(|| {
        let mut s = &fallback[..fallback.len().min(511)];
        if s.len() > 3 && s[s.len() - 3..].eq_ignore_ascii_case(b".gz") {
            s = &s[..s.len() - 3];
        }
        s
    });
    Some((pos, name))
}

pub(crate) unsafe fn tx_gzip_forward(
    path: *mut i8,
    data: *const u8,
    len: usize,
    depth: i32,
    room: &mut Allowance,
    out: *mut KramTxOut,
) -> bool {
    if len < 18 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let fallback = if path.is_null() {
        &b"inner"[..]
    } else {
        CStr::from_ptr(path).to_bytes()
    };
    let Some((pos, name)) = gzip_header(data, fallback) else {
        return false;
    };
    let Some((plain, recipe)) = room.unwrap(&data[pos..len - 8]) else {
        return false;
    };
    if !room.take(plain.len()) {
        return false;
    }
    *out = KramTxOut::new(TX_GZIP_DEFLATE);
    (*out).meta.put_size(pos);
    let mut skeleton = Vec::with_capacity(pos + 8);
    skeleton.extend_from_slice(&data[..pos]);
    skeleton.extend_from_slice(&data[len - 8..]);
    (*out).push(SCLASS_SKELETON, skeleton);
    (*out).push(SCLASS_PREFLATE_CORR, recipe.to_vec());
    add_child(out, &mut name.to_vec(), plain, depth, room);
    true
}

fn find_byte(bytes: &[u8], target: u8) -> Option<usize> {
    let ptr = unsafe { memchr(bytes.as_ptr().cast_mut().cast(), target.into(), bytes.len()) };
    (!ptr.is_null()).then(|| ptr as usize - bytes.as_ptr() as usize)
}

fn pdf_parts(data: &[u8], room: &mut Allowance) -> Option<(Parts, Vec<u8>)> {
    if data.len() < 32 || !data.starts_with(b"%PDF-") {
        return None;
    }
    let mut spans = Vec::new();
    let mut pos = 0;
    while pos + 16 < data.len() {
        let Some(jump) = find_byte(&data[pos..data.len() - 15], b's') else {
            break;
        };
        let p = pos + jump;
        pos = p + 1;
        if !data[p..].starts_with(b"stream") {
            continue;
        }
        pos = p + 6;
        if data[..p].ends_with(b"end") {
            continue;
        }
        let start = if data[pos..].starts_with(b"\r\n") {
            pos + 2
        } else if data[pos] == b'\n' {
            pos + 1
        } else {
            continue;
        };
        let mut end = start;
        while end + 9 <= data.len() {
            let Some(jump) = find_byte(&data[end..data.len() - 8], b'e') else {
                end = data.len();
                break;
            };
            end += jump;
            if data[end..].starts_with(b"endstream") {
                break;
            }
            end += 1;
        }
        if end + 9 > data.len() {
            break;
        }
        pos = end + 9;
        if end > start && data[end - 1] == b'\n' {
            end -= 1;
            if end > start && data[end - 1] == b'\r' {
                end -= 1;
            }
        }
        if end < start + 8 {
            continue;
        }
        let cmf = data[start];
        let flags = data[start + 1];
        if cmf & 15 != 8
            || cmf > 127
            || flags & 32 != 0
            || !u16::from_be_bytes([cmf, flags]).is_multiple_of(31)
        {
            continue;
        }
        spans.push(start + 2..end - 4);
    }
    // A PDF does not say how much a stream expands. The team stops at eight
    // times its size. The few that need more are read again one by one.
    let guess = |span: &core::ops::Range<usize>| 8 * span.len() + 4096;
    let team = if spans.len() >= 4 {
        ZipWorkers::acquire(data.len())
    } else {
        None
    };
    let mut parts = Parts::default();
    let mut text = Vec::new();
    let mut next = spans.as_slice();
    let mut prepared = Vec::new();
    'batches: while !next.is_empty() && !room.is_spent() {
        let width = if team.is_some() {
            window_len(next, guess)
        } else {
            1
        };
        let (batch, rest) = next.split_at(width);
        next = rest;
        if let (Some(workers), 2..) = (&team, width) {
            prepared.resize_with(width, || Trial::Retry);
            parallel_items(&mut prepared, workers.0, |i, result| {
                *result = try_stream(&data[batch[i].clone()], guess(&batch[i]));
            });
        }
        let mut trials = prepared.drain(..);
        for span in batch {
            let found = match trials.next() {
                None | Some(Trial::Retry) => room.unwrap(&data[span.clone()]),
                Some(trial) => room.settle(trial),
            };
            let Some((plain, recipe)) = found else {
                continue;
            };
            if !parts.push(data, span.clone(), recipe, plain.len(), true, room) {
                break 'batches;
            }
            if text.is_empty() {
                text = plain;
            } else {
                text.extend_from_slice(&plain);
            }
        }
    }
    (parts.count != 0).then_some((parts, text))
}

pub(crate) unsafe fn tx_pdf_forward(
    data: *const u8,
    len: usize,
    room: &mut Allowance,
    out: *mut KramTxOut,
) -> bool {
    if len < 32 {
        return false;
    }
    let data = core::slice::from_raw_parts(data, len);
    let Some((parts, text)) = pdf_parts(data, room) else {
        return false;
    };
    *out = KramTxOut::new(TX_PDF_FLATE);
    parts.finish(data, Some(text), out);
    true
}

struct Member<'a> {
    data: &'a [u8],
    gap: &'a [u8],
    recipe: &'a [u8],
}

// Rebuild the streams of a ZIP or PDF file in their order. With a team, the
// workers share out one window at a time.
fn restore<'a>(
    mut header: Decoder<'_>,
    count: u64,
    skeleton: &[u8],
    recipes: &[u8],
    bytes: usize,
    mut part: impl FnMut(&mut Decoder<'_>) -> Option<&'a [u8]>,
    out: &mut Vec<u8>,
) -> Option<()> {
    let mut literals = Decoder::new(skeleton);
    let mut codes = Decoder::new(recipes);
    let team = if count >= 4 {
        ZipWorkers::acquire(bytes)
    } else {
        None
    };
    let (mut batch, mut left) = (Vec::new(), 0);
    for _ in 0..count {
        let gap = literals.read(usize::try_from(header.varint()?).ok()?)?;
        let data = part(&mut header)?;
        let recipe = codes.read(usize::try_from(header.varint()?).ok()?)?;
        let size = data.len().max(4096);
        if team.is_none() || size > left {
            restore_batch(&mut batch, &team, out)?;
            left = ZIP_WINDOW;
        }
        left = left.saturating_sub(size);
        batch.push(Member { data, gap, recipe });
    }
    restore_batch(&mut batch, &team, out)?;
    out.extend_from_slice(literals.read(usize::try_from(header.varint()?).ok()?)?);
    (literals.remaining() == 0 && codes.remaining() == 0).then_some(())
}

fn restore_batch(
    batch: &mut Vec<Member<'_>>,
    team: &Option<ZipWorkers>,
    out: &mut Vec<u8>,
) -> Option<()> {
    let mut rebuilt = Vec::new();
    if let (Some(workers), 2..) = (team, batch.len()) {
        rebuilt.resize_with(batch.len(), || (Vec::new(), false));
        parallel_items(&mut rebuilt, workers.0, |i, (buf, ok)| {
            *ok = recreate_stream(batch[i].data, batch[i].recipe, buf).is_some();
        });
    }
    let mut rebuilt = rebuilt.into_iter();
    for item in batch.drain(..) {
        out.extend_from_slice(item.gap);
        match rebuilt.next() {
            Some((buf, true)) => out.extend_from_slice(&buf),
            _ => recreate_stream(item.data, item.recipe, out)?,
        }
    }
    Some(())
}

pub(crate) unsafe fn tx_zip_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    children: *const KramBuf,
    nc: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 2 || len == 0 {
        return false;
    }
    let mut header = Decoder::new(core::slice::from_raw_parts(meta, len));
    if header.varint() != Some(nc as u64) {
        return false;
    }
    let mut result = (*out).take_vec();
    let skeleton = (*streams).bytes();
    let recipes = (*streams.add(1)).bytes();
    let mut files = core::slice::from_raw_parts(children, nc).iter();
    let ok = restore(
        header,
        nc as u64,
        skeleton,
        recipes,
        files.clone().map(|file| file.len).sum(),
        |_| files.next().map(|file| file.bytes()),
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some()
}

pub(crate) unsafe fn tx_gzip_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    children: *const KramBuf,
    nc: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 2 || nc != 1 || len == 0 {
        return false;
    }
    let skeleton = (*streams).bytes();
    if skeleton.len() < 8 {
        return false;
    }
    let (header, tail) = skeleton.split_at(skeleton.len() - 8);
    let mut fields = Decoder::new(core::slice::from_raw_parts(meta, len));
    if fields.varint() != Some(header.len() as u64) {
        return false;
    }
    let mut result = (*out).take_vec();
    result.extend_from_slice(header);
    let ok = recreate_stream((*children).bytes(), (*streams.add(1)).bytes(), &mut result).is_some();
    if ok {
        result.extend_from_slice(tail);
    }
    *out = KramBuf::from_vec(result);
    ok
}

pub(crate) unsafe fn tx_pdf_inverse(
    meta: *const u8,
    len: usize,
    streams: *const KramBuf,
    ns: usize,
    out: *mut KramBuf,
) -> bool {
    if ns != 3 || len == 0 {
        return false;
    }
    let mut header = Decoder::new(core::slice::from_raw_parts(meta, len));
    let Some(count) = header.varint() else {
        return false;
    };
    let mut result = (*out).take_vec();
    let mut text = Decoder::new((*streams.add(1)).bytes());
    let ok = restore(
        header,
        count,
        (*streams).bytes(),
        (*streams.add(2)).bytes(),
        text.remaining(),
        |fields| text.read(usize::try_from(fields.varint()?).ok()?),
        &mut result,
    );
    *out = KramBuf::from_vec(result);
    ok.is_some() && text.remaining() == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_recipes_reproduce_the_original_bytes() {
        let mut seed = 77u32;
        let data: Vec<u8> = (0..65537)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if i % 9 < 3 {
                    seed as u8
                } else {
                    (i % 43) as u8
                }
            })
            .collect();
        for config in RECIPES {
            let settings = [
                1,
                config.level as u8,
                (config.mem_level * 16 + config.strategy) as u8,
            ];
            let mut bytes = Vec::new();
            recreate_stream(&data, &settings, &mut bytes).unwrap();
            let (plain, recipe) = unwrap_stream(&bytes).unwrap();
            assert_eq!(plain, data);
            // Multiple recipes can produce the same bytes. Recreate with
            // the one chosen by the reader, which prefers the first match.
            let mut rebuilt = Vec::new();
            recreate_stream(&plain, &recipe, &mut rebuilt).unwrap();
            assert_eq!(rebuilt, bytes);
            bytes.push(0);
            assert!(unwrap_stream(&bytes).is_none());
        }
    }

    fn settings(recipe: &DeflateRecipe) -> Recipe {
        let params = (recipe.mem_level * 16 + recipe.strategy) as u8;
        [1, recipe.level as u8, params]
    }

    fn packed(plain: &[u8], recipe: &DeflateRecipe) -> Vec<u8> {
        let mut bytes = Vec::new();
        recreate_stream(plain, &settings(recipe), &mut bytes).unwrap();
        bytes
    }

    fn unwrap_stream(input: &[u8]) -> Option<(Vec<u8>, Recipe)> {
        Allowance::new(0, &AtomicI64::new(0)).unwrap(input)
    }

    // The slow way: inflate everything, then finish one recipe after another.
    fn full_search(input: &[u8]) -> Option<(Vec<u8>, Recipe)> {
        let mut plain = alloc::vec![0; 1 << 20];
        unsafe {
            let mut zs: z_stream_s = core::mem::zeroed();
            assert!(inflateInit2_(&mut zs, RAW_WINDOW, cstr!("1.4"), STREAM_SIZE) == Z_OK);
            zs.next_in = input.as_ptr().cast_mut();
            zs.avail_in = input.len() as u32;
            zs.next_out = plain.as_mut_ptr();
            zs.avail_out = plain.len() as u32;
            let ok = inflate(&mut zs, Z_FINISH) == Z_STREAM_END && zs.avail_in == 0;
            plain.truncate(zs.total_out as usize);
            inflateEnd(&mut zs);
            let data = plain.as_ptr().cast_mut();
            let recipe = RECIPES.iter().find(|recipe| {
                ok && recipe.encode(data, plain.len(), ptr::null_mut(), Some(input))
            })?;
            Some((plain, settings(recipe)))
        }
    }

    // What a zlib that hides its choices gives, as on Linux.
    fn search_without_symbols(input: &[u8]) -> Option<(Vec<u8>, Recipe)> {
        if input.is_empty() {
            return None;
        }
        let mut raw = KramBuf::EMPTY;
        let mut search = Search::new(input);
        search.watch = false;
        unsafe {
            let ok = raw_inflate(input, &mut raw, &mut search, MAX_PLAIN);
            let plain = raw.take_vec();
            (ok && search.advance(&plain, true)).then(|| (plain, settings(&RECIPES[search.next])))
        }
    }

    fn assert_same_search(input: &[u8]) {
        let expected = full_search(input);
        for hint in [false, true] {
            LAST_WAS_DEFAULT.store(hint, Ordering::Relaxed);
            assert!(unwrap_stream(input) == expected);
        }
        assert!(search_without_symbols(input) == expected);
    }

    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as usize
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next() as u8).collect()
        }

        fn words(&mut self, len: usize) -> Vec<u8> {
            let list: Vec<_> = (0..300)
                .map(|_| {
                    let len = 2 + self.next() % 9;
                    self.bytes(len)
                })
                .collect();
            let mut text = Vec::new();
            while text.len() < len {
                text.extend_from_slice(&list[self.next() % (1 + self.next() % 300)]);
            }
            text.truncate(len);
            text
        }

        // Few symbols over a long distance, like the rows of a screenshot.
        fn rows(&mut self, len: usize) -> Vec<u8> {
            let mut data = Vec::new();
            while data.len() < len {
                for _ in 0..=self.next() % 12 {
                    data.push(self.next() as u8 & 15);
                }
                data.resize(data.len() + self.next() % 900, 0);
            }
            data.truncate(len);
            data
        }
    }

    #[test]
    fn search_picks_what_complete_trials_pick() {
        let mut noise = Noise(1234567);
        let mut inputs = alloc::vec![Vec::new()];
        // Stored first blocks have no symbols, whatever their length.
        for len in [1, 2, 3, 90, 257, 258, 259, 400, 1025, 16383, 16400, 33000] {
            inputs.push(noise.bytes(len));
        }
        for len in [5, 262, 1023, 1024, 1025, 9000, 65535, 65536, 65537, 140000] {
            inputs.push(noise.words(len));
        }
        inputs.push(noise.rows(70000));
        inputs.push([noise.bytes(20000), noise.words(60000)].concat());
        inputs.push([noise.words(50000), noise.bytes(40000)].concat());
        // Other settings that zlib users pick, none of which KRAM can store.
        let others = [(6, 1, 0), (9, 7, 0), (4, 5, 1), (6, 8, 4), (2, 9, 0)];
        let others = others.map(|(level, mem, strategy)| DeflateRecipe::new(level, mem, strategy));
        for plain in &inputs {
            for recipe in RECIPES.iter().chain(&others) {
                assert_same_search(&packed(plain, recipe));
            }
        }
    }

    #[test]
    fn damaged_streams_are_judged_as_before() {
        let mut noise = Noise(99);
        let plain = [noise.words(70000), noise.rows(30000)].concat();
        for recipe in [&RECIPES[0], &RECIPES[12], &RECIPES[13]] {
            for size in [700, plain.len()] {
                let good = packed(&plain[..size], recipe);
                for at in [0, 1, 2, 9, 40, good.len() / 2, good.len() - 1] {
                    let mut bad = good.clone();
                    bad[at] ^= 1 << (noise.next() % 8);
                    assert_same_search(&bad);
                    assert_same_search(&good[..at]);
                }
                assert_same_search(&[&good[..], b"\n"].concat());
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn wrong_recipes_stop_long_before_the_first_block_ends() {
        let plain = Noise(5).rows(500000);
        let input = packed(&plain, &RECIPES[12]);
        let mut search = Search::new(&input);
        search.read_block();
        // All of this is one block, so the bytes alone show nothing earlier.
        assert!(search.block.as_ref().unwrap().last);
        let mut read = 0;
        for recipe in &RECIPES[..12] {
            search.fed = 0;
            assert!(!unsafe { search.agrees(recipe, &plain, true) });
            read += search.fed;
        }
        assert!(read < plain.len() / 10, "{read}");
        assert!(unwrap_stream(&input) == Some((plain, settings(&RECIPES[12]))));
    }

    #[cfg(windows)]
    #[test]
    fn whole_kib_steps_do_not_change_what_zlib_writes() {
        unsafe fn in_steps(recipe: &DeflateRecipe, plain: &[u8], step: usize) -> Vec<u8> {
            let mut out = alloc::vec![0; plain.len() + 1000];
            let mut zs: z_stream_s = core::mem::zeroed();
            assert!(recipe.open(&mut zs));
            zs.next_out = out.as_mut_ptr();
            zs.avail_out = out.len() as u32;
            for part in plain.chunks(step) {
                zs.next_in = part.as_ptr().cast_mut();
                zs.avail_in = part.len() as u32;
                assert!(deflate(&mut zs, 0) == Z_OK && zs.avail_in == 0);
            }
            assert!(deflate(&mut zs, Z_FINISH) == Z_STREAM_END);
            out.truncate(zs.total_out as usize);
            deflateEnd(&mut zs);
            out
        }
        // zlib looks back 32,506 bytes at most and may move its window from
        // position 65,274 on. Let a match of full length end right there,
        // followed by bytes that were last seen exactly that far back.
        let mut noise = Noise(31);
        let mut plain = noise.rows(200000);
        let (run, mark) = (noise.bytes(258), noise.bytes(40));
        for at in [65274, 65274 + 32768, 65274 + 2 * 32768] {
            plain[at - 32507..][..41].copy_from_slice(&[&[1], &mark[..]].concat());
            plain[at - 601..][..259].copy_from_slice(&[&[2], &run[..]].concat());
            plain[at - 259..][..299].copy_from_slice(&[&[3], &run[..], &mark[..]].concat());
        }
        for recipe in &RECIPES[..15] {
            let expected = packed(&plain, recipe);
            for step in [1024, 3072, 16384, 63 * 1024] {
                assert!(unsafe { in_steps(recipe, &plain, step) } == expected);
            }
        }
        // The rule is needed: one step that ends in between does change it.
        let expected = packed(&plain, &RECIPES[0]);
        assert!(unsafe { in_steps(&RECIPES[0], &plain, 65280) } != expected);
    }

    #[test]
    fn a_team_changes_nothing_about_a_large_pdf() {
        let mut noise = Noise(7);
        let mut pdf = b"%PDF-1.7\n".to_vec();
        for i in 0..48 {
            let plain = match i % 4 {
                0 => noise.words(90000),
                // Expands far more than the team allows for.
                1 => noise.rows(300000),
                2 => noise.bytes(90000),
                _ => noise.words(30),
            };
            let mut stream = packed(&plain, &RECIPES[i % 16]);
            if i % 11 == 10 {
                let middle = stream.len() / 2;
                stream[middle] ^= 16;
            }
            pdf.extend_from_slice(b"1 0 obj\nstream\r\n\x78\x9c");
            pdf.extend_from_slice(&stream);
            pdf.extend_from_slice(b"sum.\nendstream\nendobj\n");
        }
        let restore = |meta: &[u8], streams: &[Vec<u8>]| unsafe {
            let inputs: Vec<_> = streams
                .iter()
                .map(|s| KramBuf::from_vec(s.clone()))
                .collect();
            let mut out = KramBuf::EMPTY;
            let ok = tx_pdf_inverse(
                meta.as_ptr(),
                meta.len(),
                inputs.as_ptr(),
                inputs.len(),
                &mut out,
            );
            inputs
                .into_iter()
                .for_each(|mut input| buf_free(&mut input));
            (ok, out.take_vec())
        };
        let round_trip = || {
            let mut out = KramTxOut::default();
            let archive = AtomicI64::new(1 << 30);
            let mut room = Allowance::new(pdf.len(), &archive);
            assert!(unsafe { tx_pdf_forward(pdf.as_ptr(), pdf.len(), &mut room, &mut out) });
            let mut streams: Vec<_> = out.streams.into_iter().map(|s| s.data).collect();
            assert!(restore(&out.meta, &streams) == (true, pdf.clone()));
            // A recipe that zlib refuses.
            let level = streams[2][31 * 3 + 1];
            streams[2][31 * 3 + 1] = 12;
            assert!(!restore(&out.meta, &streams).0);
            streams[2][31 * 3 + 1] = level;
            (out.meta, streams)
        };
        // There is only one team. While it is taken, one thread does the work.
        let slot = ZipWorkers::acquire(1 << 20);
        let alone = round_trip();
        drop(slot);
        assert!(round_trip() == alone);
    }

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut body, mut directory) = (Vec::new(), Vec::new());
        for (name, plain) in files {
            let data = packed(plain, &RECIPES[0]);
            let mut head = [0; 26];
            head[..5].copy_from_slice(&[20, 0, 0, 0, 8]);
            head[14..18].copy_from_slice(&(data.len() as u32).to_le_bytes());
            head[18..22].copy_from_slice(&(plain.len() as u32).to_le_bytes());
            head[22] = name.len() as u8;
            directory.extend_from_slice(b"PK\x01\x02\x14\0");
            directory.extend_from_slice(&head);
            directory.extend_from_slice(&[0; 10]);
            directory.extend_from_slice(&(body.len() as u32).to_le_bytes());
            directory.extend_from_slice(name.as_bytes());
            body.extend_from_slice(b"PK\x03\x04");
            body.extend_from_slice(&head);
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(&data);
        }
        let start = body.len() as u32;
        body.extend_from_slice(&directory);
        body.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        body.extend_from_slice(&[files.len() as u8, 0, files.len() as u8, 0]);
        body.extend_from_slice(&(directory.len() as u32).to_le_bytes());
        body.extend_from_slice(&start.to_le_bytes());
        body.extend_from_slice(&[0; 2]);
        body
    }

    fn gzip(plain: &[u8]) -> Vec<u8> {
        let head = b"\x1f\x8b\x08\0\0\0\0\0\0\0";
        [&head[..], &packed(plain, &RECIPES[0]), b"checksum"].concat()
    }

    fn png(side: usize, noise: &mut Noise) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = Vec::new();
        header.extend_from_slice(&(side as u32).to_be_bytes());
        header.extend_from_slice(&(side as u32).to_be_bytes());
        header.extend_from_slice(&[8, 0, 0, 0, 0]);
        let mut scan = noise.rows((side + 1) * side);
        scan.iter_mut().step_by(side + 1).for_each(|b| *b = 0);
        let pixels = [b"\x78\x9c", &packed(&scan, &RECIPES[0])[..], b"sum."].concat();
        for (tag, body) in [(b"IHDR", &header), (b"IDAT", &pixels), (b"IEND", &Vec::new())] {
            file.extend_from_slice(&(body.len() as u32).to_be_bytes());
            file.extend_from_slice(tag);
            file.extend_from_slice(body);
            file.extend_from_slice(b"crc.");
        }
        file
    }

    fn unwrap(name: &core::ffi::CStr, file: &[u8], room: &mut Allowance) -> KramTxOut {
        let mut out = KramTxOut::default();
        let mut input = KramBuf::from_vec(file.to_vec());
        unsafe { tx_forward(name.as_ptr().cast_mut(), &mut input, 0, false, room, &mut out) };
        out
    }

    fn rebuild(tx: &KramTxOut) -> Vec<u8> {
        let node = KramTxNode {
            kind: tx.kind,
            meta: tx.meta.clone().into_boxed_slice(),
            ..Default::default()
        };
        let streams = tx.streams.iter().map(|s| s.data.clone());
        let mut streams: Vec<_> = streams.map(KramBuf::from_vec).collect();
        let children = tx.children.iter().map(rebuild);
        let mut children: Vec<_> = children.map(KramBuf::from_vec).collect();
        let mut out = KramBuf::EMPTY;
        unsafe {
            assert!(tx_inverse(&node, &mut streams, &mut children, 1 << 30, &mut out));
            streams.iter_mut().chain(&mut children).for_each(|b| buf_free(b));
            out.take_vec()
        }
    }

    // How many containers were opened, on all levels.
    fn opened(tx: &KramTxOut) -> usize {
        let kinds = [TX_ZIP_DEFLATE, TX_GZIP_DEFLATE, TX_PDF_FLATE, TX_PNG_PIXELS];
        usize::from(kinds.contains(&tx.kind)) + tx.children.iter().map(opened).sum::<usize>()
    }

    #[test]
    fn all_levels_of_a_file_share_one_allowance() {
        let mut noise = Noise(2024);
        let pdf = packed(&noise.words(50000), &RECIPES[0]);
        let pdf = [b"%PDF-1.7\nstream\n\x78\x9c", &pdf[..], b"sum.\nendstream\n%%EOF\n"].concat();
        let texts = [noise.words(40000), noise.words(30000), noise.words(90)];
        let image = png(150, &mut noise);
        let inner = zip(&[("a.txt", &texts[0]), ("b.png", &image), ("c.txt", &texts[2])]);
        let file = zip(&[
            ("first.zip", &inner),
            ("log.gz", &gzip(&texts[1])),
            ("page.pdf", &pdf),
            ("photo.png", &png(130, &mut noise)),
        ]);
        let archive = AtomicI64::new(1 << 30);
        let with = |file_bytes| {
            let mut room = Allowance::new(0, &archive);
            room.file = file_bytes;
            let out = unwrap(c"all.zip", &file, &mut room);
            assert!(rebuild(&out) == file);
            (out, room.file)
        };
        let (all, left) = with(1 << 30);
        assert_eq!(opened(&all), 6);
        let need = (1 << 30) - left;
        assert_eq!(archive.load(Ordering::Relaxed), (1 << 30) - need as i64);
        // Every level counts, from the packed inner files to the last pixel.
        assert!(need > 40000 + 30000 + 90 + 50000 + 151 * 150 + 131 * 130 + inner.len());
        let (exact, left) = with(need);
        assert!((opened(&exact), left) == (6, 0) && exact.stream_bytes() == all.stream_bytes());
        // One byte less, and only the last part stays packed.
        let (short, left) = with(need - 1);
        assert_eq!((opened(&short), left), (5, 0));
        // Fewer and fewer parts fit. Every result still gives the same file.
        let mut last = 6;
        for part in (0..need).rev().step_by(need / 40) {
            let count = opened(&with(part).0);
            assert!(count <= last);
            last = count;
        }
        assert_eq!((last, with(0).0.kind), (0, TX_RAW));
    }

    #[test]
    fn a_file_may_unpack_to_64_mib_and_a_multiple_of_its_size() {
        assert_eq!(Allowance::most(0), 64 << 20);
        assert_eq!(Allowance::most(1 << 20), 128 << 20);
        assert_eq!(Allowance::most(64 << 20), 640 << 20);
        // Inside a ZIP, 33 MiB of zeros take 200 bytes. Two of them are one
        // too many for a small file, although each is below the limit for a
        // single container.
        let archive = AtomicI64::new(1 << 40);
        for (mib, count) in [(31, 3), (33, 2)] {
            let inner = zip(&[("zeros", &alloc::vec![0; mib << 20])]);
            let file = zip(&[("1.zip", &inner), ("2.zip", &inner)]);
            let out = unwrap(c"two.zip", &file, &mut Allowance::new(file.len(), &archive));
            assert_eq!(opened(&out), count);
            assert!(out.stream_bytes() < 65 << 20 && rebuild(&out) == file);
        }
    }

    #[test]
    fn streams_read_in_vain_have_a_limit_too() {
        let good = packed(&Noise(5).words(5000), &RECIPES[0]);
        // One byte too many. That shows only after 8 MiB of zeros.
        let bad = [&packed(&alloc::vec![0; 8 << 20], &RECIPES[0]), &b"\0"[..]].concat();
        let archive = AtomicI64::new(1 << 30);
        for (count, kind) in [(8, TX_PDF_FLATE), (9, TX_RAW)] {
            let mut file = b"%PDF-1.7\n".to_vec();
            for stream in core::iter::repeat_n(&bad, count).chain([&good]) {
                file.extend_from_slice(b"stream\n\x78\x9c");
                file.extend_from_slice(stream);
                file.extend_from_slice(b"sum.\nendstream\n");
            }
            let out = unwrap(c"a.pdf", &file, &mut Allowance::new(file.len(), &archive));
            assert!(out.kind == kind && rebuild(&out) == file);
        }
    }

    #[test]
    fn all_files_of_an_archive_share_what_is_left() {
        let mut noise = Noise(64);
        let archive = AtomicI64::new(100000);
        for (len, count, left) in [
            (60000, 1, 40000),
            (40000, 1, 0),
            // From the first part that does not fit on, nothing is unwrapped.
            (1, 0, -1),
            (1, 0, -1),
        ] {
            let file = gzip(&noise.words(len));
            let out = unwrap(c"a.gz", &file, &mut Allowance::new(file.len(), &archive));
            assert_eq!(opened(&out), count);
            assert_eq!(archive.load(Ordering::Relaxed), left);
            assert!(rebuild(&out) == file);
        }
    }

    #[test]
    fn gzip_headers_are_bounded_and_names_are_preserved() {
        let stream = b"\x1f\x8b\x08\x1e\0\0\0\0\0\0\x03\0xyzinside.csv\0note\0ab0123456789";
        let (offset, name) = gzip_header(stream, b"fallback.gz").unwrap();
        assert_eq!(name, b"inside.csv");
        assert_eq!(&stream[offset..], b"0123456789");
        assert!(gzip_header(&stream[..offset + 8], b"other").is_none());
        let bare = b"\x1f\x8b\x08\0\0\0\0\0\0\0abcd12345678";
        assert_eq!(
            gzip_header(bare, b"table.tsv.GZ"),
            Some((10, &b"table.tsv"[..]))
        );
    }
}
