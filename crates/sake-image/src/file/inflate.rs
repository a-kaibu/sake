//! zlib の流れ (RFC 1950) と圧縮 (RFC 1951) を解く。
//!
//! 壊れた流れをどこまで解くかは、Windows の PNG の読み手が使う zlib の inflate の順と同じにする: 頼まれたバイトを出し切った後も、
//! 次のバイトを出す手前までは読み進めて誤りを見つける。

/// 流れの終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// 終わりの印と検査の数まで読んだ。
    Whole,
    /// 頼まれた数のバイトを出して、まだ続く。
    More,
    /// 途中でデータが無くなった。
    Cut,
    /// 流れの決まりに合わない。誤りを見つけるまでに読んだ、データのバイト数を持つ。
    Bad(usize),
}

/// 解いた流れ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Flow {
    /// 中身。
    pub(super) data: Vec<u8>,
    /// データの切れ目ごとの、そこまでのデータだけで出せる中身のバイト数。通り過ぎた切れ目の分だけ並ぶ。
    pub(super) seams: Vec<usize>,
    /// 終わり方。
    pub(super) end: End,
}

/// 途中で止まる訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// 頼まれた数を出し終えた。
    More,
    /// データが足りない。
    Cut,
    /// 決まりに合わない。
    Bad,
}

/// 下のビットから読む読み手。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bits<'a> {
    data: &'a [u8],
    /// 次に読むバイト。
    at: usize,
    /// 読み込んだが使っていないビット (下から)。
    held: u32,
    /// `held` のビットの数。
    count: u32,
}

impl<'a> Bits<'a> {
    /// 先頭から読む。
    ///
    /// # 契約
    /// - 後: 何も読んでいない読み手 @kani(bits_are_read_from_the_lowest)
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) const fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, at: 0, held: 0, count: 0 }
    }

    /// 16 ビット以上を手元に持つまで読み込む。データが尽きれば、あるだけ。
    ///
    /// # 契約
    /// - 後: 手元のビットは 16 以上か、データの残り全て @kani(bits_are_read_from_the_lowest)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    fn fill(&mut self) {
        while self.count < 16 {
            let Some(&byte) = self.data.get(self.at) else { return };
            self.held |= u32::from(byte).wrapping_shl(self.count);
            self.count = self.count.wrapping_add(8);
            self.at = self.at.wrapping_add(1);
        }
    }

    /// 手元の下の `bits` ビットを捨てる。
    ///
    /// # 契約
    /// - 拒む: 手元のビットが足りなければ `Cut` @kani(bits_are_read_from_the_lowest)
    /// - 後: `bits` だけ進んだ位置 @kani(bits_are_read_from_the_lowest)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Stop>)]
    fn skip(&mut self, bits: u32) -> Result<(), Stop> {
        self.count = self.count.checked_sub(bits).ok_or(Stop::Cut)?;
        self.held = self.held.wrapping_shr(bits);
        Ok(())
    }

    /// 16 ビットまでの数を読む。
    ///
    /// # 契約
    /// - 拒む: データが足りなければ `Cut` @kani(bits_are_read_from_the_lowest)
    /// - 後: 先に来たビットを下にした値 @kani(bits_are_read_from_the_lowest)
    /// - 変える: self
    /// - 失敗: 変えうる self — 手元に読み込んだ後で止まる
    ///
    /// 篩型で絞らない: 数は呼ぶ側の表の値
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u16, Stop>)]
    pub(super) fn take(&mut self, bits: u32) -> Result<u16, Stop> {
        self.fill();
        let [low, high, _, _] = (self.held & 1_u32.wrapping_shl(bits).wrapping_sub(1)).to_le_bytes();
        self.skip(bits)?;
        Ok(u16::from_le_bytes([low, high]))
    }

    /// バイトの境まで進む。
    ///
    /// # 契約
    /// - 後: 手元のビットは 8 の倍数 @test(streams_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    const fn align(&mut self) {
        let odd = self.count & 7;
        self.held = self.held.wrapping_shr(odd);
        self.count = self.count.wrapping_sub(odd);
    }

    /// 使ったビットのあるバイトの数。
    ///
    /// # 契約
    /// - 後: 手元の使っていない丸ごとのバイトを除いた、読んだバイト数 @test(broken_streams_tell_where_they_break)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn used(&self) -> usize {
        let mut used = self.at;
        for _ in 0..self.count.wrapping_shr(3) {
            used = used.saturating_sub(1);
        }
        used
    }
}

/// 一度に引く符号のビット数。
const FAST: u32 = 10;

/// 前置符号の表。
#[derive(Clone, Debug)]
struct Codes {
    /// 下の [`FAST`] ビットで引く、記号と長さ。長さ 0 は、長い符号か無い符号。
    fast: Vec<(u16, u8)>,
    /// 長さごとの符号の数。
    counts: [u16; 16],
    /// 符号の順の記号。
    symbols: Vec<u16>,
}

impl Codes {
    /// 記号ごとの長さから作る。`sparse` なら、長さ 1 の符号が一つだけの表を許す。
    ///
    /// # 契約
    /// - 拒む: 符号が余るか足りなければ `Bad` @test(broken_streams_tell_where_they_break)
    /// - 後: 短い符号から、同じ長さは記号の順に割り当てた表 @test(streams_match_the_reference)
    ///
    /// 篩型で絞らない: 長さはどの並びでも (拒む)
    #[flux_rs::spec(fn(&[u8], bool) -> Result<Self, Stop>)]
    fn new(lengths: &[u8], sparse: bool) -> Result<Codes, Stop> {
        let mut counts = [0_u16; 16];
        for &length in lengths {
            let count = counts.get_mut(usize::from(length)).ok_or(Stop::Bad)?;
            *count = count.wrapping_add(1);
        }
        let mut symbols = Vec::new();
        let mut fast = vec![(0, 0); 1 << FAST];
        let mut left = 1_i32;
        let mut code = 0_u32;
        let mut longest = 0;
        for length in 1..16_u8 {
            let count = counts.get(usize::from(length)).copied().unwrap_or(0);
            left = left.wrapping_mul(2).wrapping_sub(i32::from(count));
            if left < 0 {
                return Err(Stop::Bad);
            }
            if count > 0 {
                longest = length;
            }
            code = code.wrapping_mul(2);
            for (symbol, _) in (0_u16..).zip(lengths).filter(|&(_, &given)| given == length) {
                symbols.push(symbol);
                if u32::from(length) <= FAST {
                    // 符号は上のビットから来るので、逆に並べた値の位置から長さの幅ごとに同じ記号を置く。
                    let first = code.reverse_bits().wrapping_shr(32_u32.wrapping_sub(u32::from(length)));
                    let step = 1_usize.wrapping_shl(u32::from(length));
                    for slot in fast.iter_mut().skip(usize::try_from(first).map_err(|_| Stop::Bad)?).step_by(step) {
                        *slot = (symbol, length);
                    }
                }
                code = code.wrapping_add(1);
            }
        }
        if left > 0 && !(sparse && longest <= 1) {
            return Err(Stop::Bad);
        }
        Ok(Codes { fast, counts, symbols })
    }

    /// 一つの記号を読む。
    ///
    /// # 契約
    /// - 拒む: データが足りなければ `Cut`、無い符号なら `Bad` @test(broken_streams_tell_where_they_break)
    /// - 後: 記号と、その符号だけ進んだ読み手 @test(streams_match_the_reference)
    /// - 変える: bits
    /// - 失敗: 変えうる bits — 手元に読み込んだ後で止まる
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&Self, &mut Bits) -> Result<u16, Stop>)]
    fn read(&self, bits: &mut Bits<'_>) -> Result<u16, Stop> {
        bits.fill();
        let [low, high, _, _] = (bits.held & 0x3ff).to_le_bytes();
        let (symbol, length) = self.fast.get(usize::from(u16::from_le_bytes([low, high]))).copied().ok_or(Stop::Bad)?;
        if length > 0 {
            bits.skip(u32::from(length))?;
            return Ok(symbol);
        }
        let (mut code, mut first, mut index) = (0_u16, 0_u16, 0_u16);
        let mut rest = bits.held;
        for (length, &count) in (1_u32..).zip(self.counts.iter().skip(1)) {
            if bits.count < length {
                return Err(Stop::Cut);
            }
            code |= u16::from(rest & 1 == 1);
            rest = rest.wrapping_shr(1);
            if let Some(place) = code.checked_sub(first)
                && place < count
            {
                bits.skip(length)?;
                return self.symbols.get(usize::from(index.wrapping_add(place))).copied().ok_or(Stop::Bad);
            }
            index = index.wrapping_add(count);
            first = first.wrapping_add(count).wrapping_mul(2);
            code = code.wrapping_mul(2);
        }
        Err(Stop::Bad)
    }
}

/// 記号 257 からの長さの、始まりと足すビットの数。
const LENGTHS: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2),
    (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
];
/// 距離の記号の、始まりと足すビットの数。
const DISTANCES: [(u16, u8); 30] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6),
    (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12),
    (12289, 12), (16385, 13), (24577, 13),
];
/// 符号の長さの符号の長さが並ぶ順。
const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// 解いている流れ。
struct Inflater<'a> {
    bits: Bits<'a>,
    out: Vec<u8>,
    /// 出すバイトの数の上限。
    want: usize,
    /// まだ通り過ぎていない切れ目。
    ahead: std::slice::Iter<'a, usize>,
    /// 通り過ぎた切れ目までに出したバイト数。
    seams: Vec<usize>,
}

/// 流れを解く。`want` バイトを出したら、次のバイトを出す手前で止まる。`seams` は、小さい順のデータの切れ目。
///
/// # 契約
/// - 後: `want` バイトまでの中身と、切れ目ごとの出せたバイト数と、終わり方 @test(streams_match_the_reference) @test(broken_streams_tell_where_they_break)
///
/// 篩型で絞らない: データはどのバイト列でも
#[flux_rs::spec(fn(&[u8], &[usize], usize) -> Flow)]
pub(super) fn inflate(data: &[u8], seams: &[usize], want: usize) -> Flow {
    let mut inflater = Inflater { bits: Bits::new(data), out: Vec::new(), want, ahead: seams.iter(), seams: Vec::new() };
    let end = match inflater.stream() {
        Ok(()) => End::Whole,
        Err(Stop::More) => End::More,
        Err(Stop::Cut) => End::Cut,
        Err(Stop::Bad) => {
            inflater.pass();
            End::Bad(inflater.bits.used())
        }
    };
    Flow { data: inflater.out, seams: inflater.seams, end }
}

/// Adler-32 の検査の数。
///
/// # 契約
/// - 後: RFC 1950 の二つの和 @test(streams_match_the_reference)
///
/// 篩型で絞らない: データはどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> u32)]
pub(super) fn adler(data: &[u8]) -> u32 {
    let (mut low, mut high) = (1_u32, 0_u32);
    // 5552 は、二つの和が 32 ビットに収まる最大のバイト数。
    for part in data.chunks(5552) {
        for &byte in part {
            low = low.wrapping_add(u32::from(byte));
            high = high.wrapping_add(low);
        }
        low %= 65521;
        high %= 65521;
    }
    high.wrapping_shl(16) | low
}

impl Inflater<'_> {
    /// 見出しから検査の数まで。
    ///
    /// # 契約
    /// - 拒む: 決まりに合わなければ `Bad`、データが足りなければ `Cut`、頼まれた数を超えるなら `More` @test(broken_streams_tell_where_they_break)
    /// - 後: 中身を全て出した @test(streams_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — そこまでの中身を出した後で止まる
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn stream(&mut self) -> Result<(), Stop> {
        let head = self.bits.take(16)?;
        let [method, flags] = head.to_le_bytes();
        // 窓の大きさ (上の 4 ビット) は 7 までで、値は使わない。前もって渡す辞書は無い。
        if u16::from_be_bytes([method, flags]) % 31 != 0 || method & 15 != 8 || method >> 4 > 7 || flags & 0x20 != 0 {
            return Err(Stop::Bad);
        }
        loop {
            let last = self.bits.take(1)? == 1;
            match self.bits.take(2)? {
                0 => self.stored()?,
                1 => {
                    let (literals, distances) = fixed()?;
                    self.coded(&literals, &distances)?;
                }
                2 => {
                    let (literals, distances) = self.tables()?;
                    self.coded(&literals, &distances)?;
                }
                _ => return Err(Stop::Bad),
            }
            if last {
                break;
            }
        }
        self.bits.align();
        let sum = [self.bits.take(16)?, self.bits.take(16)?];
        let [[a, b], [c, d]] = sum.map(u16::to_le_bytes);
        if u32::from_be_bytes([a, b, c, d]) == adler(&self.out) { Ok(()) } else { Err(Stop::Bad) }
    }

    /// 1 バイトを出す。
    ///
    /// # 契約
    /// - 拒む: 頼まれた数を出し終えていれば `More` @test(streams_match_the_reference)
    /// - 後: 中身に 1 バイトを足した @test(streams_match_the_reference)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: バイトはどの値でも
    #[flux_rs::spec(fn(&mut Self, u8) -> Result<(), Stop>)]
    fn push(&mut self, byte: u8) -> Result<(), Stop> {
        if self.out.len() >= self.want {
            return Err(Stop::More);
        }
        self.pass();
        self.out.push(byte);
        Ok(())
    }

    /// 読んだデータが通り過ぎた切れ目に、これまでに出したバイト数を書く。
    ///
    /// # 契約
    /// - 後: 読んだ所より前の切れ目は全て書いてある @test(broken_streams_tell_where_they_break)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ目はどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    fn pass(&mut self) {
        let used = self.bits.used();
        while self.ahead.as_slice().first().is_some_and(|&seam| seam < used) {
            self.ahead.next();
            self.seams.push(self.out.len());
        }
    }

    /// 圧縮していない区画。
    ///
    /// # 契約
    /// - 拒む: 長さとその補数が合わなければ `Bad`、データが足りなければ `Cut`、頼まれた数を超えるなら `More` @test(broken_streams_tell_where_they_break)
    /// - 後: 区画のバイトを出した @test(streams_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — そこまでの中身を出した後で止まる
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn stored(&mut self) -> Result<(), Stop> {
        self.bits.align();
        let length = self.bits.take(16)?;
        if self.bits.take(16)? != !length {
            return Err(Stop::Bad);
        }
        for _ in 0..length {
            if self.out.len() >= self.want {
                return Err(Stop::More);
            }
            let [byte, _] = self.bits.take(8)?.to_le_bytes();
            self.push(byte)?;
        }
        Ok(())
    }

    /// 符号の表を読む。
    ///
    /// # 契約
    /// - 拒む: 決まりに合わない表は `Bad`、データが足りなければ `Cut` @test(broken_streams_tell_where_they_break)
    /// - 後: 文字と長さの表と、距離の表 @test(streams_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Codes, Codes), Stop>)]
    fn tables(&mut self) -> Result<(Codes, Codes), Stop> {
        let literals = self.bits.take(5)?.wrapping_add(257);
        let distances = self.bits.take(5)?.wrapping_add(1);
        let given = self.bits.take(4)?.wrapping_add(4);
        if literals > 286 || distances > 30 {
            return Err(Stop::Bad);
        }
        let mut lengths = [0_u8; 19];
        for &place in ORDER.iter().take(usize::from(given)) {
            let [length, _] = self.bits.take(3)?.to_le_bytes();
            *lengths.get_mut(usize::from(place)).ok_or(Stop::Bad)? = length;
        }
        let codes = Codes::new(&lengths, false)?;
        let whole = usize::from(literals.wrapping_add(distances));
        let mut lengths: Vec<u8> = Vec::with_capacity(whole);
        while lengths.len() < whole {
            let [symbol, _] = codes.read(&mut self.bits)?.to_le_bytes();
            let (length, extra, least) = match symbol {
                16 => (None, 2, 3_u16),
                17 => (Some(0), 3, 3),
                18 => (Some(0), 7, 11),
                length => {
                    lengths.push(length);
                    continue;
                }
            };
            let count = self.bits.take(extra)?.wrapping_add(least);
            let length = length.or_else(|| lengths.last().copied()).ok_or(Stop::Bad)?;
            lengths.resize(lengths.len().wrapping_add(usize::from(count)), length);
        }
        if lengths.len() > whole || lengths.get(256).is_none_or(|&length| length == 0) {
            return Err(Stop::Bad);
        }
        let (first, second) = lengths.split_at_checked(usize::from(literals)).ok_or(Stop::Bad)?;
        Ok((Codes::new(first, true)?, Codes::new(second, true)?))
    }

    /// 符号の並ぶ区画。
    ///
    /// # 契約
    /// - 拒む: 無い記号と、出した分より遠い距離は `Bad`、データが足りなければ `Cut`、頼まれた数を超えるなら `More` @test(broken_streams_tell_where_they_break)
    /// - 後: 区画の終わりの記号までを出した @test(streams_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — そこまでの中身を出した後で止まる
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &Codes, &Codes) -> Result<(), Stop>)]
    fn coded(&mut self, literals: &Codes, distances: &Codes) -> Result<(), Stop> {
        loop {
            let symbol = literals.read(&mut self.bits)?;
            let Some(place) = symbol.checked_sub(256) else {
                let [byte, _] = symbol.to_le_bytes();
                self.push(byte)?;
                continue;
            };
            let Some(place) = place.checked_sub(1) else { return Ok(()) };
            let &(least, extra) = LENGTHS.get(usize::from(place)).ok_or(Stop::Bad)?;
            let length = least.wrapping_add(self.bits.take(u32::from(extra))?);
            let &(least, extra) = DISTANCES.get(usize::from(distances.read(&mut self.bits)?)).ok_or(Stop::Bad)?;
            let distance = least.wrapping_add(self.bits.take(u32::from(extra))?);
            let from = self.out.len().checked_sub(usize::from(distance)).ok_or(Stop::Bad)?;
            for at in (from..).take(usize::from(length)) {
                let byte = self.out.get(at).copied().ok_or(Stop::Bad)?;
                self.push(byte)?;
            }
        }
    }
}

/// 決まった符号の表。
///
/// # 契約
/// - 拒む: なし (表は決まっている)
/// - 後: RFC 1951 の 3.2.6 の表。記号 286・287 と距離 30・31 は符号だけがある @test(streams_match_the_reference)
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn() -> Result<(Codes, Codes), Stop>)]
fn fixed() -> Result<(Codes, Codes), Stop> {
    let mut lengths = vec![8_u8; 144];
    lengths.resize(256, 9);
    lengths.resize(280, 7);
    lengths.resize(288, 8);
    Ok((Codes::new(&lengths, false)?, Codes::new(&[5; 32], false)?))
}
