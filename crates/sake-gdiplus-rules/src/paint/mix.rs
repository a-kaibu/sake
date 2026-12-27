//! 不透明度を掛けた色を、描く先の色の並びの画素に重ねる規則。
//!
//! 質が 2 と 3 の描く先では光の強さに比例する 16 ビットの値で、他では 8 ビットの値のまま混ぜる。パレットの番号の絵は不透明な色で、
//! 16 ビットずつの色の絵は [`PixelFormat::Argb32`] で混ぜてから書き戻す。どちらも、塗らない画素まで書き戻す。

#[cfg(kani)]
mod proofs;

use crate::pixel::spot::{pixel, set_pixel};
use sake_num::{Absent, OrAbsent as _};
use crate::pixel::convert::{self, Way, joined, narrowed, narrowed_alpha, premultiplied, widened, widened_alpha, words};
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::{Chooser, Palette};

/// 16 ビットの色と不透明度の最大 (1.0)。
const FULL: u16 = 8192;

/// 描く先で混ぜる色の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Deep {
    /// パレットの番号。
    Indexed,
    /// 16 ビットずつの色。
    Wide,
    /// 5 ビットか 6 ビットずつの色。
    Coarse,
    /// 8 ビットずつの色。
    Even,
}

/// 並び `format` の絵で混ぜる色の持ち方。
///
/// # 契約
/// - 後: 1 画素が 8 ビット以下なら番号、15 と 16 ビットなら粗い色、48 ビット以上なら 16 ビットずつ @kani(gdiplus_mixing_depths)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub const fn deep(format: PixelFormat) -> Deep {
    match format.bits() {
        1 | 4 | 8 => Deep::Indexed,
        16 => Deep::Coarse,
        48 | 64 => Deep::Wide,
        _ => Deep::Even,
    }
}

/// パレットの番号の他の並びの間の変換。
///
/// # 契約
/// - 後: [`convert::turned`] が読む値。変換の無い並びなら `value` のまま @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどの値でも
#[must_use]
pub fn recast(from: PixelFormat, to: PixelFormat, value: u64) -> u64 {
    convert::turned(Way::Read, (from, &Palette::default()), to, value, |_| None).absent(Absent::Declined, value)
}

/// 32 ビットの色の値。
#[must_use]
pub const fn low_word(value: u64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 不透明度を掛けた色 `source` の下に残る `under`。
fn dimmed(source: u32, under: u32) -> [u8; 4] {
    let [.., alpha] = source.to_le_bytes();
    under.to_le_bytes().map(|value| premultiplied(value, u8::MAX.wrapping_sub(alpha)))
}

/// 不透明度を掛けた色 `source` を、不透明度を掛けた色 `under` に重ねる。
///
/// # 契約
/// - 後: 四つの値それぞれの [`dimmed`] との和を 255 で止めた値 @kani(gdiplus_laid_colors)
///
/// 篩型で絞らない: 色はどの値でも
fn laid_over(source: u32, under: u32) -> u32 {
    let ([b, g, r, a], [blue, green, red, alpha]) = (source.to_le_bytes(), dimmed(source, under));
    u32::from_le_bytes([b.saturating_add(blue), g.saturating_add(green), r.saturating_add(red), a.saturating_add(alpha)])
}

/// 不透明度を掛けた色 `source` を、不透明な色 `under` に重ねる。
///
/// # 契約
/// - 後: [`dimmed`] との 32 ビットの和。色の値が不透明度を超えなければ [`laid_over`] と同じで、超えればあふれが次の値へ移る @kani(gdiplus_laid_colors) @test(sake::guests gdiptile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はどの値でも
fn laid_carrying(source: u32, under: u32) -> u32 {
    source.wrapping_add(u32::from_le_bytes(dimmed(source, under)))
}

/// 16 ビットの値 `value` に、13 ビットの割合 `part` を掛ける。
///
/// # 契約
/// - 後: 積の上の 16 ビットを 3 ビット上げた値と、下の 16 ビットに 4096 を足して上へ伝えずに 13 ビット下げた値の和 (x86 の 16 ビットごとの掛け算) @kani(gdiplus_deep_products)
///
/// 篩型で絞らない: 積はどの値でも 32 ビットに収まる
fn scaled(value: u16, part: u16) -> u16 {
    let [a, b, c, d] = u32::from(value).wrapping_mul(u32::from(part)).to_le_bytes();
    let (low, high) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
    (high << 3).wrapping_add(low.wrapping_add(4096) >> 13)
}

/// 不透明度を掛けた 16 ビットずつの色を重ねる。
///
/// # 契約
/// - 後: 四つの値それぞれの、残りの不透明度を [`scaled`] で掛けた `under` との 16 ビットの和 @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はどの値でも
fn laid_deep([b, g, r, a]: [u16; 4], [blue, green, red, alpha]: [u16; 4]) -> [u16; 4] {
    let left = FULL.wrapping_sub(a);
    let over = |value: u16, under: u16| value.wrapping_add(scaled(under, left));
    [over(b, blue), over(g, green), over(r, red), over(a, alpha)]
}

/// 光の強さに比例する値で、不透明度を掛けた色 `source` を、パレットの番号の他の並び `format` の画素 `value` に重ねる。
///
/// # 契約
/// - 後: 16 ビットずつに直して重ね、直し戻した画素。使わないバイトのある 32 ビットの色では、透明な色なら `value` のまま、他はそのバイトを不透明度とみなして重ねる @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色と画素の値はどの値でも
#[must_use]
pub fn deep_over(format: PixelFormat, source: u32, value: u64) -> u64 {
    let color = words(recast(PixelFormat::Pargb32, PixelFormat::Pargb64, u64::from(source)));
    let [.., alpha] = color;
    let spare = format == PixelFormat::Rgb32;
    if spare && alpha == 0 {
        return value;
    }
    let mixed = laid_deep(color, words(recast(format, PixelFormat::Pargb64, value)));
    let laid = recast(PixelFormat::Pargb64, format, joined(mixed));
    if !spare {
        return laid;
    }
    let ([blue, green, red, ..], [.., old]) = (laid.to_le_bytes(), low_word(value).to_le_bytes());
    let kept = alpha.wrapping_add(scaled(widened_alpha(old), FULL.wrapping_sub(alpha)));
    u64::from(u32::from_le_bytes([blue, green, red, narrowed_alpha(kept)]))
}

/// 塗る画素の色を、下の画素とどう合わせるか (`CompositingMode`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compose {
    /// 下の画素に重ねる (`SourceOver`)。
    Over,
    /// 色で置き換える (`SourceCopy`)。
    Copy,
}

impl Compose {
    /// 描く先の合成の仕方の番号の合わせ方。Windows は 1 の他は重ねる (guest/gdipmode.golden)。
    #[must_use]
    pub const fn of(mode: u32) -> Compose {
        if mode == 1 { Compose::Copy } else { Compose::Over }
    }
}

/// 一つの塗りの、画素ごとの重ね方。
#[derive(Debug)]
pub struct Mixer<'a> {
    /// 描く先の色の並び。
    format: PixelFormat,
    /// 光の強さに比例する値で混ぜるか。
    gamma: bool,
    /// 下の画素との合わせ方。
    compose: Compose,
    /// 番号の色。
    palette: &'a Palette,
    /// 色に最も近い番号。
    chooser: Chooser<'a>,
    /// 前の画素の、色と値と答え。続く画素は同じ組であることが多い。
    last: Option<((Option<u32>, u64), u64)>,
}

impl<'a> Mixer<'a> {
    /// 並び `format` でパレットが `palette` の絵への重ね方。
    #[must_use]
    pub fn new(format: PixelFormat, gamma: bool, palette: &'a Palette) -> Mixer<'a> {
        Mixer { format, gamma, compose: Compose::Over, palette, chooser: Chooser::new(palette, format), last: None }
    }

    /// 塗る画素を `compose` で合わせるものにする。
    #[must_use]
    pub fn composing(self, compose: Compose) -> Mixer<'a> {
        Mixer { compose, last: None, ..self }
    }

    /// SourceCopy で描くか。
    ///
    /// # 契約
    /// - 後: [`Mixer::composing`] に [`Compose::Copy`] を渡した後だけ真
    #[must_use]
    pub fn copies(&self) -> bool {
        self.compose == Compose::Copy
    }

    /// 不透明度を掛けた色 `source` で置き換えた画素の値。番号の並びは最も近い色の番号。
    ///
    /// # 契約
    /// - 拒む: [`Chooser::nearest`] の拒むパレットなら `None`
    /// - 後: 不透明度を分けた並びは掛けた値を割り戻し、他の 24・32 ビットの並びは掛けたままの値 @test(sake::guests gdipmodeb::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 色はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u64>)]
    fn replaced(&mut self, source: u32) -> Option<u64> {
        match deep(self.format) {
            Deep::Indexed => {
                let [blue, green, red, _] = source.to_le_bytes();
                self.chooser.nearest([blue, green, red, u8::MAX]).map(u64::from)
            }
            Deep::Even if self.format != PixelFormat::Argb32 => Some(u64::from(source)),
            Deep::Even | Deep::Coarse | Deep::Wide => Some(recast(PixelFormat::Pargb32, self.format, u64::from(source))),
        }
    }

    /// 不透明度を掛けた色 `source` (塗らない画素なら `None`) を、画素 `value` に重ねた値。
    ///
    /// # 契約
    /// - 拒む: [`Chooser::nearest`] の拒むパレットなら `None`
    /// - 後: 不透明度が 0 の色は、他の値によらず透明な色とみなす。番号と 16 ビットずつの並びは、塗らない画素も混ぜる色へ直して書き戻す値 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 選んだ番号を覚える
    ///
    /// 篩型で絞らない: 色と画素の値はどの値でも
    #[flux_rs::spec(fn(&mut Self, Option<u32>, u64) -> Option<u64>)]
    pub fn over(&mut self, source: Option<u32>, value: u64) -> Option<u64> {
        let before = self.last;
        if let Some((key, answer)) = before
            && key == (source, value)
        {
            return Some(answer);
        }
        let seen = source.map(|color| if color >> 24 == 0 { 0 } else { color });
        let answer = match deep(self.format) {
            _ if self.compose == Compose::Copy && seen.is_some() => self.replaced(seen.absent(Absent::Omitted, 0))?,
            Deep::Indexed => self.over_index(seen, value)?,
            Deep::Wide => {
                let held = recast(self.format, PixelFormat::Argb32, value);
                recast(PixelFormat::Argb32, self.format, seen.map(|color| self.over_color(PixelFormat::Argb32, color, held)).absent(Absent::Omitted, held))
            }
            Deep::Coarse | Deep::Even => seen.map(|color| self.over_color(self.format, color, value)).absent(Absent::Omitted, value),
        };
        self.last = Some(((source, value), answer));
        Some(answer)
    }

    /// 不透明度を掛けた色 `source` を、番号 `value` の画素に重ねた番号。
    ///
    /// # 契約
    /// - 拒む: [`Chooser::nearest`] の拒むパレットなら `None`
    /// - 後: パレットの色を、その不透明度によらず不透明とみなして重ね、最も近い色の番号 @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 色と画素の値はどの値でも
    #[flux_rs::spec(fn(&mut Self, Option<u32>, u64) -> Option<u64>)]
    fn over_index(&mut self, source: Option<u32>, value: u64) -> Option<u64> {
        let [index, ..] = value.to_le_bytes();
        let [blue, green, red, _] = self.palette.color(index);
        let opaque = [blue, green, red, u8::MAX];
        let color = match source {
            None => opaque,
            Some(source) if self.gamma => {
                let color = words(recast(PixelFormat::Pargb32, PixelFormat::Pargb64, u64::from(source)));
                let [blue, green, red, _] = laid_deep(color, [widened(blue), widened(green), widened(red), FULL]);
                [narrowed(blue), narrowed(green), narrowed(red), u8::MAX]
            }
            Some(source) => laid_carrying(source, u32::from_le_bytes(opaque)).to_le_bytes(),
        };
        self.chooser.nearest(color).map(u64::from)
    }

    /// 不透明度を掛けた色 `source` を、8 ビットずつの並び `format` の画素 `value` に重ねた値。
    ///
    /// # 契約
    /// - 後: 光の強さで混ぜるなら [`deep_over`]。他は、不透明度を掛けた色に直して重ね、直し戻した画素。使わないバイトのある 32 ビットの色は、そのまま不透明度を掛けた色とみなす @test(sake::guests gdipfill::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と画素の値はどの値でも
    fn over_color(&self, format: PixelFormat, source: u32, value: u64) -> u64 {
        if self.gamma {
            return deep_over(format, source, value);
        }
        if format == PixelFormat::Rgb32 {
            return u64::from(laid_over(source, low_word(value)));
        }
        let under = low_word(recast(format, PixelFormat::Pargb32, value));
        let laid = if format == PixelFormat::Rgb24 { laid_carrying(source, under) } else { laid_over(source, under) };
        recast(PixelFormat::Pargb32, format, u64::from(laid))
    }
}

/// 重ねる行の画素の並びと、色。
#[derive(Clone, Copy, Debug)]
pub struct Lay<'a> {
    /// 行の画素の色の並び。
    pub format: PixelFormat,
    /// 書き直す画素の数。
    pub count: u32,
    /// `first` 番目の画素からの色。
    pub colors: &'a [u32],
    /// 色の始まる画素の番号。
    pub first: u32,
}

/// 塗る標本の数が 0 の画素を書き換えずに、行 `row` の画素を色で置き換える。`row` と `lay` は [`lay_row`] と同じで、`counts` は `lay.colors` の画素ごとの塗る数。
///
/// # 契約
/// - 拒む: [`lay_row`] の拒むもの
/// - 後: 塗る数が 0 でない画素は [`Mixer::over`] にその色を渡した値、他は `None` を渡した値 @test(replacing_keeps_what_is_not_painted)
/// - 変える: mixer、row
/// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&mut Mixer, &mut [u8], Lay, &[u32]) -> Option<()>)]
pub fn replace_row(mixer: &mut Mixer<'_>, row: &mut [u8], Lay { format, count, colors, first }: Lay<'_>, counts: &[u32]) -> Option<()> {
    for index in 0..count {
        let value = pixel(format, row, index)?;
        let at = index.checked_sub(first).and_then(|at| usize::try_from(at).ok());
        let painted = at.filter(|at| counts.get(*at).is_some_and(|count| *count > 0));
        let color = painted.and_then(|at| colors.get(at)).copied();
        set_pixel(format, row, index, mixer.over(color, value)?)?;
    }
    Some(())
}

/// 並び `format` の行 `row` の始めの `count` 個の画素を `mixer` で書き直す。`colors` は、`first` 番目の画素からの色。
///
/// # 契約
/// - 拒む: [`Mixer::over`] の拒むパレットか、行が短ければ `None`
/// - 後: 色のある画素には重ね、無い画素は [`Mixer::over`] に `None` を渡した値。行の端のバイトの残りは変えない @test(laying_keeps_what_lies_past_the_count)
/// - 変える: mixer、row
/// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&mut Mixer, &mut [u8], Lay) -> Option<()>)]
pub fn lay_row(mixer: &mut Mixer<'_>, row: &mut [u8], Lay { format, count, colors, first }: Lay<'_>) -> Option<()> {
    for index in 0..count {
        let value = pixel(format, row, index)?;
        let color = index.checked_sub(first).and_then(|at| usize::try_from(at).ok().and_then(|at| colors.get(at))).copied();
        set_pixel(format, row, index, mixer.over(color, value)?)?;
    }
    Some(())
}

/// 三色の濃さで混ぜるときの、光の強さと色の値の表と筆の不透明度。
#[derive(Clone, Copy, Debug)]
pub struct Tones<'a> {
    /// 色の値の光の強さ。
    pub linear: &'a [u8; 256],
    /// 光の強さの色の値。
    pub curved: &'a [u8; 256],
    /// 筆の不透明度。
    pub alpha: u8,
}

/// 一つの色の値の混ぜ方。
#[derive(Clone, Copy, Debug)]
pub struct Blend {
    /// 筆の色の値。
    pub ink: u8,
    /// 下の色の値。
    pub under: u8,
    /// 三色の濃さ (0 から 6)。
    pub level: u8,
}

/// 三色の濃さと筆の不透明度の積の最大。
const WHOLE: i32 = 1530;

impl Tones<'_> {
    /// 色の値 `ink` を、三色の濃さ `level` で色の値 `under` に混ぜた値。
    ///
    /// # 契約
    /// - 後: 濃さが 0 なら `under`。他は光の強さで混ぜて、一番近い整数にしてから色の値に戻した値 @test(no_level_keeps_what_is_under) @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[must_use]
    pub fn blended(&self, Blend { ink, under, level }: Blend) -> u8 {
        if level == 0 {
            return under;
        }
        let line = |value: u8| self.linear.get(usize::from(value)).copied().map(i32::from).absent(Absent::PastEnd, 0);
        let share = i32::from(level).wrapping_mul(i32::from(self.alpha));
        let (from, to) = (line(under), line(ink));
        let sum = from.wrapping_mul(WHOLE).wrapping_add(to.wrapping_sub(from).wrapping_mul(share)).wrapping_add(WHOLE / 2);
        let mixed = usize::try_from(sum.wrapping_div(WHOLE)).ok();
        mixed.and_then(|mixed| self.curved.get(mixed)).copied().absent(Absent::OutOfRange, ink)
    }
}

#[cfg(test)]
mod tests;
