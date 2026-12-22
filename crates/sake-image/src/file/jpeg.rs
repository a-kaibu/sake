//! JPEG。
//!
//! Windows の読み手は libjpeg-turbo と同じ答えを出す。壊れたファイルの読み進め方、算術符号、段階の途中で終わる絵の見込みも同じにする。

mod arithmetic;
mod blocks;
mod huffman;
mod samples;
mod source;

use self::arithmetic::Arithmetic;
use self::blocks::Quants;
use self::huffman::{Huffman, Table};
use self::samples::{Extent, Plane};
use self::source::Source;
use super::{Fault, Picture, Rows, Unread};
use crate::{Format, Size};

/// 名乗り。
pub(super) const SIGNATURE: &[u8] = &[0xff, 0xd8];
/// 一辺の上限。
const LARGEST: u16 = 65_500;
/// 一つの単位の区画の数の上限。
const UNIT: usize = 10;
/// 部品の標本の総数の上限。これを超える絵は、Windows の 32 ビットの番地に収まらない。
const ROOM: u64 = 1 << 30;

/// 8x8 の係数 (行の順)。
type Block = [i16; 64];

/// ジグザグの番目ごとの、行の順の位置。63 を越える番目は終わりの係数。
const ORDER: [usize; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
];

/// 見出しに表が無いときの、直流と交流の表 (JPEG の規格の K.3 の例)。0 番は明るさ、1 番は色の差。
const LEVELS: [([u8; 16], &[u8]); 2] = [
    (
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        &[
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
        ],
    ),
    (
        [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
        &[
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
        ],
    ),
];
const WAVES: [([u8; 16], &[u8]); 2] = [
    (
        [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
        &[
            1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50,
            129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114, 130, 9, 10, 22,
            23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69,
            70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105,
            106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148,
            149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182,
            183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216,
            217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248,
            249, 250,
        ],
    ),
    (
        [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
        &[
            0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129,
            8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52,
            225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68,
            69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104,
            105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146,
            147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180,
            181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214,
            215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248,
            249, 250,
        ],
    ),
];

/// ジグザグの `at` 番目の係数。
///
/// # 契約
/// - 後: 区画の係数。番目が大きすぎれば 0 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 番目はどの値でも
#[flux_rs::spec(fn(&Block, usize) -> i32)]
fn at(block: &Block, at: usize) -> i32 {
    ORDER.get(at).and_then(|&at| block.get(at)).copied().map_or(0, i32::from)
}

/// ジグザグの `at` 番目の係数を `value` の下の 16 ビットにする。
///
/// # 契約
/// - 後: ほかの係数は前のまま @test(jpegs_match_the_reference)
/// - 変える: block
///
/// 篩型で絞らない: 番目はどの値でも (大きすぎれば何もしない)
#[flux_rs::spec(fn(&mut Block, usize, i32))]
fn put(block: &mut Block, at: usize, value: i32) {
    if let Some(slot) = ORDER.get(at).and_then(|&at| block.get_mut(at)) {
        let [low, high, _, _] = value.to_le_bytes();
        *slot = i16::from_le_bytes([low, high]);
    }
}

/// 走査が読む係数の範囲。`start` と `end` はジグザグの番目、`low` は届くビットより下のビットの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    /// 段階の無い絵の全ての係数。
    Whole,
    /// 係数の初めのビット。
    First { start: usize, end: usize, low: u32 },
    /// 係数の次の 1 ビット。
    More { start: usize, end: usize, low: u32 },
}

/// 画素の色の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Colors {
    Gray,
    Rgb,
    /// 明るさと色の差。
    Light,
    Cmyk,
    /// 明るさと色の差 (反転した三色) と黒。
    LightBlack,
}

/// 算術符号の条件。
#[derive(Clone, Copy, Debug)]
struct Conditions {
    /// 直流の表ごとの、小さい差と大きい差の境。
    dc: [(u8, u8); 16],
    /// 交流の表ごとの、低い係数の終わり。
    ac: [u8; 16],
}

/// 部品。
#[derive(Clone, Debug)]
struct Part {
    id: u8,
    across: usize,
    down: usize,
    quant: u8,
    /// 走査が選ぶ直流と交流の表。
    tables: (u8, u8),
    /// 初めて読む走査のときの量子化の表。
    quants: Option<Quants>,
    /// 絵の中の区画の横と縦の数。
    wide: usize,
    high: usize,
    /// 係数ごとの、届いていないビットの数。何も届いていなければ `None`。
    known: [Option<u32>; 64],
    /// 終わりの走査より前の、初めの 10 個の届いていないビットの数。
    before: [Option<u32>; 10],
}

/// 絵の見出し。
#[derive(Clone, Debug)]
struct Frame {
    width: u16,
    height: u16,
    precision: u8,
    progressive: bool,
    lossless: bool,
    arithmetic: bool,
    parts: Vec<Part>,
}

impl Frame {
    /// 部品の細かさの、横と縦の最大。
    ///
    /// # 契約
    /// - 後: 部品が無ければ 1 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 部品はどれでも
    #[flux_rs::spec(fn(&Self) -> (usize, usize))]
    fn finest(&self) -> (usize, usize) {
        (self.parts.iter().map(|part| part.across).max().unwrap_or(1), self.parts.iter().map(|part| part.down).max().unwrap_or(1))
    }
}

/// 走査の見出し。
#[derive(Clone, Debug)]
struct Scan {
    /// 部品の番目。
    parts: Vec<usize>,
    start: u8,
    end: u8,
    high: u8,
    low: u8,
}

/// 印を読み進めて止まる所。
enum Stop {
    Scan(Scan),
    End,
}

/// ファイルの見出しから集めたもの。
struct Reader<'a> {
    source: Source<'a>,
    frame: Option<Frame>,
    quants: [Option<Quants>; 4],
    levels: [Option<Table>; 4],
    waves: [Option<Table>; 4],
    conditions: Conditions,
    /// 区切りの単位の数。
    interval: u16,
    /// JFIF の解像度の単位と、横と縦の値。
    density: Option<(u8, u16, u16)>,
    /// Adobe の色の変え方。
    transform: Option<u8>,
    /// 走査の数。
    scans: u32,
}

/// 部品ごとの係数。一行は、単位の端まで入れた区画の数を持つ。
struct Grid {
    stride: usize,
    rows: Vec<Vec<Block>>,
}

/// JPEG を読む。
///
/// # 契約
/// - 拒む: 初めの走査までの見出しの誤りは `Empty`、番地に収まらない大きさは `Unmeasured` @test(broken_jpegs_answer_as_windows)
/// - 後: 走査の誤りは画素の答えの `Pixels` になる @test(jpegs_match_the_reference) @test(broken_jpegs_answer_as_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<Picture, Unread>)]
pub(super) fn read(data: &[u8]) -> Result<Picture, Unread> {
    let mut reader = Reader::new(data);
    let Ok(Stop::Scan(scan)) = reader.markers() else { return Err(Fault::Empty.into()) };
    let Some(frame) = reader.frame.take() else { return Err(Fault::Empty.into()) };
    let frame = laid(frame).ok_or(Fault::Empty)?;
    let size = Size { width: u32::from(frame.width), height: u32::from(frame.height) };
    let room = u64::from(size.width).saturating_mul(u64::from(size.height)).saturating_mul(u64::try_from(frame.parts.len()).unwrap_or(u64::MAX));
    if room > ROOM {
        return Err(Unread::Unmeasured);
    }
    let format = match frame.parts.len() {
        1 => Format::Gray8,
        4 => Format::Cmyk32,
        _ => Format::Bgr24,
    };
    let resolution = resolution(reader.density);
    let pixels = reader.pixels(frame, scan);
    Ok(Picture { size, format, resolution, palette: None, pixels })
}

/// JFIF の見出しの、1 インチの画素の数。
///
/// # 契約
/// - 後: 単位が無いか違えば 96、1 センチの数なら 2.54 倍 (単精度) @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(Option<(u8, u16, u16)>) -> [f64; 2])]
fn resolution(density: Option<(u8, u16, u16)>) -> [f64; 2] {
    match density {
        Some((1, x, y)) => [f64::from(x), f64::from(y)],
        Some((2, x, y)) => [x, y].map(|value| f64::from(f32::from(value) * 2.54)),
        Some(_) | None => [96.0; 2],
    }
}

/// 部品の区画の数を決める。
///
/// # 契約
/// - 拒む: 大きすぎる辺、8 と 12 と 16 でない精度、10 個を超える部品、1 から 4 でない細かさは `None` @test(broken_jpegs_answer_as_windows)
/// - 後: 部品ごとに、絵を覆う区画の数 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 見出しはどの値でも (拒む)
#[flux_rs::spec(fn(Frame) -> Option<Frame>)]
fn laid(mut frame: Frame) -> Option<Frame> {
    if frame.width > LARGEST || frame.height > LARGEST || frame.parts.len() > UNIT {
        return None;
    }
    let sound = if frame.lossless { (2..=16).contains(&frame.precision) } else { matches!(frame.precision, 8 | 12 | 16) };
    if !sound || frame.parts.iter().any(|part| !(1..=4).contains(&part.across) || !(1..=4).contains(&part.down)) {
        return None;
    }
    let (across, down) = frame.finest();
    let (width, height) = (usize::from(frame.width), usize::from(frame.height));
    for part in &mut frame.parts {
        part.wide = width.saturating_mul(part.across).div_ceil(across.saturating_mul(8));
        part.high = height.saturating_mul(part.down).div_ceil(down.saturating_mul(8));
    }
    Some(frame)
}

impl<'a> Reader<'a> {
    /// 初めの印の後から読む。
    ///
    /// # 契約
    /// - 後: 表と見出しの無い読み手 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    const fn new(data: &'a [u8]) -> Reader<'a> {
        let mut source = Source::new(data);
        // 名乗りは確かめてある。
        source.skip(2);
        Reader {
            source,
            frame: None,
            quants: [None; 4],
            levels: [const { None }; 4],
            waves: [const { None }; 4],
            conditions: Conditions { dc: [(0, 1); 16], ac: [5; 16] },
            interval: 0,
            density: None,
            transform: None,
            scans: 0,
        }
    }

    /// 次の走査の見出しか絵の終わりまで、印を読む。
    ///
    /// # 契約
    /// - 拒む: 壊れた印は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 表と見出しは後のものが残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<Stop, Fault>)]
    fn markers(&mut self) -> Result<Stop, Fault> {
        loop {
            let marker = match self.source.marker.take() {
                Some(marker) => marker,
                None => self.source.next_marker(),
            };
            self.source.marker = None;
            match marker {
                0xc0..=0xc3 | 0xc9..=0xcb => self.frame(marker)?,
                0xc4 => self.huffman()?,
                0xcc => self.conditions()?,
                0xd0..=0xd7 | 0x01 => {}
                0xd9 => return Ok(Stop::End),
                0xda => return self.scan().map(Stop::Scan),
                0xdb => self.quants()?,
                0xdd => {
                    if self.source.word() != 4 {
                        return Err(Fault::Pixels);
                    }
                    self.interval = self.source.word();
                }
                0xdc | 0xfe | 0xe0..=0xef => self.note(marker),
                _ => return Err(Fault::Pixels),
            }
        }
    }

    /// 長さの後の中身のバイト数。
    ///
    /// # 契約
    /// - 後: 長さの語から 2 を引いた数。負になりうる @test(broken_jpegs_answer_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&mut Self) -> i32)]
    fn length(&mut self) -> i32 {
        i32::from(self.source.word()).wrapping_sub(2)
    }

    /// 画素に関わらない塊を読み飛ばす。JFIF と Adobe の見出しは覚える。
    ///
    /// # 契約
    /// - 後: 中身の後の位置 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも
    #[flux_rs::spec(fn(&mut Self, u8))]
    fn note(&mut self, marker: u8) {
        let length = usize::try_from(self.length()).unwrap_or(0);
        let mut peek = self.source;
        self.source.skip(length);
        let mut head = [0_u8; 14];
        for to in head.iter_mut().take(length) {
            *to = peek.byte();
        }
        match (marker, head) {
            (0xe0, [b'J', b'F', b'I', b'F', 0, _, _, unit, x1, x0, y1, y0, _, _]) if length >= 14 => {
                self.density = Some((unit, u16::from_be_bytes([x1, x0]), u16::from_be_bytes([y1, y0])));
            }
            (0xee, [b'A', b'd', b'o', b'b', b'e', _, _, _, _, _, _, transform, _, _]) if length >= 12 => {
                self.transform = Some(transform);
            }
            _ => {}
        }
    }

    /// 絵の見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 二つ目の見出し、0 の辺や部品の数、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品の並び @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印は絵の見出しの印
    #[flux_rs::spec(fn(&mut Self, u8) -> Result<(), Fault>)]
    fn frame(&mut self, marker: u8) -> Result<(), Fault> {
        // 走査の後にも見出しが来れば、二つ目になる。
        if self.frame.is_some() || self.scans > 0 {
            return Err(Fault::Pixels);
        }
        let length = self.source.word();
        let precision = self.source.byte();
        let height = self.source.word();
        let width = self.source.word();
        let count = self.source.byte();
        if width == 0 || height == 0 || count == 0 || length != u16::from(count).wrapping_mul(3).wrapping_add(8) {
            return Err(Fault::Pixels);
        }
        let mut parts = Vec::new();
        for _ in 0..count {
            let id = self.source.byte();
            let shape = self.source.byte();
            let quant = self.source.byte();
            parts.push(Part {
                id,
                across: usize::from(shape >> 4),
                down: usize::from(shape & 15),
                quant,
                tables: (0, 0),
                quants: None,
                wide: 0,
                high: 0,
                known: [None; 64],
                before: [None; 10],
            });
        }
        self.frame = Some(Frame {
            width,
            height,
            precision,
            progressive: marker & 3 == 2,
            lossless: marker & 3 == 3,
            arithmetic: marker > 0xc8,
            parts,
        });
        Ok(())
    }

    /// 走査の見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しが無い、合わない長さ、無い部品や二度目の部品、絵の見出しの並びより前に戻る部品は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品が使う表を覚える @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<Scan, Fault>)]
    fn scan(&mut self) -> Result<Scan, Fault> {
        let Some(frame) = &mut self.frame else { return Err(Fault::Pixels) };
        let length = self.source.word();
        let count = self.source.byte();
        if length != u16::from(count).wrapping_mul(2).wrapping_add(6) || !(1..=4).contains(&count) {
            return Err(Fault::Pixels);
        }
        let mut chosen: Vec<usize> = Vec::new();
        for place in 0..usize::from(count) {
            let id = self.source.byte();
            let tables = self.source.byte();
            let found = frame.parts.iter_mut().enumerate().take(4).skip(place).find(|(_, part)| part.id == id);
            let Some((at, part)) = found.filter(|(at, _)| !chosen.contains(at)) else { return Err(Fault::Pixels) };
            part.tables = (tables >> 4, tables & 15);
            chosen.push(at);
        }
        let start = self.source.byte();
        let end = self.source.byte();
        let bits = self.source.byte();
        self.scans = self.scans.saturating_add(1);
        Ok(Scan { parts: chosen, start, end, high: bits >> 4, low: bits & 15 })
    }

    /// 量子化の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目と、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の表が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn quants(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let head = self.source.byte();
            let wide = head >> 4 != 0;
            let mut table = [0_u16; 64];
            let slot = self.quants.get_mut(usize::from(head & 15)).ok_or(Fault::Pixels)?;
            for &at in ORDER.iter().take(64) {
                let value = if wide { self.source.word() } else { u16::from(self.source.byte()) };
                if let Some(to) = table.get_mut(at) {
                    *to = value;
                }
            }
            *slot = Some(table);
            left = left.wrapping_sub(if wide { 129 } else { 65 });
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// ハフマン符号の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目、256 個か中身の長さを超える数、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の表が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn huffman(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 16 {
            let head = self.source.byte();
            let counts: [u8; 16] = std::array::from_fn(|_| self.source.byte());
            let count = counts.iter().copied().map(i32::from).fold(0, i32::wrapping_add);
            left = left.wrapping_sub(17);
            if count > 256 || count > left {
                return Err(Fault::Pixels);
            }
            let values = (0..count).map(|_| self.source.byte()).collect();
            left = left.wrapping_sub(count);
            let tables = if head & 16 == 0 { &mut self.levels } else { &mut self.waves };
            *tables.get_mut(usize::from(head & !16)).ok_or(Fault::Pixels)? = Some(Table { counts, values });
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// 算術符号の条件を読む。
    ///
    /// # 契約
    /// - 拒む: 32 以上の番目、逆さの境、奇数の長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の条件が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn conditions(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let at = usize::from(self.source.byte());
            let value = self.source.byte();
            left = left.wrapping_sub(2);
            if let Some(slot) = self.conditions.dc.get_mut(at) {
                *slot = (value & 15, value >> 4);
                if slot.0 > slot.1 {
                    return Err(Fault::Pixels);
                }
            } else {
                *at.checked_sub(16).and_then(|at| self.conditions.ac.get_mut(at)).ok_or(Fault::Pixels)? = value;
            }
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// 全ての走査を読んで、画素の行を作る。
    ///
    /// # 契約
    /// - 拒む: 読まない作り (可逆、12 ビット、二つか五つ以上の部品、割り切れない細かさ) と、走査の誤りは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 段階の途中で終わる絵は、届いていない係数を見込む @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, Frame, Scan) -> Result<Rows, Fault>)]
    fn pixels(&mut self, frame: Frame, scan: Scan) -> Result<Rows, Fault> {
        if frame.lossless || frame.precision != 8 {
            return Err(Fault::Pixels);
        }
        let colors = self.colors(&frame).ok_or(Fault::Pixels)?;
        let (across, down) = frame.finest();
        if frame.parts.iter().any(|part| !across.is_multiple_of(part.across) || !down.is_multiple_of(part.down)) {
            return Err(Fault::Pixels);
        }
        if !frame.progressive && !frame.arithmetic {
            for ((slots, given), _) in [&mut self.levels, &mut self.waves].into_iter().zip([LEVELS, WAVES]).zip(0..2) {
                for (slot, (counts, values)) in slots.iter_mut().zip(given) {
                    if slot.is_none() {
                        *slot = Some(Table { counts, values: values.to_vec() });
                    }
                }
            }
        }
        let lone = !frame.progressive && scan.parts.len() == frame.parts.len();
        let count = frame.parts.len();
        let mut state = State { frame, planes: vec![Plane::default(); count], grids: Vec::new(), good: 0 };
        state.lay();
        self.frame = Some(state.frame.clone());
        let mut next = Some(scan);
        while let Some(scan) = next.take() {
            self.pass(&mut state, &scan, lone)?;
            if !lone && let Stop::Scan(scan) = self.markers()? {
                // 表の番目は、走査の見出しが選び直す。
                if let Some(frame) = &self.frame {
                    for (part, chosen) in state.frame.parts.iter_mut().zip(&frame.parts) {
                        part.tables = chosen.tables;
                    }
                }
                next = Some(scan);
            }
        }
        if !lone {
            state.finish(self.scans);
        }
        Ok(state.rows(colors))
    }

    /// 部品の色。
    ///
    /// # 契約
    /// - 拒む: 一つ、三つ、四つでない部品は `None` @test(broken_jpegs_answer_as_windows)
    /// - 後: 三つなら JFIF、Adobe、部品の名前の順に見る @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, &Frame) -> Option<Colors>)]
    fn colors(&self, frame: &Frame) -> Option<Colors> {
        match (frame.parts.as_slice(), self.transform) {
            ([_], _) => Some(Colors::Gray),
            ([_, _, _], Some(0)) if self.density.is_none() => Some(Colors::Rgb),
            ([red, green, blue], None) if self.density.is_none() && [red.id, green.id, blue.id] == *b"RGB" => Some(Colors::Rgb),
            ([_, _, _], _) => Some(Colors::Light),
            ([_, _, _, _], None | Some(0)) => Some(Colors::Cmyk),
            ([_, _, _, _], Some(_)) => Some(Colors::LightBlack),
            _ => None,
        }
    }

    /// 一つの走査を読む。
    ///
    /// # 契約
    /// - 拒む: 無い表、大きすぎる単位、規格に無い段階は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 係数が部品に入る。`lone` なら、単位の行ごとに標本にする @test(jpegs_match_the_reference)
    /// - 変える: self, state
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &mut State, &Scan, bool) -> Result<(), Fault>)]
    fn pass(&mut self, state: &mut State, scan: &Scan, lone: bool) -> Result<(), Fault> {
        let units = state.units(scan)?;
        for &at in &scan.parts {
            let part = state.frame.parts.get_mut(at).ok_or(Fault::Pixels)?;
            if part.quants.is_none() {
                part.quants = Some(self.quants.get(usize::from(part.quant)).copied().flatten().ok_or(Fault::Pixels)?);
            }
        }
        let pass = if state.frame.progressive { state.staged(scan, self.scans)? } else { Pass::Whole };
        let mut coder = self.coder(state, scan, pass)?;
        let mut wanted = 0;
        let mut left = self.interval;
        let single = scan.parts.len() == 1;
        for row in 0..units.high {
            // 単位の行。部品が一つの走査では、区画の行を細かさでまとめたもの。
            let line = row.checked_div(units.lines).unwrap_or(0);
            for column in 0..units.wide {
                if !coder.dry() {
                    state.good = line;
                }
                if self.interval > 0 {
                    if left == 0 {
                        self.source.restart(wanted);
                        wanted = wanted.wrapping_add(1) & 7;
                        coder.restart(&self.source, pass);
                        left = self.interval;
                    }
                    left = left.wrapping_sub(1);
                }
                // ここから先は、走査の終わりまで何も届かない。
                if coder.dry() {
                    if self.source.marker.is_some_and(|marker| matches!(marker, 0xc0..=0xcf | 0xd8..)) {
                        break;
                    }
                    if !matches!(pass, Pass::More { start: 0, .. }) {
                        continue;
                    }
                }
                self.unit(state, (scan, pass, single), &mut coder, (row, column));
            }
            if lone && (row.wrapping_add(1).is_multiple_of(units.lines) || row.wrapping_add(1) == units.high) {
                state.render(line);
            }
        }
        Ok(())
    }

    /// 走査の符号の読み手。
    ///
    /// # 契約
    /// - 拒む: ハフマン符号の無い表と壊れた表は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 走査の部品ごとの表を使う読み手 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, &State, &Scan, Pass) -> Result<Coder, Fault>)]
    fn coder(&self, state: &State, scan: &Scan, pass: Pass) -> Result<Coder, Fault> {
        let chosen: Vec<(u8, u8)> = scan.parts.iter().filter_map(|&at| state.frame.parts.get(at)).map(|part| part.tables).collect();
        if state.frame.arithmetic {
            return Ok(Coder::Arithmetic(Box::new(Arithmetic::new(self.conditions, chosen))));
        }
        let (level, wave) = match pass {
            Pass::Whole => (true, true),
            Pass::First { start, .. } => (start == 0, start != 0),
            Pass::More { start, .. } => (false, start != 0),
        };
        let mut tables = Vec::new();
        for (dc, ac) in chosen {
            let dc = if level { Some(self.levels.get(usize::from(dc)).and_then(Option::as_ref).ok_or(Fault::Pixels)?) } else { None };
            let ac = if wave { Some(self.waves.get(usize::from(ac)).and_then(Option::as_ref).ok_or(Fault::Pixels)?) } else { None };
            tables.push((dc, ac));
        }
        Huffman::new(&tables).map(|huffman| Coder::Huffman(Box::new(huffman)))
    }

    /// 一つの単位の区画を読む。
    ///
    /// # 契約
    /// - 後: 部品が一つの走査では一つの区画、ほかでは部品ごとに細かさの数の区画 @test(jpegs_match_the_reference)
    /// - 変える: self, state, coder
    ///
    /// 篩型で絞らない: 位置は走査の広さの中
    #[flux_rs::spec(fn(&mut Self, &mut State, (&Scan, Pass, bool), &mut Coder, (usize, usize)))]
    fn unit(&mut self, state: &mut State, (scan, pass, single): (&Scan, Pass, bool), coder: &mut Coder, (row, column): (usize, usize)) {
        for (place, &at) in scan.parts.iter().enumerate() {
            let Some(part) = state.frame.parts.get(at) else { return };
            let (across, down) = if single { (1, 1) } else { (part.across, part.down) };
            for y in 0..down {
                for x in 0..across {
                    let spot = (row.wrapping_mul(down).wrapping_add(y), column.wrapping_mul(across).wrapping_add(x));
                    let Some(block) = state.grids.get_mut(at).and_then(|grid| grid.block(spot)) else { return };
                    if !coder.block(&mut self.source, place, pass, block) {
                        return;
                    }
                }
            }
        }
    }
}

/// 走査の符号の読み手。
enum Coder {
    Huffman(Box<Huffman>),
    Arithmetic(Box<Arithmetic>),
}

impl Coder {
    /// 区切りの中のデータが足りなくなったか。算術符号は 0 を読み続ける。
    ///
    /// # 契約
    /// - 後: ハフマン符号の読み手が 0 を足したら真 @test(cut_jpegs_end_with_the_end_marker)
    ///
    /// 篩型で絞らない: 読み手はどれでも
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn dry(&self) -> bool {
        match self {
            Coder::Huffman(huffman) => huffman.dry,
            Coder::Arithmetic(_) => false,
        }
    }

    /// 区切りの後の初めの状態に戻す。
    ///
    /// # 契約
    /// - 後: 前の直流は 0 @test(lost_restarts_are_found_again)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(&mut Self, &Source, Pass))]
    fn restart(&mut self, source: &Source<'_>, pass: Pass) {
        match self {
            Coder::Huffman(huffman) => huffman.restart(source),
            Coder::Arithmetic(arithmetic) => arithmetic.restart(pass),
        }
    }

    /// 一つの区画を読む。
    ///
    /// # 契約
    /// - 拒む: 単位の残りを読めなければ偽 @test(broken_jpegs_answer_as_windows)
    /// - 後: 段 `pass` の係数が区画に入る @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, Pass, &mut Block) -> bool)]
    fn block(&mut self, source: &mut Source<'_>, part: usize, pass: Pass, block: &mut Block) -> bool {
        match self {
            Coder::Huffman(huffman) => {
                huffman.block(source, part, pass, block);
                true
            }
            Coder::Arithmetic(arithmetic) => arithmetic.block(source, part, pass, block),
        }
    }
}

impl Grid {
    /// `spot` (行と列) の区画を貸す。まだ無い行は 0 の区画で足す。
    ///
    /// # 契約
    /// - 拒む: 列が一行の外なら `None`
    /// - 後: 前に読んだ係数は残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, (usize, usize)) -> Option<&mut Block>)]
    fn block(&mut self, (row, column): (usize, usize)) -> Option<&mut Block> {
        while self.rows.len() <= row {
            self.rows.push(vec![[0; 64]; self.stride]);
        }
        self.rows.get_mut(row)?.get_mut(column)
    }

    /// `spot` (行と列) の直流。
    ///
    /// # 契約
    /// - 後: まだ無い区画は 0 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, (usize, usize)) -> i16)]
    fn level(&self, (row, column): (usize, usize)) -> i16 {
        self.rows.get(row).and_then(|row| row.get(column)).and_then(|block| block.first()).copied().unwrap_or(0)
    }
}

/// 走査の広さ。
struct Units {
    wide: usize,
    high: usize,
    /// 絵の単位の一行に入る、走査の行の数。
    lines: usize,
}

/// 読んでいる絵。
struct State {
    frame: Frame,
    planes: Vec<Plane>,
    grids: Vec<Grid>,
    /// データの足りた終わりの単位の行。
    good: usize,
}

impl State {
    /// 部品ごとの係数の置き場所を作る。
    ///
    /// # 契約
    /// - 後: 一行は単位の端までの区画 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    fn lay(&mut self) {
        for (part, plane) in self.frame.parts.iter().zip(&mut self.planes) {
            plane.stride = part.wide.saturating_mul(8);
            self.grids.push(Grid { stride: part.wide.next_multiple_of(part.across.max(1)), rows: Vec::new() });
        }
    }

    /// 走査の単位の数。
    ///
    /// # 契約
    /// - 拒む: 一つの単位に [`UNIT`] 個を超える区画は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品が一つなら、その部品の区画の数 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, &Scan) -> Result<Units, Fault>)]
    fn units(&self, scan: &Scan) -> Result<Units, Fault> {
        let parts = || scan.parts.iter().filter_map(|&at| self.frame.parts.get(at));
        if let (Some(part), [_]) = (parts().next(), scan.parts.as_slice()) {
            return Ok(Units { wide: part.wide, high: part.high, lines: part.down });
        }
        if parts().map(|part| part.across.wrapping_mul(part.down)).fold(0, usize::wrapping_add) > UNIT {
            return Err(Fault::Pixels);
        }
        let (across, down) = self.frame.finest();
        Ok(Units {
            wide: usize::from(self.frame.width).div_ceil(across.saturating_mul(8)),
            high: usize::from(self.frame.height).div_ceil(down.saturating_mul(8)),
            lines: 1,
        })
    }

    /// 段階のある走査の段。部品の、届いたビットの数も進める。
    ///
    /// # 契約
    /// - 拒む: 規格に無い範囲とビットは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 走査の前のビットの数は、二つ目の走査からは前の値、初めは 0 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &Scan, u32) -> Result<Pass, Fault>)]
    fn staged(&mut self, scan: &Scan, scans: u32) -> Result<Pass, Fault> {
        let band = if scan.start == 0 { scan.end == 0 } else { scan.start <= scan.end && scan.end < 64 && scan.parts.len() == 1 };
        if !band || scan.low > 13 || (scan.high != 0 && scan.low != scan.high.wrapping_sub(1)) {
            return Err(Fault::Pixels);
        }
        let (start, end, low) = (usize::from(scan.start), usize::from(scan.end), u32::from(scan.low));
        for &at in &scan.parts {
            let Some(part) = self.frame.parts.get_mut(at) else { continue };
            for (before, known) in part.before.iter_mut().zip(&part.known).skip(start.min(1)) {
                *before = if scans > 1 { *known } else { Some(0) };
            }
            for known in part.known.iter_mut().take(end.saturating_add(1)).skip(start) {
                *known = Some(low);
            }
        }
        Ok(if scan.high == 0 { Pass::First { start, end, low } } else { Pass::More { start, end, low } })
    }

    /// 単位の `line` 行目までの区画を標本にして、係数を捨てる。
    ///
    /// # 契約
    /// - 後: 部品ごとの標本が、単位の行だけ増える @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn render(&mut self, line: usize) {
        for ((part, grid), plane) in self.frame.parts.iter().zip(&mut self.grids).zip(&mut self.planes) {
            let Some(quants) = &part.quants else { continue };
            let start = line.wrapping_mul(part.down);
            for row in grid.rows.iter_mut().skip(start) {
                strip(row, quants, part.wide, plane);
                *row = Vec::new();
            }
        }
    }

    /// 読み終えた係数を標本にする。
    ///
    /// # 契約
    /// - 後: 量子化の表の無い部品は 128 のまま。段階が途中なら、届いていない係数を見込む @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 走査の数はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn finish(&mut self, scans: u32) {
        let smooth = self.frame.progressive && self.unfinished();
        let lines = usize::from(self.frame.height).div_ceil(self.frame.finest().1.saturating_mul(8));
        for ((part, grid), plane) in self.frame.parts.iter().zip(&self.grids).zip(&mut self.planes) {
            let Some(quants) = &part.quants else { continue };
            let last = lines.saturating_sub(1);
            for line in 0..lines {
                // 終わりの単位の行の、絵の中の区画の行の数。
                let down = if line < last { part.down } else { part.high.saturating_sub(last.wrapping_mul(part.down)) };
                let latest = if line > self.good { part.before.map(|bits| if scans > 1 { bits } else { None }) } else { part.latest() };
                for y in 0..down {
                    let row = line.wrapping_mul(part.down).wrapping_add(y);
                    let mut blocks = grid.rows.get(row).cloned().unwrap_or_else(|| vec![[0; 64]; grid.stride]);
                    if smooth {
                        let place = line.wrapping_mul(down).wrapping_add(y);
                        let around = around(place, down.wrapping_mul(lines), row);
                        for (column, block) in blocks.iter_mut().enumerate().take(part.wide) {
                            let edge = part.wide.saturating_sub(1);
                            let columns = [
                                column.saturating_sub(2),
                                column.saturating_sub(1),
                                column,
                                column.saturating_add(1).min(edge),
                                column.saturating_add(2).min(edge),
                            ];
                            let mut levels = [0_i16; 25];
                            let spots = around.iter().flat_map(|&row| columns.map(|column| (row, column)));
                            for (to, spot) in levels.iter_mut().zip(spots) {
                                *to = grid.level(spot);
                            }
                            blocks::smooth(block, &levels, quants, &latest);
                        }
                    }
                    strip(&blocks, quants, part.wide, plane);
                }
            }
        }
    }

    /// 届いていない係数を見込むか。
    ///
    /// # 契約
    /// - 後: 全ての部品の直流が届き、量子化の表の初めの 10 個が 0 でなく、初めの 9 個の交流のどれかが正確でなければ真 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn unfinished(&self) -> bool {
        let ready = self.frame.parts.iter().all(|part| {
            let quants = part.quants.unwrap_or([0; 64]);
            part.known.first().is_some_and(Option::is_some)
                && ORDER.iter().take(10).all(|&at| quants.get(at).is_some_and(|&quant| quant != 0))
        });
        ready && self.frame.parts.iter().any(|part| part.known.iter().take(10).skip(1).any(|&bits| bits != Some(0)))
    }

    /// 標本から画素の行を作る。
    ///
    /// # 契約
    /// - 後: 標本の無い行は、どの部品も 128 の画素 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&Self, Colors) -> Rows)]
    fn rows(&self, colors: Colors) -> Rows {
        let (across, down) = self.frame.finest();
        let (width, height) = (usize::from(self.frame.width), usize::from(self.frame.height));
        let mut rows = Rows::new(samples::pixels(colors, &vec![vec![128; width]; self.frame.parts.len()]));
        let extents: Vec<Extent> = self.frame.parts.iter().map(|part| Extent {
            width: width.saturating_mul(part.across).div_ceil(across),
            height: height.saturating_mul(part.down).div_ceil(down),
            across: across.checked_div(part.across).unwrap_or(1),
            down: down.checked_div(part.down).unwrap_or(1),
        }).collect();
        // 標本のある行と、混ぜる隣の行まで。
        let held = self.planes.iter().zip(&extents).map(|(plane, extent)| {
            plane.samples.len().checked_div(plane.stride).unwrap_or(0).saturating_add(1).saturating_mul(extent.down)
        }).max().unwrap_or(0);
        for (y, at) in (0..height.min(held)).zip(0_u32..) {
            let parts: Vec<Vec<u8>> = self.planes.iter().zip(&extents).map(|(plane, &extent)| plane.spread(extent, y, width)).collect();
            rows.put(at, samples::pixels(colors, &parts));
        }
        rows
    }
}

impl Part {
    /// 初めの 10 個の係数の、届いていないビットの数。
    ///
    /// # 契約
    /// - 後: [`Part::known`] の初めの 10 個 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 部品はどれでも
    #[flux_rs::spec(fn(&Self) -> [Option<u32>; 10])]
    fn latest(&self) -> [Option<u32>; 10] {
        self.known.first_chunk().copied().unwrap_or([None; 10])
    }
}

/// 区画の一行の標本を足す。
///
/// # 契約
/// - 後: 標本が `wide` 個の区画の 8 行だけ増える @test(jpegs_match_the_reference)
/// - 変える: plane
///
/// 篩型で絞らない: 区画はどの値でも
#[flux_rs::spec(fn(&[Block], &Quants, usize, &mut Plane))]
fn strip(blocks: &[Block], quants: &Quants, wide: usize, plane: &mut Plane) {
    let start = plane.samples.len();
    plane.samples.resize(start.saturating_add(wide.saturating_mul(64)), 128);
    for (column, block) in blocks.iter().enumerate().take(wide) {
        let rows = plane.samples.get_mut(start..).unwrap_or(&mut []).chunks_exact_mut(wide.saturating_mul(8));
        for (to, from) in rows.zip(blocks::samples(block, quants).as_chunks::<8>().0) {
            if let Some(to) = to.as_chunks_mut::<8>().0.get_mut(column) {
                *to = *from;
            }
        }
    }
}

/// 上下 2 行ずつの区画の行。`place` は絵の端を見るための番目、`count` はその数、`row` は置き場所の行。
///
/// # 契約
/// - 後: 絵の端を越える行は、内側の近い行 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 番目はどの値でも
#[flux_rs::spec(fn(usize, usize, usize) -> [usize; 5])]
const fn around(place: usize, count: usize, row: usize) -> [usize; 5] {
    let above = if place > 0 { row.wrapping_sub(1) } else { row };
    let higher = if place > 1 { row.wrapping_sub(2) } else { above };
    let below = if place.saturating_add(1) < count { row.wrapping_add(1) } else { row };
    let lower = if place.saturating_add(2) < count { row.wrapping_add(2) } else { below };
    [higher, above, row, below, lower]
}
