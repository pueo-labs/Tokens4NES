//! Pictures in and out as PNG, with our own bounded decompressor.
//!
//! [`read`] takes indexed, grey and colour pictures of up to 8 bits, with or
//! without transparency. An indexed picture keeps its palette order, because
//! an artist's palette means something. Sizes are checked before any memory is
//! taken, and a picture can never unpack to more than its stated size.

/// The widest or tallest picture we read or write.
pub const MAX_SIDE: usize = 16_384;
/// The most pixels we read or write.
pub const MAX_PIXELS: usize = 8 << 20;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Colours are red, green, blue and alpha, where alpha 0 is clear.
pub type Color = [u8; 4];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Pixels,
}

/// One entry per pixel, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pixels {
    Indexed {
        palette: Vec<Color>,
        indexes: Vec<u8>,
    },
    Direct(Vec<Color>),
}

impl Image {
    /// A picture from packed red, green and blue bytes.
    pub fn from_rgb(width: usize, height: usize, rgb: &[u8]) -> Result<Self, String> {
        check_size(width, height)?;
        if rgb.len() != width * height * 3 {
            return Err(format!(
                "a {width} by {height} picture needs {} colour bytes, not {}",
                width * height * 3,
                rgb.len()
            ));
        }
        let pixels = rgb.as_chunks().0.iter().map(|&[r, g, b]| [r, g, b, 255]);
        Ok(Self {
            width,
            height,
            pixels: Pixels::Direct(pixels.collect()),
        })
    }

    /// The colour at `x`, `y`.
    pub fn color(&self, x: usize, y: usize) -> Color {
        assert!(x < self.width && y < self.height, "outside the picture");
        let at = y * self.width + x;
        match &self.pixels {
            Pixels::Indexed { palette, indexes } => palette[usize::from(indexes[at])],
            Pixels::Direct(colors) => colors[at],
        }
    }

    /// Every pixel's colour, row by row.
    pub fn colors(&self) -> Vec<Color> {
        match &self.pixels {
            Pixels::Indexed { palette, indexes } => {
                indexes.iter().map(|&i| palette[usize::from(i)]).collect()
            }
            Pixels::Direct(colors) => colors.clone(),
        }
    }
}

fn check_size(width: usize, height: usize) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("this picture has no pixels".into());
    }
    if width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_PIXELS {
        return Err(format!(
            "this picture is {width} by {height}. The limit is {MAX_SIDE} on a side and {MAX_PIXELS} pixels in all"
        ));
    }
    Ok(())
}

/// Read a PNG.
pub fn read(bytes: &[u8]) -> Result<Image, String> {
    let short = || String::from("this PNG is cut short");
    let mut rest = match bytes.strip_prefix(SIGNATURE) {
        Some(rest) => rest,
        None if SIGNATURE.starts_with(bytes) => return Err(short()),
        None => return Err("this is not a PNG".into()),
    };
    let mut header: Option<Header> = None;
    let mut palette = Vec::new();
    let mut clear: &[u8] = &[];
    let mut packed = Vec::new();
    loop {
        let (size, after) = rest.split_first_chunk().ok_or_else(short)?;
        let size = u32::from_be_bytes(*size) as usize;
        let whole = size.checked_add(4).ok_or_else(short)?;
        let (named, after) = after.split_at_checked(whole).ok_or_else(short)?;
        let (crc, after) = after.split_first_chunk().ok_or_else(short)?;
        if crc32(&[named]) != u32::from_be_bytes(*crc) {
            return Err("this PNG is damaged: a checksum is wrong".into());
        }
        rest = after;
        let (name, data) = named.split_at(4);
        let Some(header) = &header else {
            if name != b"IHDR" {
                return Err("this PNG does not start with its header".into());
            }
            header = Some(Header::read(data)?);
            continue;
        };
        match name {
            b"PLTE" => {
                if !palette.is_empty() || data.len() % 3 != 0 || !(3..=768).contains(&data.len()) {
                    return Err("this PNG has a damaged palette".into());
                }
                palette = data
                    .as_chunks()
                    .0
                    .iter()
                    .map(|&[r, g, b]| [r, g, b, 255])
                    .collect();
            }
            b"tRNS" => clear = data,
            b"IDAT" => packed.extend_from_slice(data),
            b"IEND" => return header.unpack(palette, clear, &packed),
            // A capital first letter marks a block we may not ignore.
            _ if name[0].is_ascii_uppercase() => {
                return Err("this PNG needs a feature this tool does not have".into());
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Grey,
    Rgb,
    Indexed,
    GreyAlpha,
    Rgba,
}

struct Header {
    width: usize,
    height: usize,
    bits: usize,
    kind: Kind,
}

impl Header {
    fn read(data: &[u8]) -> Result<Self, String> {
        let &[a, b, c, d, e, f, g, h, bits, kind, 0, 0, interlaced] = data else {
            return Err("this PNG has a damaged header".into());
        };
        let width = u32::from_be_bytes([a, b, c, d]) as usize;
        let height = u32::from_be_bytes([e, f, g, h]) as usize;
        check_size(width, height)?;
        let kind = match (kind, bits) {
            (_, 16) => return Err("save this PNG with 8 bits per channel, not 16".into()),
            (0, 1 | 2 | 4 | 8) => Kind::Grey,
            (2, 8) => Kind::Rgb,
            (3, 1 | 2 | 4 | 8) => Kind::Indexed,
            (4, 8) => Kind::GreyAlpha,
            (6, 8) => Kind::Rgba,
            _ => return Err("this PNG has a damaged header".into()),
        };
        if interlaced != 0 {
            return Err("save this PNG without interlacing".into());
        }
        Ok(Self {
            width,
            height,
            bits: bits.into(),
            kind,
        })
    }

    fn unpack(&self, palette: Vec<Color>, clear: &[u8], packed: &[u8]) -> Result<Image, String> {
        let channels = match self.kind {
            Kind::Grey | Kind::Indexed => 1,
            Kind::GreyAlpha => 2,
            Kind::Rgb => 3,
            Kind::Rgba => 4,
        };
        let row = (self.width * channels * self.bits).div_ceil(8);
        let size = (row + 1) * self.height;
        let mut raw = unzip(packed, size)?;
        if raw.len() != size {
            return Err("this PNG is cut short".into());
        }
        let step = (channels * self.bits).div_ceil(8);
        undo_filters(&mut raw, row, step)?;

        let rows = raw.chunks_exact(row + 1).map(|line| &line[1..]);
        let pixels = if self.bits < 8 || channels == 1 {
            let mut samples = Vec::with_capacity(self.width * self.height);
            for line in rows {
                samples.extend((0..self.width).map(|x| {
                    let bit = x * self.bits;
                    let shift = 8 - self.bits - bit % 8;
                    (line[bit / 8] >> shift) & (0xff >> (8 - self.bits))
                }));
            }
            if self.kind == Kind::Indexed {
                Pixels::Indexed {
                    palette: with_alpha(palette, clear, &samples)?,
                    indexes: samples,
                }
            } else {
                let key = color_key::<1>(clear)?;
                let scale = 255 / (0xff >> (8 - self.bits));
                let color = |s: u8| {
                    let level = s * scale;
                    let alpha = if key == Some([s]) { 0 } else { 255 };
                    [level, level, level, alpha]
                };
                Pixels::Direct(samples.into_iter().map(color).collect())
            }
        } else {
            let mut colors = Vec::with_capacity(self.width * self.height);
            let key = match self.kind {
                Kind::Rgb => color_key::<3>(clear)?,
                _ => None,
            };
            for p in rows.flat_map(|line| line.chunks_exact(channels)) {
                colors.push(match *p {
                    [level, alpha] => [level, level, level, alpha],
                    [r, g, b] => [r, g, b, if key == Some([r, g, b]) { 0 } else { 255 }],
                    [r, g, b, a] => [r, g, b, a],
                    _ => unreachable!("2, 3 or 4 channels"),
                });
            }
            Pixels::Direct(colors)
        };
        Ok(Image {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}

/// Add the alpha table to a palette and check that every pixel has a colour.
fn with_alpha(mut palette: Vec<Color>, clear: &[u8], indexes: &[u8]) -> Result<Vec<Color>, String> {
    if clear.len() > palette.len() {
        return Err("this PNG has a damaged palette".into());
    }
    for (color, &alpha) in palette.iter_mut().zip(clear) {
        color[3] = alpha;
    }
    let highest = indexes.iter().copied().max().unwrap_or(0);
    if usize::from(highest) >= palette.len() {
        return Err(format!(
            "this PNG uses colour {highest}, and its palette has {}",
            palette.len()
        ));
    }
    Ok(palette)
}

/// The one colour that means clear, stored as 16-bit numbers.
fn color_key<const N: usize>(clear: &[u8]) -> Result<Option<[u8; N]>, String> {
    if clear.is_empty() {
        return Ok(None);
    }
    if clear.len() != N * 2 {
        return Err("this PNG has a damaged clear colour".into());
    }
    Ok(Some(std::array::from_fn(|i| clear[i * 2 + 1])))
}

fn undo_filters(raw: &mut [u8], row: usize, step: usize) -> Result<(), String> {
    let mut above = vec![0u8; row];
    for line in raw.chunks_exact_mut(row + 1) {
        let (filter, line) = line.split_at_mut(1);
        for x in 0..row {
            let left = if x >= step { line[x - step] } else { 0 };
            let corner = if x >= step { above[x - step] } else { 0 };
            let up = above[x];
            let guess = match filter[0] {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let [a, b, c] = [left, up, corner].map(i16::from);
                    let (da, db, dc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    if da <= db && da <= dc {
                        left
                    } else if db <= dc {
                        up
                    } else {
                        corner
                    }
                }
                _ => return Err("this PNG is damaged: unknown filter".into()),
            };
            line[x] = line[x].wrapping_add(guess);
        }
        above.copy_from_slice(line);
    }
    Ok(())
}

/// Write a PNG. Indexed pictures stay indexed. The same picture always gives
/// the same bytes.
pub fn write(image: &Image) -> Result<Vec<u8>, String> {
    let (width, height) = (image.width, image.height);
    check_size(width, height)?;
    let count = match &image.pixels {
        Pixels::Indexed { indexes, .. } => indexes.len(),
        Pixels::Direct(colors) => colors.len(),
    };
    if count != width * height {
        return Err(format!(
            "a {width} by {height} picture needs {} pixels, not {count}",
            width * height
        ));
    }
    let mut raw = Vec::new();
    let mut colors = Vec::new();
    let mut alphas = Vec::new();
    let kind = match &image.pixels {
        Pixels::Indexed { palette, indexes } => {
            let highest = indexes.iter().copied().max().unwrap_or(0);
            if palette.len() > 256 || usize::from(highest) >= palette.len() {
                return Err("a pixel has no colour in the palette".into());
            }
            for line in indexes.chunks_exact(width) {
                raw.push(0);
                raw.extend_from_slice(line);
            }
            colors.extend(palette.iter().flat_map(|c| [c[0], c[1], c[2]]));
            if palette.iter().any(|c| c[3] != 255) {
                alphas.extend(palette.iter().map(|c| c[3]));
            }
            3
        }
        Pixels::Direct(pixels) => {
            let solid = pixels.iter().all(|c| c[3] == 255);
            let channels = if solid { 3 } else { 4 };
            for line in pixels.chunks_exact(width) {
                raw.push(0);
                raw.extend(line.iter().flat_map(|c| &c[..channels]));
            }
            if solid { 2 } else { 6 }
        }
    };
    let mut header = Vec::new();
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([8, kind, 0, 0, 0]);

    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, b"IHDR", &header);
    if !colors.is_empty() {
        chunk(&mut out, b"PLTE", &colors);
    }
    if !alphas.is_empty() {
        chunk(&mut out, b"tRNS", &alphas);
    }
    chunk(&mut out, b"IDAT", &zip(&raw));
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(name);
    out.extend(data);
    out.extend(crc32(&[name, data]).to_be_bytes());
}

fn crc32(parts: &[&[u8]]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    let bytes = parts.iter().flat_map(|part| part.iter());
    !bytes.fold(!0u32, |crc, &byte| {
        TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8)
    })
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 is the longest run that cannot overflow.
    for run in data.chunks(5552) {
        for &byte in run {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    b << 16 | a
}

/// Unpack a zlib stream that may hold at most `max` bytes.
pub fn unzip(data: &[u8], max: usize) -> Result<Vec<u8>, String> {
    let &[method, flags, ref body @ ..] = data else {
        return Err("the packed data is cut short".into());
    };
    let header = u16::from_be_bytes([method, flags]);
    if method & 15 != 8 || header % 31 != 0 || flags & 32 != 0 {
        return Err("the packed data is damaged".into());
    }
    let (out, used) = inflate(body, max)?;
    match body[used..].first_chunk() {
        None => Err("the packed data is cut short".into()),
        Some(sum) if u32::from_be_bytes(*sum) != adler32(&out) => {
            Err("the packed data is damaged: its checksum is wrong".into())
        }
        Some(_) => Ok(out),
    }
}

// Copy lengths and distances, as base values and extra bits.
const LENGTHS: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
const DISTANCES: [(u16, u8); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 1),
    (7, 1),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 4),
    (49, 4),
    (65, 5),
    (97, 5),
    (129, 6),
    (193, 6),
    (257, 7),
    (385, 7),
    (513, 8),
    (769, 8),
    (1025, 9),
    (1537, 9),
    (2049, 10),
    (3073, 10),
    (4097, 11),
    (6145, 11),
    (8193, 12),
    (12289, 12),
    (16385, 13),
    (24577, 13),
];

/// Unpack raw deflate data into at most `max` bytes. Returns the bytes and how
/// much of `data` they took.
pub fn inflate(data: &[u8], max: usize) -> Result<(Vec<u8>, usize), String> {
    let damaged = || String::from("the packed data is damaged");
    let mut input = BitReader {
        data,
        at: 0,
        held: 0,
        count: 0,
    };
    let mut out = Vec::new();
    loop {
        let last = input.bits(1)? == 1;
        match input.bits(2)? {
            0 => {
                input.drop_partial_byte();
                let (size, check) = (input.bits(16)?, input.bits(16)?);
                if size ^ check != 0xffff {
                    return Err(damaged());
                }
                let end = input.at + size as usize;
                let bytes = data.get(input.at..end).ok_or(CUT_SHORT)?;
                if bytes.len() > max - out.len() {
                    return Err(TOO_LONG.into());
                }
                out.extend_from_slice(bytes);
                input.at = end;
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                let words = Codes::new(&lengths)?;
                copy_block(&mut input, &words, &Codes::new(&[5; 32])?, &mut out, max)?;
            }
            2 => {
                let (words, distances) = read_codes(&mut input)?;
                copy_block(&mut input, &words, &distances, &mut out, max)?;
            }
            _ => return Err(damaged()),
        }
        if last {
            return Ok((out, input.at));
        }
    }
}

const CUT_SHORT: &str = "the packed data is cut short";
const TOO_LONG: &str = "the packed data is longer than it should be";

fn copy_block(
    input: &mut BitReader,
    words: &Codes,
    distances: &Codes,
    out: &mut Vec<u8>,
    max: usize,
) -> Result<(), String> {
    let damaged = "the packed data is damaged";
    loop {
        let word = usize::from(words.read(input)?);
        if word == 256 {
            return Ok(());
        }
        if word < 256 {
            if out.len() == max {
                return Err(TOO_LONG.into());
            }
            out.push(word as u8);
            continue;
        }
        let &(base, extra) = LENGTHS.get(word - 257).ok_or(damaged)?;
        let length = usize::from(base) + input.bits(extra)? as usize;
        let code = usize::from(distances.read(input)?);
        let &(base, extra) = DISTANCES.get(code).ok_or(damaged)?;
        let distance = usize::from(base) + input.bits(extra)? as usize;
        let from = out.len().checked_sub(distance).ok_or(damaged)?;
        if length > max - out.len() {
            return Err(TOO_LONG.into());
        }
        // The copy may run into bytes it has just written.
        for at in from..from + length {
            out.push(out[at]);
        }
    }
}

/// The two code tables at the start of a block that brings its own.
fn read_codes(input: &mut BitReader) -> Result<(Codes, Codes), String> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let damaged = || String::from("the packed data is damaged");
    let words = input.bits(5)? as usize + 257;
    let distances = input.bits(5)? as usize + 1;
    let count = input.bits(4)? as usize + 4;
    if words > 286 || distances > 30 {
        return Err(damaged());
    }
    let mut lengths = [0u8; 19];
    for &at in &ORDER[..count] {
        lengths[at] = input.bits(3)? as u8;
    }
    let codes = Codes::new(&lengths)?;
    let mut lengths = Vec::new();
    while lengths.len() < words + distances {
        let (value, times) = match codes.read(input)? {
            length @ 0..=15 => (length as u8, 1),
            16 => {
                let before = *lengths.last().ok_or_else(damaged)?;
                (before, 3 + input.bits(2)?)
            }
            17 => (0, 3 + input.bits(3)?),
            _ => (0, 11 + input.bits(7)?),
        };
        lengths.resize(lengths.len() + times as usize, value);
    }
    if lengths.len() > words + distances || lengths[256] == 0 {
        return Err(damaged());
    }
    let (words, distances) = lengths.split_at(words);
    Ok((Codes::new(words)?, Codes::new(distances)?))
}

/// Variable-length codes, kept as how many there are of each length and the
/// symbols in code order.
struct Codes {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Codes {
    fn new(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &length in lengths {
            counts[usize::from(length)] += 1;
        }
        let used = lengths.len() as u16 - counts[0];
        counts[0] = 0;
        let mut free = 1i32;
        for &count in &counts[1..] {
            free = free * 2 - i32::from(count);
            if free < 0 {
                return Err("the packed data is damaged".into());
            }
        }
        // Only a table of at most one code may leave codes unused.
        if free > 0 && (used > 1 || used != counts[1]) {
            return Err("the packed data is damaged".into());
        }
        let mut symbols: Vec<u16> = (0..lengths.len() as u16)
            .filter(|&symbol| lengths[usize::from(symbol)] != 0)
            .collect();
        symbols.sort_by_key(|&symbol| lengths[usize::from(symbol)]);
        Ok(Self { counts, symbols })
    }

    fn read(&self, input: &mut BitReader) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0u32, 0u32, 0u32);
        for &count in &self.counts[1..] {
            code |= input.bits(1)?;
            let count = u32::from(count);
            if code < first + count {
                return Ok(self.symbols[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("the packed data is damaged".into())
    }
}

/// Reads bits from the low end of each byte, and never holds a whole byte back.
struct BitReader<'a> {
    data: &'a [u8],
    at: usize,
    held: u32,
    count: u32,
}

impl BitReader<'_> {
    fn bits(&mut self, count: u8) -> Result<u32, String> {
        let count = u32::from(count);
        while self.count < count {
            let byte = self.data.get(self.at).ok_or(CUT_SHORT)?;
            self.held |= u32::from(*byte) << self.count;
            self.count += 8;
            self.at += 1;
        }
        let value = self.held & ((1 << count) - 1);
        self.held >>= count;
        self.count -= count;
        Ok(value)
    }

    fn drop_partial_byte(&mut self) {
        self.held = 0;
        self.count = 0;
    }
}

/// Pack `data` as a zlib stream: one block of fixed codes with simple copies.
/// Not the smallest, but small for pictures and always the same.
pub fn zip(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32_768;
    const NONE: usize = usize::MAX;
    let mut out = BitWriter {
        bytes: vec![0x78, 0x01],
        held: 0,
        count: 0,
    };
    out.bits(0b011, 3); // The last block, with fixed codes.
    let mut seen = vec![NONE; 1 << 15];
    let slot = |at: usize| {
        let three = u32::from_le_bytes([data[at], data[at + 1], data[at + 2], 0]);
        (three.wrapping_mul(0x9e37_79b1) >> 17) as usize
    };
    let mut at = 0;
    while at < data.len() {
        let mut length = 0;
        let mut distance = 0;
        if at + 3 <= data.len() {
            let before = std::mem::replace(&mut seen[slot(at)], at);
            if before != NONE && at - before <= WINDOW {
                distance = at - before;
                let most = (data.len() - at).min(258);
                length = (0..most)
                    .take_while(|i| data[before + i] == data[at + i])
                    .count();
            }
        }
        if length < 3 {
            out.word(u32::from(data[at]));
            at += 1;
            continue;
        }
        let (code, extra, rest) = code_for(&LENGTHS, length);
        out.word(257 + code);
        out.bits(rest, extra);
        let (code, extra, rest) = code_for(&DISTANCES, distance);
        out.code(code, 5);
        out.bits(rest, extra);
        for skipped in at + 1..at + length {
            if skipped + 3 <= data.len() {
                seen[slot(skipped)] = skipped;
            }
        }
        at += length;
    }
    out.word(256);
    out.bits(0, 7); // Push out the last partial byte.
    let mut bytes = out.bytes;
    bytes.extend(adler32(data).to_be_bytes());
    bytes
}

/// The code for a length or distance, its number of extra bits and their value.
fn code_for(table: &[(u16, u8)], value: usize) -> (u32, u32, u32) {
    let code = table.partition_point(|&(base, _)| usize::from(base) <= value) - 1;
    let (base, extra) = table[code];
    (
        code as u32,
        extra.into(),
        (value - usize::from(base)) as u32,
    )
}

struct BitWriter {
    bytes: Vec<u8>,
    held: u32,
    count: u32,
}

impl BitWriter {
    fn bits(&mut self, value: u32, count: u32) {
        self.held |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.bytes.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    /// Codes go out from their high end, unlike everything else.
    fn code(&mut self, code: u32, count: u32) {
        self.bits(code.reverse_bits() >> (32 - count), count);
    }

    /// A byte, the end mark or a length, in the fixed code.
    fn word(&mut self, word: u32) {
        match word {
            0..=143 => self.code(0x30 + word, 8),
            144..=255 => self.code(0x190 + word - 144, 9),
            256..=279 => self.code(word - 256, 7),
            _ => self.code(0xc0 + word - 280, 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Image {
        let colors = (0..40 * 30).map(|i: usize| {
            let (x, y) = (i % 40, i / 40);
            [(x * 6) as u8, (y * 8) as u8, (x / 8 * y) as u8, 255]
        });
        Image {
            width: 40,
            height: 30,
            pixels: Pixels::Direct(colors.collect()),
        }
    }

    /// Build a PNG by hand from unfiltered or filtered rows.
    fn build(width: u32, height: u32, bits: u8, kind: u8, extra: &[Extra], raw: &[u8]) -> Vec<u8> {
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend([bits, kind, 0, 0, 0]);
        let mut out = SIGNATURE.to_vec();
        chunk(&mut out, b"IHDR", &header);
        for (name, data) in extra {
            chunk(&mut out, name, data);
        }
        chunk(&mut out, b"IDAT", &zip(raw));
        chunk(&mut out, b"IEND", &[]);
        out
    }
    type Extra<'a> = (&'a [u8; 4], &'a [u8]);

    #[test]
    fn what_is_written_reads_back() {
        let direct = picture();
        let bytes = write(&direct).unwrap();
        assert_eq!(read(&bytes).unwrap(), direct);
        assert_eq!(write(&direct).unwrap(), bytes);

        let mut clear = direct.clone();
        if let Pixels::Direct(colors) = &mut clear.pixels {
            colors[7][3] = 0;
        }
        assert_eq!(read(&write(&clear).unwrap()).unwrap(), clear);

        let indexed = Image {
            width: 40,
            height: 30,
            pixels: Pixels::Indexed {
                palette: vec![[0, 0, 0, 0], [255, 0, 0, 255], [1, 2, 3, 255]],
                indexes: (0..40 * 30).map(|i| (i / 7 % 3) as u8).collect(),
            },
        };
        let back = read(&write(&indexed).unwrap()).unwrap();
        assert_eq!(back, indexed);
        assert_eq!(back.color(7, 0), [255, 0, 0, 255]);
        assert_eq!(back.colors()[14], [1, 2, 3, 255]);
    }

    #[test]
    fn reads_small_depths_grey_and_clear_colours() {
        let red_blue: Extra = (b"PLTE", &[255, 0, 0, 0, 0, 255]);
        // Ten pixels at one bit each: 1010000011.
        let image = read(&build(10, 1, 1, 3, &[red_blue], &[0, 0b1010_0000, 0xc0])).unwrap();
        assert_eq!(image.color(0, 0), [0, 0, 255, 255]);
        assert_eq!(image.color(1, 0), [255, 0, 0, 255]);
        assert_eq!(image.color(9, 0), [0, 0, 255, 255]);

        let grey = read(&build(
            4,
            1,
            2,
            0,
            &[(b"tRNS", &[0, 1])],
            &[0, 0b00_01_10_11],
        ))
        .unwrap();
        assert_eq!(
            grey.colors(),
            [
                [0, 0, 0, 255],
                [85, 85, 85, 0],
                [170, 170, 170, 255],
                [255; 4]
            ]
        );
        let grey_alpha = read(&build(1, 1, 8, 4, &[], &[0, 9, 7])).unwrap();
        assert_eq!(grey_alpha.colors(), [[9, 9, 9, 7]]);
        let key: Extra = (b"tRNS", &[0, 1, 0, 2, 0, 3]);
        let rgb = read(&build(2, 1, 8, 2, &[key], &[0, 1, 2, 3, 4, 5, 6])).unwrap();
        assert_eq!(rgb.colors(), [[1, 2, 3, 0], [4, 5, 6, 255]]);
    }

    #[test]
    fn undoes_every_filter() {
        // Five grey rows of the same picture, one per filter: 10 20 30.
        let rows = [
            [0, 10, 20, 30],
            [1, 10, 10, 10],
            [2, 0, 0, 0],
            [3, 5, 5, 5],
            [4, 0, 0, 0],
        ];
        let image = read(&build(3, 5, 8, 0, &[], &rows.concat())).unwrap();
        let first: Vec<u8> = image.colors().iter().map(|c| c[0]).collect();
        assert_eq!(first, [10, 20, 30].repeat(5));
        assert!(read(&build(3, 1, 8, 0, &[], &[5, 1, 2, 3])).is_err());
    }

    #[test]
    fn a_png_cut_anywhere_is_refused() {
        let bytes = write(&picture()).unwrap();
        for end in 0..bytes.len() {
            assert!(read(&bytes[..end]).is_err(), "cut at {end}");
        }
        for at in 8..bytes.len() {
            let mut bad = bytes.clone();
            bad[at] ^= 1;
            assert!(read(&bad).is_err(), "changed byte {at}");
        }
    }

    #[test]
    fn a_huge_claimed_size_is_refused() {
        for (width, height) in [
            (u32::MAX, u32::MAX),
            (1 << 31, 1),
            (16_385, 1),
            (4096, 4096),
            (0, 5),
        ] {
            let bytes = build(width, height, 8, 2, &[], &[0]);
            assert!(read(&bytes).is_err(), "{width} by {height}");
        }
    }

    #[test]
    fn data_must_match_the_stated_size() {
        assert!(read(&build(2, 2, 8, 0, &[], &[0, 1, 2])).is_err());
        let problem = read(&build(2, 1, 8, 0, &[], &[0; 4000])).unwrap_err();
        assert_eq!(problem, TOO_LONG);
        // A pixel without a colour, and a palette that is missing.
        let one: Extra = (b"PLTE", &[1, 2, 3]);
        assert!(read(&build(1, 1, 8, 3, &[one], &[0, 1])).is_err());
        assert!(read(&build(1, 1, 8, 3, &[], &[0, 0])).is_err());
        let problem = read(&build(1, 1, 16, 2, &[], &[0; 7])).unwrap_err();
        assert!(problem.contains("not 16"), "{problem}");
    }

    #[test]
    fn reads_blocks_with_their_own_codes() {
        // Made by zlib from the 400 numbers in `want` below.
        const PACKED: &str = "78dacd8fc96d05300844c16c06b3f4df6df8510e512ac809a159340f901d9c117eaea8b7b4bf784d7309586ef9a9e9b1244cafc677e0559684ce24a07710094719e5eaa49022a6c92eb4f9389b43b20ba1cc2a8fcacdd6f70467f0f7ffd103ae7dfc7982617b9d534d2441d7974956c1db1bed0839a3213be5c179d8ab6fce766a1daf2b9bbf43bd28df482a7f50e13fa27f01a7da0b0c";
        let packed: Vec<u8> = (0..PACKED.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&PACKED[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(packed[2] >> 1 & 3, 2, "this block brings its own codes");
        let want: Vec<u8> = (0..400u32).map(|i| (i * i % 251 % 16) as u8).collect();
        assert_eq!(unzip(&packed, 400).unwrap(), want);
        assert_eq!(unzip(&packed, 399).unwrap_err(), TOO_LONG);
        for end in 0..packed.len() {
            assert!(unzip(&packed[..end], 400).is_err(), "cut at {end}");
        }
    }

    #[test]
    fn packing_handles_long_runs_and_every_byte() {
        for data in [
            vec![],
            vec![7],
            vec![0; 100_000],
            (0..=255).collect::<Vec<u8>>().repeat(300),
            (0..70_000u32)
                .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect(),
        ] {
            let packed = zip(&data);
            assert_eq!(unzip(&packed, data.len()).unwrap(), data);
            if data.len() > 75_000 {
                assert!(packed.len() < data.len() / 50);
            }
        }
    }
}
