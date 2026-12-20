//! 100% offline, zero-dependency ISO/IEC 18004 QR Code (Byte mode, EC Level L, Versions 1..=20)
//! rendered as a strict-CSP-safe inline SVG string.

const MAX_VERSION: usize = 20;

// Level L parameters per version (1..=20):
// (total_codewords, ec_per_block, group1_blocks, group1_data_cw, group2_blocks, group2_data_cw)
const VERSION_PARAMS_L: [(usize, usize, usize, usize, usize, usize); MAX_VERSION] = [
    (26, 7, 1, 19, 0, 0),      // v1
    (44, 10, 1, 34, 0, 0),     // v2
    (70, 15, 1, 55, 0, 0),     // v3
    (100, 20, 1, 80, 0, 0),    // v4
    (134, 26, 1, 108, 0, 0),   // v5
    (172, 18, 2, 68, 0, 0),    // v6
    (196, 20, 2, 78, 0, 0),    // v7
    (242, 24, 2, 97, 0, 0),    // v8
    (292, 30, 2, 116, 0, 0),   // v9
    (346, 18, 2, 68, 2, 69),   // v10
    (404, 20, 4, 81, 0, 0),    // v11
    (466, 24, 2, 92, 2, 93),   // v12
    (532, 26, 4, 107, 0, 0),   // v13
    (581, 30, 3, 115, 1, 116), // v14
    (655, 22, 5, 87, 1, 88),   // v15
    (733, 24, 5, 98, 1, 99),   // v16
    (815, 28, 1, 107, 5, 108), // v17
    (901, 30, 5, 120, 1, 121), // v18
    (991, 28, 3, 113, 4, 114), // v19
    (1085, 28, 3, 107, 5, 108),// v20
];

fn alignment_centers(version: usize) -> &'static [usize] {
    match version {
        1 => &[],
        2 => &[6, 18],
        3 => &[6, 22],
        4 => &[6, 26],
        5 => &[6, 30],
        6 => &[6, 34],
        7 => &[6, 22, 38],
        8 => &[6, 24, 42],
        9 => &[6, 26, 46],
        10 => &[6, 28, 50],
        11 => &[6, 30, 54],
        12 => &[6, 32, 58],
        13 => &[6, 34, 62],
        14 => &[6, 26, 46, 66],
        15 => &[6, 26, 48, 70],
        16 => &[6, 26, 50, 74],
        17 => &[6, 30, 54, 78],
        18 => &[6, 30, 56, 82],
        19 => &[6, 30, 58, 86],
        20 => &[6, 34, 62, 90],
        _ => &[],
    }
}

fn gf_mul(mut x: u8, mut y: u8) -> u8 {
    let mut z: u8 = 0;
    for _ in 0..8 {
        if (y & 1) != 0 {
            z ^= x;
        }
        let hi = (x & 0x80) != 0;
        x <<= 1;
        if hi {
            x ^= 0x1d;
        }
        y >>= 1;
    }
    z
}

fn rs_generator(degree: usize) -> Vec<u8> {
    let mut poly = vec![0u8; degree];
    poly[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            poly[j] = gf_mul(poly[j], root);
            if j + 1 < degree {
                poly[j] ^= poly[j + 1];
            }
        }
        root = gf_mul(root, 0x02);
    }
    poly
}

fn rs_remainder(data: &[u8], gen: &[u8]) -> Vec<u8> {
    let mut rem = vec![0u8; gen.len()];
    for &b in data {
        let factor = b ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for (r, &g) in rem.iter_mut().zip(gen.iter()) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

fn pick_version(payload_len: usize) -> Result<usize, String> {
    for (idx, &(_, _, g1b, g1d, g2b, g2d)) in VERSION_PARAMS_L.iter().enumerate() {
        let ver = idx + 1;
        let data_cw = g1b * g1d + g2b * g2d;
        let count_bits = if ver <= 9 { 8 } else { 16 };
        let needed_bits = 4 + count_bits + payload_len * 8;
        if needed_bits <= data_cw * 8 {
            return Ok(ver);
        }
    }
    Err("QR payload exceeds Version 20-L capacity".into())
}

fn encode_data_codewords(payload: &[u8], version: usize) -> Vec<u8> {
    let (_, _, g1b, g1d, g2b, g2d) = VERSION_PARAMS_L[version - 1];
    let total_data_cw = g1b * g1d + g2b * g2d;
    let total_data_bits = total_data_cw * 8;

    let mut bits: Vec<bool> = Vec::with_capacity(total_data_bits);
    let push_bits = |bits: &mut Vec<bool>, val: usize, len: usize| {
        for i in (0..len).rev() {
            bits.push(((val >> i) & 1) != 0);
        }
    };

    // Byte mode indicator = 0100
    push_bits(&mut bits, 0b0100, 4);
    let count_bits = if version <= 9 { 8 } else { 16 };
    push_bits(&mut bits, payload.len(), count_bits);
    for &b in payload {
        push_bits(&mut bits, b as usize, 8);
    }

    // Terminator (up to 4 zero bits)
    let term = (total_data_bits - bits.len()).min(4);
    push_bits(&mut bits, 0, term);

    // Pad to byte boundary
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }

    let mut out = Vec::with_capacity(total_data_cw);
    for chunk in bits.as_chunks::<8>().0 {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | u8::from(bit);
        }
        out.push(byte);
    }

    let pad_bytes = [0xec_u8, 0x11_u8];
    let mut pad_idx = 0;
    while out.len() < total_data_cw {
        out.push(pad_bytes[pad_idx & 1]);
        pad_idx += 1;
    }
    out
}

fn interleave_with_ec(data: &[u8], version: usize) -> Vec<u8> {
    let (_, ec_len, g1b, g1d, g2b, g2d) = VERSION_PARAMS_L[version - 1];
    let gen = rs_generator(ec_len);
    let mut data_blocks: Vec<Vec<u8>> = Vec::with_capacity(g1b + g2b);
    let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(g1b + g2b);

    let mut offset = 0;
    for _ in 0..g1b {
        let blk = data[offset..offset + g1d].to_vec();
        offset += g1d;
        ec_blocks.push(rs_remainder(&blk, &gen));
        data_blocks.push(blk);
    }
    for _ in 0..g2b {
        let blk = data[offset..offset + g2d].to_vec();
        offset += g2d;
        ec_blocks.push(rs_remainder(&blk, &gen));
        data_blocks.push(blk);
    }

    let max_data_len = g1d.max(g2d);
    let mut out = Vec::with_capacity(data.len() + (g1b + g2b) * ec_len);
    for i in 0..max_data_len {
        for blk in &data_blocks {
            if i < blk.len() {
                out.push(blk[i]);
            }
        }
    }
    for i in 0..ec_len {
        for ec in &ec_blocks {
            out.push(ec[i]);
        }
    }
    out
}

struct QrMatrix {
    size: usize,
    modules: Vec<bool>,
    is_func: Vec<bool>,
}

impl QrMatrix {
    fn new(version: usize) -> Self {
        let size = version * 4 + 17;
        Self {
            size,
            modules: vec![false; size * size],
            is_func: vec![false; size * size],
        }
    }

    fn set_func(&mut self, x: usize, y: usize, dark: bool) {
        let idx = y * self.size + x;
        self.modules[idx] = dark;
        self.is_func[idx] = true;
    }

    fn draw_finder(&mut self, cx: usize, cy: usize) {
        for dy in -4_isize..=4 {
            for dx in -4_isize..=4 {
                let x = cx as isize + dx;
                let y = cy as isize + dy;
                if x >= 0 && x < self.size as isize && y >= 0 && y < self.size as isize {
                    let dist = dx.abs().max(dy.abs());
                    let dark = dist != 2 && dist != 4;
                    self.set_func(x as usize, y as usize, dark);
                }
            }
        }
    }

    fn draw_alignment(&mut self, cx: usize, cy: usize) {
        for dy in -2_isize..=2 {
            for dx in -2_isize..=2 {
                let dist = dx.abs().max(dy.abs());
                let dark = dist != 1;
                self.set_func((cx as isize + dx) as usize, (cy as isize + dy) as usize, dark);
            }
        }
    }

    fn draw_function_patterns(&mut self, version: usize) {
        // Timing patterns
        for i in 0..self.size {
            self.set_func(6, i, i % 2 == 0);
            self.set_func(i, 6, i % 2 == 0);
        }
        // Finder patterns
        self.draw_finder(3, 3);
        self.draw_finder(self.size - 4, 3);
        self.draw_finder(3, self.size - 4);

        // Alignment patterns
        let centers = alignment_centers(version);
        for &cy in centers {
            for &cx in centers {
                let overlaps_finder = (cx == 6 && cy == 6)
                    || (cx == 6 && cy == self.size - 7)
                    || (cx == self.size - 7 && cy == 6);
                if !overlaps_finder {
                    self.draw_alignment(cx, cy);
                }
            }
        }

        // Format info placeholders + dark module
        for i in 0..=8 {
            if i != 6 {
                self.set_func(8, i, false);
                self.set_func(i, 8, false);
            }
        }
        for i in 0..8 {
            self.set_func(self.size - 1 - i, 8, false);
        }
        for i in 0..7 {
            self.set_func(8, self.size - 1 - i, false);
        }
        self.set_func(8, self.size - 8, true);

        // Version info (versions >= 7)
        if version >= 7 {
            let mut rem = version as u32;
            for _ in 0..12 {
                rem = (rem << 1) ^ ((rem >> 11) * 0x1f25);
            }
            let bits = ((version as u32) << 12) | rem;
            for i in 0..18 {
                let dark = ((bits >> i) & 1) != 0;
                let a = self.size - 11 + (i % 3);
                let b = i / 3;
                self.set_func(a, b, dark);
                self.set_func(b, a, dark);
            }
        }
    }

    fn draw_codewords(&mut self, codewords: &[u8]) {
        let mut bit_idx = 0usize;
        let total_bits = codewords.len() * 8;
        let mut right = self.size as isize - 1;
        let mut upward = true;

        while right >= 1 {
            if right == 6 {
                right -= 1;
            }
            for step in 0..self.size {
                let y = if upward { self.size - 1 - step } else { step };
                for dx in 0..2 {
                    let x = (right - dx) as usize;
                    let idx = y * self.size + x;
                    if !self.is_func[idx] {
                        let dark = if bit_idx < total_bits {
                            let b = codewords[bit_idx >> 3];
                            ((b >> (7 - (bit_idx & 7))) & 1) != 0
                        } else {
                            false
                        };
                        self.modules[idx] = dark;
                        bit_idx += 1;
                    }
                }
            }
            right -= 2;
            upward = !upward;
        }
    }

    fn apply_mask(&mut self, mask: u8) {
        for y in 0..self.size {
            for x in 0..self.size {
                let idx = y * self.size + x;
                if self.is_func[idx] {
                    continue;
                }
                let invert = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    _ => false,
                };
                if invert {
                    self.modules[idx] = !self.modules[idx];
                }
            }
        }
    }

    fn draw_format_bits(&mut self, mask: u8) {
        // Error correction level L = 01
        let data = ((0b01_u32) << 3) | u32::from(mask & 7);
        let mut rem = data;
        for _ in 0..10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
        }
        let bits = ((data << 10) | rem) ^ 0x5412;

        for i in 0..6 {
            self.set_func(8, i, ((bits >> i) & 1) != 0);
        }
        self.set_func(8, 7, ((bits >> 6) & 1) != 0);
        self.set_func(8, 8, ((bits >> 7) & 1) != 0);
        self.set_func(7, 8, ((bits >> 8) & 1) != 0);
        for i in 9..15 {
            self.set_func(14 - i, 8, ((bits >> i) & 1) != 0);
        }

        for i in 0..8 {
            self.set_func(self.size - 1 - i, 8, ((bits >> i) & 1) != 0);
        }
        for i in 8..15 {
            self.set_func(8, self.size - 15 + i, ((bits >> i) & 1) != 0);
        }
        self.set_func(8, self.size - 8, true);
    }

    fn to_svg(&self, quiet_zone: usize) -> String {
        let dim = self.size + quiet_zone * 2;
        let mut path = String::with_capacity(self.size * self.size * 3);
        for y in 0..self.size {
            let mut x = 0;
            while x < self.size {
                if self.modules[y * self.size + x] {
                    let start = x;
                    while x < self.size && self.modules[y * self.size + x] {
                        x += 1;
                    }
                    let run = x - start;
                    use std::fmt::Write;
                    let _ = write!(
                        path,
                        "M{},{}h{}v1h-{}z",
                        start + quiet_zone,
                        y + quiet_zone,
                        run,
                        run
                    );
                } else {
                    x += 1;
                }
            }
        }
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {dim} {dim}" shape-rendering="crispEdges" role="img" aria-label="Phone pairing QR code"><rect width="{dim}" height="{dim}" rx="3" fill="#ffffff"/><path fill="#0b0e16" d="{path}"/></svg>"##
        )
    }
}

/// Encodes UTF-8 bytes into an offline, self-contained SVG QR code.
pub fn render_svg(payload: &str) -> Result<String, String> {
    let bytes = payload.as_bytes();
    let version = pick_version(bytes.len())?;
    let data_cw = encode_data_codewords(bytes, version);
    let full_cw = interleave_with_ec(&data_cw, version);

    let mut matrix = QrMatrix::new(version);
    matrix.draw_function_patterns(version);
    matrix.draw_codewords(&full_cw);
    matrix.apply_mask(0);
    matrix.draw_format_bits(0);
    Ok(matrix.to_svg(3))
}
