//! 灰色の源を、形式を指定せず (か索引の形式で) BMP に書くときのパレット。
//!
//! 全て Windows 実機 (guest/wicencgraybmp.golden) で測った。
//! - パレットは源の絵の全体に現れた値を、現れた順に並べたもの。矩形で一部を書いても全体から作る。
//! - 書き出す深さは白黒が 1、2・4 ビットの灰色が 4。8 ビットの索引を指定すればどれも 8。
//! - 8 ビットの灰色は、近い色が並ぶパレットで Windows が別の番号を選ぶので、番号の選び方を測るまで止まる。

use sake_image::{Depth, Format, Rect};
use sake_save::Save;
use sake_winapi::step::{Halt, Step};

use super::convert::{Convert, unmeasured};
use crate::encoder::asking::{Next, State, Stepped, Wanted};
use crate::encoder::{Chosen, Draft};

/// 源の全体を読んで見つけた灰色の値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Grays {
    /// 読んだ源。
    source: u32,
    /// 値の深さ。
    depth: Depth,
    /// 現れた順の値。
    values: Vec<u8>,
}

/// 灰色の形式の一画素の深さ。
const fn depth_of(format: Format) -> Option<Depth> {
    match format {
        Format::BlackWhite => Some(Depth::One),
        Format::Gray2 => Some(Depth::Two),
        Format::Gray4 => Some(Depth::Four),
        Format::Gray8 => Some(Depth::Eight),
        Format::Gray16
        | Format::Bgr555
        | Format::Bgr565
        | Format::Bgr24
        | Format::Rgb24
        | Format::Bgr32
        | Format::Bgra32
        | Format::Pbgra32
        | Format::Rgb32
        | Format::Rgba32
        | Format::Prgba32
        | Format::Rgb48
        | Format::Rgba64
        | Format::Cmyk32
        | Format::Alpha8
        | Format::Index(_) => None,
    }
}

/// 一画素のビット数。
const fn bits(depth: Depth) -> u8 {
    match depth {
        Depth::One => 1,
        Depth::Two => 2,
        Depth::Four => 4,
        Depth::Eight => 8,
    }
}

/// 一バイトに入る画素の数。
const fn each(depth: Depth) -> u8 {
    match depth {
        Depth::One => 8,
        Depth::Two => 4,
        Depth::Four => 2,
        Depth::Eight => 1,
    }
}

/// 一番大きい値。
const fn most(depth: Depth) -> u8 {
    match depth {
        Depth::One => 1,
        Depth::Two => 3,
        Depth::Four => 15,
        Depth::Eight => u8::MAX,
    }
}

/// 値一つ分の濃さ (一番大きい値が 255)。
const fn step(depth: Depth) -> u32 {
    match depth {
        Depth::One => 255,
        Depth::Two => 85,
        Depth::Four => 17,
        Depth::Eight => 1,
    }
}

/// 左から `place` 番目の画素を右端へ持ってくるまでに左へ回すビット数。
fn turns(depth: Depth, place: u8) -> u32 {
    u32::from(place.wrapping_add(1).wrapping_mul(bits(depth)))
}

/// 一行 `line` の左から `width` 個の画素の値。
fn samples(line: &[u8], depth: Depth, width: u32) -> impl Iterator<Item = u8> {
    line.iter().flat_map(move |&byte| (0..each(depth)).map(move |place| byte.rotate_left(turns(depth, place)) & most(depth))).take(sake_num::host_len(width))
}

/// 幅 `width` の行の並び `data` (`height` 行) に現れる値を、現れた順に。
fn found(data: &[u8], depth: Depth, (width, height): (u32, u32)) -> Vec<u8> {
    let mut values = Vec::new();
    // 高さが 0 なら行も値も無い。
    let Some(stride) = data.len().checked_div(sake_num::host_len(height)).filter(|stride| *stride != 0) else { return values };
    for value in data.chunks_exact(stride).flat_map(|line| samples(line, depth, width)) {
        if !values.contains(&value) {
            values.push(value);
        }
    }
    values
}

/// 源の画素の値を、`values` の中の番号にして詰める。
#[derive(Debug)]
pub(super) struct Numbering {
    values: Vec<u8>,
    from: Depth,
    to: Depth,
}

impl Numbering {
    /// 幅 `width` の一行 `line` を番号の行 `out` にする。
    ///
    /// # 契約
    /// - 拒む: `values` に無い値は止まる
    /// - 後: 左の画素を上の桁にした番号の並び。白黒を値の順の 1 ビットにするときは、行の余りのビットも源のまま @test(a_row_is_numbered_in_order_of_appearance) @test(black_and_white_rows_keep_their_spare_bits)
    pub(super) fn row(&self, width: u32, line: &[u8], out: &mut [u8]) -> Result<(), Halt> {
        if self.from == Depth::One && self.to == Depth::One && (0..=u8::MAX).zip(&self.values).all(|(number, &value)| number == value) {
            out.iter_mut().zip(line).for_each(|(to, &from)| *to = from);
            return Ok(());
        }
        let per = usize::from(each(self.to));
        out.fill(0);
        for (at, value) in samples(line, self.from, width).enumerate() {
            let number = self.values.iter().position(|&known| known == value).and_then(|number| u8::try_from(number).ok()).ok_or_else(unmeasured)?;
            let place = at.checked_rem(per).and_then(|place| u8::try_from(place).ok()).ok_or_else(unmeasured)?;
            let byte = at.checked_div(per).and_then(|byte| out.get_mut(byte)).ok_or_else(unmeasured)?;
            *byte |= number.rotate_right(turns(self.to, place));
        }
        Ok(())
    }
}

/// `to` が索引の BMP で、`from` が灰色の源なら、源のビット数と書き出すビット数。
fn indexing(from: Format, to: Chosen) -> Option<(Depth, Depth)> {
    let Chosen::Bmp(pixel) = to else { return None };
    let depth = match pixel.bits() {
        1 => Depth::One,
        4 => Depth::Four,
        8 => Depth::Eight,
        _ => return None,
    };
    pixel.indexed().then_some(())?;
    let from = depth_of(from)?;
    (from != Depth::Eight).then_some((from, depth))
}

/// 灰色の源を索引の BMP `to` に書く読み替え。そうでない組は `None`。
///
/// # 契約
/// - 拒む: 測っていない深さと、色が深さに入りきらないものは止まる
/// - 後: 調べた値の番号にする読み替え @test(sake::guests wicencgraybmp::the_default_host_matches_windows)
pub(super) fn numbering(from: Format, to: Chosen, grays: Option<&Grays>) -> Option<Result<Convert, Halt>> {
    let (from, to) = indexing(from, to)?;
    let natural = if from == Depth::Two { Depth::Four } else { from };
    let measured = grays.filter(|grays| (to == natural || to == Depth::Eight) && grays.values.len() <= usize::from(most(to)).saturating_add(1));
    Some(measured.map(|grays| Convert::Numbered(Numbering { values: grays.values.clone(), from, to })).ok_or_else(unmeasured))
}

/// この呼び出しの前に源の全体を読むか。
///
/// # 契約
/// - 拒む: 向きを変える源、別の源から作ったパレット、SetPalette したパレットは止まる
/// - 後: 灰色の源を索引の BMP に初めて書くときだけ真 @test(sake::guests wicencgraybmp::the_default_host_matches_windows)
pub(super) fn surveys(draft: &Draft, (source, from): (u32, Format), to: Chosen, turned: bool) -> Result<bool, Halt> {
    if indexing(from, to).is_none() {
        return Ok(false);
    }
    match &draft.grays {
        Some(grays) if grays.source == source && !turned => Ok(false),
        None if draft.colors.is_empty() && !turned => Ok(true),
        Some(_) | None => Err(unmeasured()),
    }
}

/// 源の全体 `rect` を読む頼み。
pub(super) const fn survey(source: u32, rect: Rect, next: Next) -> Stepped {
    Ok(Step::Ask(Wanted::Row { source, rect }, next))
}

/// 読んだ源の全体 `data` の値を覚える。
pub(super) fn surveyed(state: &mut State<'_>, (encoder, source): (u32, u32), (from, size): (Format, (u32, u32)), data: &[u8]) -> Result<(), Halt> {
    let depth = depth_of(from).ok_or_else(unmeasured)?;
    let draft = state.encoding(encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| unmeasured())?;
    draft.grays = Some(Grays { source, depth, values: found(data, depth, size) });
    Ok(())
}

impl Grays {
    /// 値を灰色の濃さにした、不透明な色の並び (ARGB)。
    ///
    /// # 契約
    /// - 後: 一番大きい値が白 @test(a_row_is_numbered_in_order_of_appearance)
    pub(super) fn colors(&self) -> Vec<u32> {
        self.values.iter().map(|&value| 0xFF00_0000 | u32::from(value).saturating_mul(step(self.depth)).saturating_mul(0x0001_0101)).collect()
    }
}

#[cfg(test)]
mod tests;
