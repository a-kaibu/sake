//! JPEG。
//!
//! Windows の読み手は libjpeg-turbo と同じ答えを出す。壊れたファイルの読み進め方、算術符号、段階の途中で終わる絵の見込みも同じにする。

mod arithmetic;
mod blocks;
mod groups;
mod huffman;
mod parser;
mod samples;
mod source;
mod standard;
mod state;
#[cfg(test)]
mod tests;

use self::arithmetic::Arithmetic;
use self::blocks::Quants;
pub use self::groups::{Groups, Reading};
use self::huffman::{Huffman, Table};
use self::parser::Parser;
use self::samples::Plane;
use self::source::Source;
use self::standard::{LEVELS, WAVES};
use self::state::State;
use super::{Fault, Picture, Reads, Rows, Unread};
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
pub(super) const ORDER: [usize; 80] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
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

impl Pass {
    /// 直流の表と交流の表を使うか。
    ///
    /// # 契約
    /// - 後: 段階のある走査は、直流か交流のどちらかだけ。直流の次のビットは表を使わない @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(Self) -> (bool, bool))]
    const fn tables(self) -> (bool, bool) {
        match self {
            Pass::Whole => (true, true),
            Pass::First { start, .. } => (start == 0, start != 0),
            Pass::More { start, .. } => (false, start != 0),
        }
    }
}

/// JPEG を縮めて読む割合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shrink {
    /// 元の大きさ。
    Whole,
    /// 2 分の 1。
    Half,
    /// 4 分の 1。
    Quarter,
    /// 8 分の 1。
    Eighth,
}

impl Shrink {
    /// 区画の一辺の標本の数。
    ///
    /// # 契約
    /// - 後: 8 を割合で割った数 @kani(jpegs_shrink_by_halves)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> usize)]
    pub(super) const fn unit(self) -> usize {
        match self {
            Shrink::Whole => 8,
            Shrink::Half => 4,
            Shrink::Quarter => 2,
            Shrink::Eighth => 1,
        }
    }

    /// `size` の絵を縮めた大きさ。
    ///
    /// # 契約
    /// - 後: 割合で割って切り上げた幅と高さ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, Size) -> Size)]
    pub const fn size(self, size: Size) -> Size {
        let by = match self {
            Shrink::Whole => 1,
            Shrink::Half => 2,
            Shrink::Quarter => 4,
            Shrink::Eighth => 8,
        };
        Size { width: size.width.div_ceil(by), height: size.height.div_ceil(by) }
    }

    /// `whole` の絵を `wanted` に縮めるとき、Windows の大きさの変換が JPEG を読む割合。
    ///
    /// # 契約
    /// - 後: 縮めた絵が幅も高さも `wanted` 以上の、一番小さい割合。無ければ元の大きさ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Size, Size) -> Self)]
    pub const fn closest(whole: Size, wanted: Size) -> Shrink {
        if Shrink::Eighth.size(whole).covers(wanted) {
            Shrink::Eighth
        } else if Shrink::Quarter.size(whole).covers(wanted) {
            Shrink::Quarter
        } else if Shrink::Half.size(whole).covers(wanted) {
            Shrink::Half
        } else {
            Shrink::Whole
        }
    }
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

/// 走査が選ぶ、直流と交流の表の番目。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Choice {
    level: u8,
    wave: u8,
}

/// 部品。
#[derive(Clone, Debug)]
struct Part {
    id: u8,
    across: usize,
    down: usize,
    quant: u8,
    tables: Choice,
    /// 初めて読む走査のときの量子化の表。
    quants: Option<Quants>,
    /// 絵の中の区画の横と縦の数。
    wide: usize,
    high: usize,
    /// 区画の一辺の標本の数。縮めて読むと、細かい部品ほど小さい。
    side: usize,
    /// 係数ごとの、届いていないビットの数。何も届いていなければ `None`。
    known: [Option<u32>; 64],
    /// 終わりの走査より前の、初めの 10 個の届いていないビットの数。
    before: [Option<u32>; 10],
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
    /// 一番細かい部品の、区画の一辺の標本の数。
    unit: usize,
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

impl Frame {
    /// 行を飛ばして読むと前の組が残る絵の、行の組。
    ///
    /// # 契約
    /// - 拒む: 縦に粗い部品が無いか、前後の行を見る部品 (縦がちょうど二倍で、横が同じか、横もちょうど二倍で 2 より広く、縮めて 1 標本には
    ///   しない) があれば `None` @test(skipped_rows_match_windows)
    /// - 後: 一番細かい部品の縦の数の組 @test(skipped_rows_match_windows)
    ///
    /// 篩型で絞らない: 部品はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<Groups>)]
    fn groups(&self) -> Option<Groups> {
        let (across, down) = self.finest();
        let (across, tall) = (across.wrapping_mul(self.unit), down.wrapping_mul(self.unit));
        for part in &self.parts {
            let (wide, high) = (part.across.wrapping_mul(part.side), part.down.wrapping_mul(part.side));
            let width = usize::from(self.width).wrapping_mul(wide).div_ceil(self.finest().0.wrapping_mul(8).max(1));
            let sharp = wide == across || (wide.wrapping_mul(2) == across && width > 2);
            if self.unit > 1 && high.wrapping_mul(2) == tall && sharp {
                return None;
            }
        }
        let tall = u32::try_from(down).ok()?;
        if tall > 1 { Some(Groups { tall, unit: tall.wrapping_mul(u32::try_from(self.unit).ok()?) }) } else { None }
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
/// JPEG を読む。
///
/// # 契約
/// - 拒む: 初めの走査までの見出しの誤りは `Empty`、番地に収まらない大きさは `Unmeasured` @test(broken_jpegs_answer_as_windows)
/// - 後: `shrink` に縮めた絵。走査の誤りは画素の答えの `Pixels` になる @test(jpegs_match_the_reference) @test(shrunk_jpegs_match_windows) @test(broken_jpegs_answer_as_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8], Shrink) -> Result<Picture, Unread>)]
pub(super) fn read(data: &[u8], shrink: Shrink) -> Result<Picture, Unread> {
    let mut parser = Parser::new(data);
    let Ok(Stop::Scan(scan)) = parser.markers() else { return Err(Fault::Empty.into()) };
    let Some(frame) = parser.frame.take() else { return Err(Fault::Empty.into()) };
    let frame = laid(frame, shrink).ok_or(Fault::Empty)?;
    let size = shrink.size(Size { width: u32::from(frame.width), height: u32::from(frame.height) });
    let samples = u64::from(size.width).saturating_mul(u64::from(size.height));
    if frame.parts.iter().fold(0_u64, |room, _| room.saturating_add(samples)) > ROOM {
        return Err(Unread::Unmeasured);
    }
    let format = match frame.parts.len() {
        1 => Format::Gray8,
        4 => Format::Cmyk32,
        _ => Format::Bgr24,
    };
    let resolution = resolution(parser.density);
    let groups = frame.groups();
    let pixels = parser.pixels(frame, scan);
    Ok(Picture { size, format, resolution, palette: None, pixels, reads: Reads::Blocks { groups } })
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
/// - 後: 部品ごとに、絵を覆う区画の数と、区画の一辺の標本の数。粗い部品は、縦も横も割り切れるだけ大きく読む @test(jpegs_match_the_reference) @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 見出しはどの値でも (拒む)
#[flux_rs::spec(fn(Frame, Shrink) -> Option<Frame>)]
fn laid(mut frame: Frame, shrink: Shrink) -> Option<Frame> {
    if frame.width > LARGEST || frame.height > LARGEST || frame.parts.len() > UNIT {
        return None;
    }
    let sound = if frame.lossless { (2..=16).contains(&frame.precision) } else { matches!(frame.precision, 8 | 12 | 16) };
    if !sound || frame.parts.iter().any(|part| !(1..=4).contains(&part.across) || !(1..=4).contains(&part.down)) {
        return None;
    }
    let (across, down) = frame.finest();
    let (width, height) = (usize::from(frame.width), usize::from(frame.height));
    frame.unit = shrink.unit();
    for part in &mut frame.parts {
        part.side = frame.unit;
        while part.side < 8 && fits_twice(across.wrapping_mul(frame.unit), part.across.wrapping_mul(part.side)) && fits_twice(down.wrapping_mul(frame.unit), part.down.wrapping_mul(part.side)) {
            part.side = part.side.wrapping_mul(2);
        }
        part.wide = width.saturating_mul(part.across).div_ceil(across.saturating_mul(8));
        part.high = height.saturating_mul(part.down).div_ceil(down.saturating_mul(8));
    }
    Some(frame)
}

/// `whole` が `part` の二倍で割り切れるか。
///
/// # 契約
/// - 後: 部品の区画を二倍に大きく読んでも、絵を割り切れるなら真 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 数はどの値でも (0 では割り切れない)
#[flux_rs::spec(fn(usize, usize) -> bool)]
const fn fits_twice(whole: usize, part: usize) -> bool {
    whole.is_multiple_of(part.saturating_mul(2))
}

impl Parser<'_> {
    /// 全ての走査を読んで、画素の行を作る。
    ///
    /// # 契約
    /// - 拒む: 読まない作り (可逆、12 ビット、二つか五つ以上の部品、割り切れない細かさ) と、走査の誤りは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 段階の途中で終わる絵は、届いていない係数を見込む @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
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
        match frame.parts.len() {
            1 => Some(Colors::Gray),
            3 if self.density.is_some() => Some(Colors::Light),
            3 => {
                let named = self.transform.is_none() && frame.parts.iter().map(|part| part.id).eq(*b"RGB");
                Some(if named || self.transform == Some(0) { Colors::Rgb } else { Colors::Light })
            }
            4 => Some(if self.transform.unwrap_or(0) == 0 { Colors::Cmyk } else { Colors::LightBlack }),
            _ => None,
        }
    }

    /// 一つの走査を読む。
    ///
    /// # 契約
    /// - 拒む: 無い表、大きすぎる単位、規格に無い段階は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 係数が部品に入る。`lone` なら、単位の行ごとに標本にする @test(jpegs_match_the_reference)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 誤りの手前まで読んだ係数。絵の答えは誤りになり、どちらも捨てる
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
        let chosen: Vec<Choice> = scan.parts.iter().filter_map(|&at| state.frame.parts.get(at)).map(|part| part.tables).collect();
        if state.frame.arithmetic {
            return Ok(Coder::Arithmetic(Box::new(Arithmetic::new(self.conditions, chosen))));
        }
        let (levels, waves) = pass.tables();
        let mut tables = Vec::new();
        for Choice { level: dc, wave: ac } in chosen {
            let dc = if levels { Some(self.levels.get(usize::from(dc)).and_then(Option::as_ref).ok_or(Fault::Pixels)?) } else { None };
            let ac = if waves { Some(self.waves.get(usize::from(ac)).and_then(Option::as_ref).ok_or(Fault::Pixels)?) } else { None };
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
            let Some(grid) = state.grids.get_mut(at) else { return };
            grid.reach(row.wrapping_mul(down).wrapping_add(down.saturating_sub(1)));
            for y in 0..down {
                for x in 0..across {
                    let spot = (row.wrapping_mul(down).wrapping_add(y), column.wrapping_mul(across).wrapping_add(x));
                    let Some(block) = grid.block(spot) else { return };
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

