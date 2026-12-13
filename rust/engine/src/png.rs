//! Pure-Rust PNG codec (zero external crates).
//!
//! Decodes 8/16-bit gray, RGB, palette, gray+alpha and RGBA, non-interlaced.
//! Encodes 8-bit RGBA with a small fixed-Huffman DEFLATE compressor and
//! adaptive row filters, so saved diagrams stay reasonably small.

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize) -> Image {
        Image { w, h, rgba: vec![0u8; w * h * 4] }
    }

    pub fn filled(w: usize, h: usize, c: [u8; 4]) -> Image {
        let mut img = Image::new(w, h);
        let mut i = 0;
        while i < img.rgba.len() {
            img.rgba[i] = c[0];
            img.rgba[i + 1] = c[1];
            img.rgba[i + 2] = c[2];
            img.rgba[i + 3] = c[3];
            i += 4;
        }
        img
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.w + x) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: [u8; 4]) {
        let i = (y * self.w + x) * 4;
        self.rgba[i] = c[0];
        self.rgba[i + 1] = c[1];
        self.rgba[i + 2] = c[2];
        self.rgba[i + 3] = c[3];
    }

    /// Dark, opaque copy on a white page — what a scanned diagram looks like.
    pub fn on_white(&self) -> Image {
        let mut out = Image::filled(self.w, self.h, [255, 255, 255, 255]);
        for y in 0..self.h {
            for x in 0..self.w {
                let c = self.get(x, y);
                let a = c[3] as u32;
                for k in 0..3 {
                    out.rgba[(y * self.w + x) * 4 + k] =
                        ((c[k] as u32 * a + 255 * (255 - a)) / 255) as u8;
                }
            }
        }
        out
    }
}

/* ── checksums ─────────────────────────────────────────────────────────── */

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for n in 0..256u32 {
        let mut c = n;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        t[n as usize] = c;
    }
    t
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let t = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for p in parts {
        for &b in *p {
            c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/* ── inflate (RFC 1950/1951) ──────────────────────────────────────────── */

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, pos: 0, bit: 0 }
    }

    fn need(&mut self, n: u32) -> Result<(), String> {
        if self.bit + n <= 32 {
            return Ok(());
        }
        Err("deflate stream truncated".into())
    }

    fn bits(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0u32;
        let mut got = 0u32;
        while got < n {
            if self.pos >= self.data.len() {
                return Err("deflate stream truncated".into());
            }
            let byte = self.data[self.pos] as u32;
            let avail = 8 - self.bit;
            let take = (n - got).min(avail);
            let chunk = (byte >> self.bit) & ((1u32 << take) - 1);
            v |= chunk << got;
            got += take;
            self.bit += take;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(v)
    }

    fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
}

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn build(lengths: &[u8]) -> Result<Huffman, String> {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let mut offs = [0u16; 16];
        for i in 1..16 {
            offs[i] = offs[i - 1] + count[i - 1];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Huffman { count, symbol })
    }

    fn decode(&self, br: &mut BitReader) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            br.need(1)?;
            code |= br.bits(1)? as i32;
            let count = self.count[len] as i32;
            if code - first < count {
                return Ok(self.symbol[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("bad huffman code".into())
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

pub fn inflate(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 2 {
        return Err("zlib header missing".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 || ((cmf as u16) * 256 + flg as u16) % 31 != 0 {
        return Err("not a zlib stream".into());
    }
    let mut br = BitReader::new(&data[2..]);
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 3);
    loop {
        let last = br.bits(1)?;
        let kind = br.bits(2)?;
        match kind {
            0 => {
                br.align();
                if br.pos + 4 > br.data.len() {
                    return Err("stored block truncated".into());
                }
                let len = br.data[br.pos] as usize | (br.data[br.pos + 1] as usize) << 8;
                br.pos += 4;
                if br.pos + len > br.data.len() {
                    return Err("stored block overrun".into());
                }
                out.extend_from_slice(&br.data[br.pos..br.pos + len]);
                br.pos += len;
            }
            1 => {
                let mut lengths = [0u8; 288];
                for (i, l) in lengths.iter_mut().enumerate() {
                    *l = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let lit = Huffman::build(&lengths)?;
                let dist = Huffman::build(&[5u8; 30])?;
                inflate_block(&mut br, &mut out, &lit, &dist)?;
            }
            2 => {
                let hlit = br.bits(5)? as usize + 257;
                let hdist = br.bits(5)? as usize + 1;
                let hclen = br.bits(4)? as usize + 4;
                const ORDER: [usize; 19] =
                    [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for i in 0..hclen {
                    cl[ORDER[i]] = br.bits(3)? as u8;
                }
                let clh = Huffman::build(&cl)?;
                let mut lengths = vec![0u8; hlit + hdist];
                let mut i = 0;
                while i < hlit + hdist {
                    let sym = clh.decode(&mut br)?;
                    match sym {
                        0..=15 => {
                            lengths[i] = sym as u8;
                            i += 1;
                        }
                        16 => {
                            if i == 0 {
                                return Err("repeat with no previous length".into());
                            }
                            let prev = lengths[i - 1];
                            let n = 3 + br.bits(2)? as usize;
                            for _ in 0..n {
                                if i < lengths.len() {
                                    lengths[i] = prev;
                                    i += 1;
                                }
                            }
                        }
                        17 => {
                            let n = 3 + br.bits(3)? as usize;
                            i += n;
                        }
                        18 => {
                            let n = 11 + br.bits(7)? as usize;
                            i += n;
                        }
                        _ => return Err("bad code length symbol".into()),
                    }
                }
                if i > hlit + hdist {
                    return Err("code lengths overrun".into());
                }
                let lit = Huffman::build(&lengths[..hlit])?;
                let dist = Huffman::build(&lengths[hlit..])?;
                inflate_block(&mut br, &mut out, &lit, &dist)?;
            }
            _ => return Err("bad block type".into()),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

fn inflate_block(
    br: &mut BitReader,
    out: &mut Vec<u8>,
    lit: &Huffman,
    dist: &Huffman,
) -> Result<(), String> {
    loop {
        let sym = lit.decode(br)?;
        match sym {
            0..=255 => out.push(sym as u8),
            256 => return Ok(()),
            257..=285 => {
                let idx = (sym - 257) as usize;
                let len = LEN_BASE[idx] as usize + br.bits(LEN_EXTRA[idx] as u32)? as usize;
                let dsym = dist.decode(br)? as usize;
                if dsym >= 30 {
                    return Err("bad distance symbol".into());
                }
                let d = DIST_BASE[dsym] as usize + br.bits(DIST_EXTRA[dsym] as u32)? as usize;
                if d > out.len() {
                    return Err("distance beyond output".into());
                }
                let start = out.len() - d;
                for k in 0..len {
                    let b = out[start + k];
                    out.push(b);
                }
            }
            _ => return Err("bad literal symbol".into()),
        }
        if out.len() > 64 * 1024 * 1024 {
            return Err("decompressed image too large".into());
        }
    }
}

/* ── PNG decode ───────────────────────────────────────────────────────── */

fn be32(b: &[u8]) -> u32 {
    ((b[0] as u32) << 24) | ((b[1] as u32) << 16) | ((b[2] as u32) << 8) | b[3] as u32
}

pub fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 8 || bytes[..8] != SIG {
        return Err("not a PNG file".into());
    }
    let mut pos = 8;
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut idat: Vec<u8> = Vec::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut seen_ihdr = false;
    while pos + 8 <= bytes.len() {
        let len = be32(&bytes[pos..]) as usize;
        let ctag = &bytes[pos + 4..pos + 8];
        let dstart = pos + 8;
        if dstart + len + 4 > bytes.len() {
            return Err("chunk overrun".into());
        }
        let data = &bytes[dstart..dstart + len];
        match ctag {
            b"IHDR" => {
                if len < 13 {
                    return Err("bad IHDR".into());
                }
                w = be32(data) as usize;
                h = be32(&data[4..]) as usize;
                depth = data[8];
                ctype = data[9];
                interlace = data[12];
                if data[10] != 0 || data[11] != 0 {
                    return Err("unsupported png compression/filter".into());
                }
                seen_ihdr = true;
            }
            b"PLTE" => {
                palette.clear();
                for c in data.chunks(3) {
                    if c.len() == 3 {
                        palette.push([c[0], c[1], c[2], 255]);
                    }
                }
            }
            b"tRNS" => trns = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos = dstart + len + 4;
    }
    if !seen_ihdr || w == 0 || h == 0 {
        return Err("PNG has no usable header".into());
    }
    if interlace != 0 {
        return Err("interlaced PNG is not supported".into());
    }
    if w * h > 40_000_000 {
        return Err("image too large".into());
    }
    let raw = inflate(&idat)?;
    let channels = match ctype {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err("bad color type".into()),
    };
    let bpp_bits = channels * depth as usize;
    let bpp = (bpp_bits + 7) / 8;
    let stride = (w * bpp_bits + 7) / 8;
    let expected = (stride + 1) * h;
    if raw.len() < expected {
        return Err(format!("PNG pixel data short: {} < {}", raw.len(), expected));
    }
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut out = Image::new(w, h);
    for y in 0..h {
        let base = y * (stride + 1);
        let filter = raw[base];
        cur.copy_from_slice(&raw[base + 1..base + 1 + stride]);
        for x in 0..stride {
            let a = if x >= bpp { cur[x - bpp] as i32 } else { 0 };
            let b = prev[x] as i32;
            let c = if x >= bpp { prev[x - bpp] as i32 } else { 0 };
            let v = cur[x] as i32;
            let add = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let pa = (p - a).abs();
                    let pb = (p - b).abs();
                    let pc = (p - c).abs();
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => return Err("bad png filter".into()),
            };
            cur[x] = ((v + add) & 0xFF) as u8;
        }
        for x in 0..w {
            let (r, g, b, a);
            match ctype {
                0 => {
                    let v = sample_gray(&cur, x, depth);
                    r = v;
                    g = v;
                    b = v;
                    a = 255;
                }
                4 => {
                    let v = sample_gray(&cur, x, depth);
                    r = v;
                    g = v;
                    b = v;
                    a = sample_byte(&cur, channels * x + 1, depth);
                }
                2 => {
                    r = sample_byte(&cur, channels * x, depth);
                    g = sample_byte(&cur, channels * x + 1, depth);
                    b = sample_byte(&cur, channels * x + 2, depth);
                    a = 255;
                }
                6 => {
                    r = sample_byte(&cur, channels * x, depth);
                    g = sample_byte(&cur, channels * x + 1, depth);
                    b = sample_byte(&cur, channels * x + 2, depth);
                    a = sample_byte(&cur, channels * x + 3, depth);
                }
                3 => {
                    let idx = sample_index(&cur, x, depth);
                    let mut c = *palette.get(idx).unwrap_or(&[0, 0, 0, 255]);
                    if let Some(&t) = trns.get(idx) {
                        c[3] = t;
                    }
                    r = c[0];
                    g = c[1];
                    b = c[2];
                    a = c[3];
                }
                _ => return Err("bad color type".into()),
            }
            out.set(x, y, [r, g, b, a]);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    Ok(out)
}

fn sample_byte(row: &[u8], byte_index: usize, depth: u8) -> u8 {
    match depth {
        8 => row.get(byte_index).copied().unwrap_or(0),
        16 => row.get(byte_index * 2).copied().unwrap_or(0),
        _ => sample_index(row, byte_index, depth) as u8,
    }
}

fn sample_gray(row: &[u8], x: usize, depth: u8) -> u8 {
    match depth {
        8 => row.get(x).copied().unwrap_or(0),
        16 => row.get(x * 2).copied().unwrap_or(0),
        d => {
            let v = sample_index(row, x, d) as u32;
            let max = (1u32 << d) - 1;
            (v * 255 / max) as u8
        }
    }
}

fn sample_index(row: &[u8], x: usize, depth: u8) -> usize {
    match depth {
        8 => row.get(x).copied().unwrap_or(0) as usize,
        16 => row.get(x * 2).copied().unwrap_or(0) as usize,
        4 => {
            let b = row.get(x / 2).copied().unwrap_or(0);
            if x % 2 == 0 {
                (b >> 4) as usize
            } else {
                (b & 0x0F) as usize
            }
        }
        2 => {
            let b = row.get(x / 4).copied().unwrap_or(0);
            let sh = 6 - (x % 4) * 2;
            ((b >> sh) & 0x03) as usize
        }
        1 => {
            let b = row.get(x / 8).copied().unwrap_or(0);
            ((b >> (7 - x % 8)) & 0x01) as usize
        }
        _ => 0,
    }
}

/* ── deflate (fixed Huffman + LZ77) ───────────────────────────────────── */

struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter { out: Vec::with_capacity(1 << 16), acc: 0, n: 0 }
    }

    fn put(&mut self, value: u32, bits: u32) {
        self.acc |= (value as u64 & ((1u64 << bits) - 1)) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn put_huff(&mut self, code: u32, bits: u32) {
        // Huffman codes go out most-significant bit first.
        let mut rev = 0u32;
        for i in 0..bits {
            rev |= ((code >> i) & 1) << (bits - 1 - i);
        }
        self.put(rev, bits);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push((self.acc & 0xFF) as u8);
        }
        self.out
    }
}

fn put_lit(w: &mut BitWriter, sym: u16) {
    match sym {
        0..=143 => w.put_huff(0x30 + sym as u32, 8),
        144..=255 => w.put_huff(0x190 + (sym as u32 - 144), 9),
        256..=279 => w.put_huff(sym as u32 - 256, 7),
        _ => w.put_huff(0xC0 + (sym as u32 - 280), 8),
    }
}

fn put_match(w: &mut BitWriter, len: usize, dist: usize) {
    let mut li = 0usize;
    while li + 1 < 29 && LEN_BASE[li + 1] as usize <= len {
        li += 1;
    }
    put_lit(w, 257 + li as u16);
    if LEN_EXTRA[li] > 0 {
        w.put((len - LEN_BASE[li] as usize) as u32, LEN_EXTRA[li] as u32);
    }
    let mut di = 0usize;
    while di + 1 < 30 && DIST_BASE[di + 1] as usize <= dist {
        di += 1;
    }
    w.put_huff(di as u32, 5);
    if DIST_EXTRA[di] > 0 {
        w.put((dist - DIST_BASE[di] as usize) as u32, DIST_EXTRA[di] as u32);
    }
}

fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(1, 1); // final block
    w.put(1, 2); // fixed Huffman
    const HBITS: usize = 15;
    const HSIZE: usize = 1 << HBITS;
    let mut head = vec![usize::MAX; HSIZE.max(1)];
    let mut prev = vec![usize::MAX; data.len().max(1)];
    let hash = |d: &[u8], i: usize| -> usize {
        let a = d[i] as usize;
        let b = d[i + 1] as usize;
        let c = d[i + 2] as usize;
        ((a << 10 ^ b << 5 ^ c) & (HSIZE - 1)) as usize
    };
    let mut i = 0usize;
    let n = data.len();
    while i < n {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 2 < n {
            let h = hash(data, i);
            let mut cand = head[h];
            let mut chain = 0;
            while cand != usize::MAX && i - cand <= 32768 && chain < 24 {
                let max = (n - i).min(258);
                let mut l = 0usize;
                while l < max && data[cand + l] == data[i + l] {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_dist = i - cand;
                    if l >= 128 {
                        break;
                    }
                }
                cand = prev[cand];
                chain += 1;
            }
        }
        if best_len >= 3 {
            put_match(&mut w, best_len, best_dist);
            let end = (i + best_len).min(n.saturating_sub(2));
            for k in i..end {
                let h = hash(data, k);
                prev[k] = head[h];
                head[h] = k;
            }
            i += best_len;
        } else {
            put_lit(&mut w, data[i] as u16);
            if i + 2 < n {
                let h = hash(data, i);
                prev[i] = head[h];
                head[h] = i;
            }
            i += 1;
        }
    }
    put_lit(&mut w, 256);
    w.finish()
}

fn zlib_wrap(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    out.push(0x78);
    out.push(0x9C);
    out.extend_from_slice(&deflate_fixed(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/* ── PNG encode ───────────────────────────────────────────────────────── */

pub fn encode_png(img: &Image) -> Vec<u8> {
    let w = img.w;
    let h = img.h;
    let stride = w * 4;
    let mut filtered = Vec::with_capacity((stride + 1) * h);
    let mut zero = vec![0u8; stride];
    let mut cand = vec![0u8; stride];
    let mut best = vec![0u8; stride];
    for y in 0..h {
        let row = &img.rgba[y * stride..(y + 1) * stride];
        let mut best_kind = 0u8;
        let mut best_score = u64::MAX;
        for kind in 0..5u8 {
            for x in 0..stride {
                let raw = row[x] as i32;
                let a = if x >= 4 { row[x - 4] as i32 } else { 0 };
                let b = zero[x] as i32;
                let c = if x >= 4 { zero[x - 4] as i32 } else { 0 };
                let paeth = {
                    let p = a + b - c;
                    let pa = (p - a).abs();
                    let pb = (p - b).abs();
                    let pc = (p - c).abs();
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                };
                let pred = match kind {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => (a + b) / 2,
                    _ => paeth,
                };
                cand[x] = (raw - pred).rem_euclid(256) as u8;
            }
            let score: u64 = cand.iter().map(|&v| (v as i8).unsigned_abs() as u64).sum();
            if score < best_score {
                best_score = score;
                best_kind = kind;
                best.copy_from_slice(&cand);
            }
        }
        filtered.push(best_kind);
        filtered.extend_from_slice(&best);
        zero.copy_from_slice(row);
    }
    let compressed = zlib_wrap(&filtered);

    let mut out = Vec::with_capacity(compressed.len() + 1024);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut out, b"IHDR", &ihdr);
    // split IDAT so decoders with small limits stay happy
    for part in compressed.chunks(1 << 18) {
        push_chunk(&mut out, b"IDAT", part);
    }
    push_chunk(&mut out, b"IEND", &[]);
    out
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = crc32(&[tag, data]);
    out.extend_from_slice(&crc.to_be_bytes());
}
