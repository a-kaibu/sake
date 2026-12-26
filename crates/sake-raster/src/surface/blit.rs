//! DirectDraw の面の画素の規則: 塗りつぶし、転送 (拡大と縮小、転送元の
//! 色のキー)。
//!
//! ここはゲストのメモリに触れない。呼び出し側が面のメモリから行の帯を読み、ここで画素を書き換え、
//! 書き戻す。規則は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

use sake_num::{Absent, OrAbsent as _};

use super::plane::{Format, Plane, Rect};
use super::tint::{Key, Tint};
use crate::geom::Point;


/// 面の中の矩形 `rect` を生の値 `raw` で塗る (DDBLT_COLORFILL)。値の形式のビットだけをそのまま画素に書く。
///
/// # 契約
/// - 拒む: 矩形が空か面の外にはみ出すか、バイト列が面より短ければ `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 矩形の中の画素だけを値の形式のビットにし、ほかのバイトを変えない @test(fills_change_only_the_rectangle)
pub fn fill(bytes: &mut [u8], plane: Plane, rect: Rect, raw: u32) -> Option<()> {
    if !plane.contains(rect) {
        return None;
    }
    let word = raw.to_le_bytes();
    let pixel = usize::try_from(plane.format().bytes()).ok()?;
    let texel = word.get(..pixel)?;
    let length = usize::try_from(rect.width()?.checked_mul(plane.format().bytes())?).ok()?;
    let left = u32::try_from(rect.left).ok()?;
    for y in u32::try_from(rect.top).ok()?..u32::try_from(rect.bottom).ok()? {
        let at = usize::try_from(plane.offset(Point { x: left, y })?).ok()?;
        for cell in bytes.get_mut(at..at.checked_add(length)?)?.chunks_mut(pixel) {
            cell.copy_from_slice(texel);
        }
    }
    Some(())
}

/// 画素のまとまり (DXT のブロックか YUV の組) のバイトを、矩形 `from` から同じ大きさの矩形 `to` へ写す。
///
/// # 契約
/// - 後: 矩形のまとまりのバイトを写した @test(sake::guests ddblocks::the_default_host_matches_windows)
pub fn copy_units(dst: &mut [u8], plane: Plane, to: Rect, src: &[u8], source: Plane, from: Rect) -> Option<()> {
    if from.size() != to.size() || plane.format() != source.format() || !plane.contains(to) || !source.contains(from) {
        return None;
    }
    let (width, height) = from.size();
    let length = usize::try_from(plane.format().row(width)?).ok()?;
    let [left, top, into, down] = [from.left, from.top, to.left, to.top].map(u32::try_from);
    let (left, top, into, down) = (left.ok()?, top.ok()?, into.ok()?, down.ok()?);
    let unit = plane.format().unit();
    if [left, into, width].iter().any(|across| !across.is_multiple_of(unit.width)) || [top, down].iter().any(|row| !row.is_multiple_of(unit.height)) {
        return None;
    }
    let step = usize::try_from(unit.height).ok()?;
    for y in (0..height).step_by(step) {
        let read = usize::try_from(source.offset(Point { x: left, y: top.checked_add(y)? })?).ok()?;
        let write = usize::try_from(plane.offset(Point { x: into, y: down.checked_add(y)? })?).ok()?;
        dst.get_mut(write..write.checked_add(length)?)?.copy_from_slice(src.get(read..read.checked_add(length)?)?);
    }
    Some(())
}

/// 拡大か縮小の、転送先の番号から転送元の番号への写像の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// 8・16・32 ビットの横。
    Across,
    /// 8・16・32 ビットの縦。拡大の誤差の始まりだけが横と違う。
    Down,
    /// 24 ビットの面、鏡映、重なる面の中の拡大と縮小: i×元÷先 の切り捨て。
    Floor,
    /// 表示装置。拡大は両端の画素の真ん中を合わせ、縮小は画素の真ん中のある画素を採る。真ん中が境にちょうど当たれば、
    /// 縮小の比が整数なら後、ほかは前の画素 (実機: guest/ddscale.golden)。
    Device,
    /// 表示装置が A4R4G4B4 から別の形式へ写すとき。境に当たれば後の画素 (実機: guest/ddscale.golden)。
    DeviceAlpha,
    /// 表示装置の、一つの面の中の重なる縦の拡大。横も縦も、最後の画素だけが一つ前の画素から来る (実機: guest/ddwithin.golden)。
    DeviceOver,
    /// 画素の真ん中のある画素。真ん中が境にちょうど当たれば前の画素 (実機: guest/ddprimary.golden)。
    Middle,
}

/// 転送元と転送先の、一方の向きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Along {
    /// 転送元。
    pub from: u32,
    /// 転送先。
    pub to: u32,
}

/// 拡大か縮小の写像。転送先の番号 `i` の画素が、転送元のどの画素から来るか。
///
/// 実機の規則 (kikizake dd8 の stretchx・stretchy: 1 から 9 画素を 1 から 20 画素へ、全ての形式):
/// 誤差を e として (e + i×元) ÷ 先 の切り捨て。e は、等倍と [`Scale::Floor`] なら 0、拡大なら横は
/// (元−1)÷2・縦は 元÷2、縮小なら ((元÷先)÷2)×先 + 先÷2 (どの割り算も切り捨て)。
///
/// # 契約
/// - 拒む: どちらかが 0 か、`i` が転送先の大きさ以上なら `None`。[`Scale::DeviceOver`] で転送元が 1 画素なら `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい)。等倍なら `i` @kani(ddraw_scaled_pixels_stay_in_the_source) @test(transfers_repeat_pixels)
#[must_use]
pub fn scale_index(scale: Scale, Along { from, to }: Along, i: u32) -> Option<u32> {
    if i >= to {
        return None;
    }
    let last = from.checked_sub(1)?;
    if from == to {
        return Some(i);
    }
    let error = match scale {
        Scale::Floor => 0,
        Scale::Across if from < to => last.checked_div(2)?,
        Scale::Down if from < to => from.checked_div(2)?,
        Scale::Device => return device_index(from, to, i, false),
        Scale::DeviceAlpha => return device_index(from, to, i, true),
        Scale::DeviceOver => {
            let index = device_index(from, to, i, false)?;
            return if index == last { index.checked_sub(1) } else { Some(index) };
        }
        Scale::Middle => {
            let middle = u64::from(i).checked_mul(2)?.checked_add(1)?.checked_mul(u64::from(from))?;
            let index = middle.checked_sub(1)?.checked_div(u64::from(to).checked_mul(2)?)?;
            return Some(u32::try_from(index).ok()?.min(last));
        }
        Scale::Across | Scale::Down => from.checked_div(to)?.checked_div(2)?.checked_mul(to)?.checked_add(to.checked_div(2)?)?,
    };
    let index = u64::from(i).checked_mul(u64::from(from))?.checked_add(u64::from(error))?.checked_div(u64::from(to))?;
    Some(u32::try_from(index).ok()?.min(last))
}

/// 表示装置の写像。`late` は、境に当たった画素をいつも後にするか。
///
/// # 契約
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい) @kani(ddraw_scaled_pixels_stay_in_the_source) @test(sake::guests ddscale::the_default_host_matches_windows)
fn device_index(from: u32, to: u32, i: u32, late: bool) -> Option<u32> {
    let last = from.checked_sub(1)?;
    // 拡大の歩みは、端の画素から端の画素まで。
    let (rise, run) = if from < to { (last, to.checked_sub(1)?) } else { (from, to) };
    let middle = u64::from(i).checked_mul(2)?.checked_add(1)?.checked_mul(u64::from(rise))?;
    let whole = u64::from(run).checked_mul(2)?;
    let index = u32::try_from(middle.checked_div(whole)?).ok()?;
    // 割り切れない歩みは切り捨てた値で持たれるので、境に当たる画素は前になる。
    let early = !late && middle.checked_rem(whole)? == 0 && rise.checked_rem(run)? != 0;
    Some(if early { index.checked_sub(1)? } else { index }.min(last))
}

/// 転送元の矩形を鏡に映す向き。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mirror {
    /// 左右 (DDBLTFX_MIRRORLEFTRIGHT)。
    pub across: bool,
    /// 上下 (DDBLTFX_MIRRORUPDOWN)。
    pub down: bool,
}

/// 同じ面の中の転送が、転送元の写しからの転送と違うところ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Within {
    /// 転送先の矩形の左に余分に書く画素の数 (3 まで)。
    pub extra: u8,
    /// 拡大と縮小を [`Scale::Floor`] でする。
    pub floor: bool,
}

/// 同じ面の中の、`from` から `to` への転送の違い。`plain` はキーも鏡映も無い転送。
///
/// 実機の規則 (kikizake dd8 の overlap8・ddraw の overlapstretch): 重なる矩形の拡大と縮小は [`Scale::Floor`]。
/// 8 ビットの面で、右へ (下へは動かず) ずらす重なる等倍の転送は、転送元の右端が 4 の倍数で幅が 4 以上なら、
/// 動かす幅を 4 で割った余りの数だけ、転送先の左の画素も書く。
///
/// # 契約
/// - 後: 重ならなければ違いは無い。余分な画素は 3 つまでで、8 ビットの等倍の `plain` な転送にだけある。拡大と縮小の違いは重なるときにだけある @kani(ddraw_overlaps_differ_only_when_they_share_pixels) @test(overlaps_change_only_what_windows_changes)
#[must_use]
pub fn within(format: Format, from: Rect, to: Rect, plain: bool) -> Within {
    const NONE: Within = Within { extra: 0, floor: false };
    if from.overlap(to).is_none() {
        return NONE;
    }
    if from.size() != to.size() {
        return Within { extra: 0, floor: true };
    }
    let aligned = from.right.trailing_zeros() >= 2 && from.size().0 >= 4;
    let across = distance(from.left, to.left).absent(Absent::OutOfRange, 0);
    if format != Format::Indexed8 || !plain || !aligned || to.top > from.top {
        return NONE;
    }
    Within { extra: across.to_le_bytes()[0] & 3, floor: false }
}

/// 一つの転送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// 転送元の矩形。
    pub from: Rect,
    /// 転送先の矩形。
    pub to: Rect,
    /// 転送元の色のキー (当たる画素は書かない)。
    pub key: Option<Key>,
    /// 鏡映。
    pub mirror: Mirror,
    /// 同じ面の中の転送の違い ([`within`])。違う面なら既定。
    pub within: Within,
    /// 拡大と縮小をするもの。
    pub means: Means,
    /// 形式の変換。無ければ画素のビットをそのまま写す。
    pub tint: Option<Tint>,
}

/// 転送をするもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Means {
    /// CPU (DirectDraw のソフトウェアの転送)。
    #[default]
    Processor,
    /// 表示装置 ([`Scale::Device`])。
    Device,
    /// 表示装置が A4R4G4B4 から別の形式へ写すとき ([`Scale::DeviceAlpha`])。
    DeviceAlpha,
    /// 表示装置の、一つの面の中の重なる縦の拡大 ([`Scale::DeviceOver`])。
    DeviceOver,
    /// 主面のウィンドウへの写し ([`Scale::Middle`])。
    Window,
}

impl Transfer {
    /// キーも鏡映も無い転送。
    ///
    /// # 契約
    /// - 後: `from` から `to` への、キー・鏡映・同じ面の中の違いの無い転送 @test(transfers_repeat_pixels)
    #[must_use]
    pub fn plain(from: Rect, to: Rect) -> Transfer {
        Transfer { from, to, key: None, mirror: Mirror::default(), within: Within::default(), means: Means::Processor, tint: None }
    }

    /// 形式 `format` の面での、横と縦の写像の種類。
    ///
    /// # 契約
    /// - 後: 表示装置ならその写像。CPU なら、24 ビットの面、どちらかの鏡映、重なる面の中の拡大と縮小なら両方 [`Scale::Floor`]、ほかは横と縦 @test(transfers_follow_the_pixel_model)
    const fn scales(&self, format: Format) -> (Scale, Scale) {
        match self.means {
            Means::Processor => {}
            Means::Device => return (Scale::Device, Scale::Device),
            Means::DeviceAlpha => return (Scale::DeviceAlpha, Scale::DeviceAlpha),
            Means::DeviceOver => return (Scale::DeviceOver, Scale::DeviceOver),
            Means::Window => return (Scale::Middle, Scale::Middle),
        }
        if format.bytes() == 3 || self.mirror.across || self.mirror.down || self.within.floor {
            (Scale::Floor, Scale::Floor)
        } else {
            (Scale::Across, Scale::Down)
        }
    }
}

/// 転送元の画素。
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// 画素のバイト列。
    pub bytes: &'a [u8],
    /// 画素の並び。
    pub plane: Plane,
    /// `bytes` のすぐ前の 3 バイト。転送先の左に余分に書く画素だけが読む。
    pub lead: [u8; 3],
}

/// 転送の途中の、転送先の全ての行で同じもの。
struct Work<'a> {
    source: Source<'a>,
    /// 転送。
    transfer: Transfer,
    /// 転送先の面の左上の画素の、転送先の座標。
    corner: Point<i32>,
    /// 転送先の矩形のうち面に入る部分。
    part: Rect,
}

/// 一度に位置を求めておく列の数。
const BLOCK: usize = 64;

impl Work<'_> {
    /// `part` のうち `cut` に入る画素を書く。
    ///
    /// # 契約
    /// - 後: `cut` と `part` の両方に入る画素を、写した転送元の画素にする。キーと同じ画素とほかの画素は変えない @test(transfers_follow_the_pixel_model)
    fn region(&self, dst: &mut [u8], plane: Plane, cut: Rect) -> Option<()> {
        let Some(area) = self.part.overlap(cut) else { return Some(()) };
        let Transfer { from, to, key, mirror, within: _, means: _, tint } = self.transfer;
        let plain = tint.is_none() && !matches!(key, Some(Key::Color { .. }));
        if plain && from.width()? == to.width()? && !mirror.across {
            // 横が等倍で鏡映も無ければ、列は転送元の行に続けて並ぶ。
            return self.straight(dst, plane, area);
        }
        let mut columns = [0; BLOCK];
        let mut left = area.left;
        while left < area.right {
            let count = usize::try_from(distance(left, area.right)?).ok()?.min(BLOCK);
            let columns = columns.get_mut(..count)?;
            for (column, x) in columns.iter_mut().zip(left..) {
                *column = self.column(x)?;
            }
            for y in area.top..area.bottom {
                let line = self.line(plane, y)?;
                let out = self.span(dst, plane, Point { x: left, y }, count)?;
                match (self.source.plane.format().bytes(), plane.format().bytes(), plain) {
                    (1, _, true) => pick_line::<1>(out.as_chunks_mut().0, line, columns, key)?,
                    (2, _, true) => pick_line::<2>(out.as_chunks_mut().0, line, columns, key)?,
                    (3, _, true) => pick_line::<3>(out.as_chunks_mut().0, line, columns, key)?,
                    (_, _, true) => pick_line::<4>(out.as_chunks_mut().0, line, columns, key)?,
                    (1, 2, false) => dye::<1, 2>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                    (1, _, false) => dye::<1, 4>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                    (2, 2, false) => dye::<2, 2>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                    (2, _, false) => dye::<2, 4>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                    (_, 2, false) => dye::<4, 2>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                    (_, _, false) => dye::<4, 4>(out.as_chunks_mut().0, line, columns, self.transfer)?,
                }
            }
            left = left.checked_add(i32::try_from(count).ok()?)?;
        }
        Some(())
    }

    /// 横が等倍で鏡映の無い転送の、`area` の画素を書く。
    ///
    /// # 契約
    /// - 後: `area` の画素を、続いて並ぶ転送元の画素にする。キーと同じ画素は変えない @test(transfers_follow_the_pixel_model)
    fn straight(&self, dst: &mut [u8], plane: Plane, area: Rect) -> Option<()> {
        let count = usize::try_from(area.width()?).ok()?;
        let start = self.column(area.left)?;
        let key = self.transfer.key.and_then(|key| match key {
            Key::Whole(key) => Some(key),
            Key::Color { .. } => None,
        });
        for y in area.top..area.bottom {
            let out = self.span(dst, plane, Point { x: area.left, y }, count)?;
            let line = self.line(plane, y)?.get(start..start.checked_add(out.len())?)?;
            match (key, plane.format().bytes()) {
                (None, _) => out.copy_from_slice(line),
                (Some(key), 1) => sift::<1>(out.as_chunks_mut().0, line.as_chunks().0, key)?,
                (Some(key), 2) => sift::<2>(out.as_chunks_mut().0, line.as_chunks().0, key)?,
                (Some(key), 3) => sift::<3>(out.as_chunks_mut().0, line.as_chunks().0, key)?,
                (Some(key), _) => sift::<4>(out.as_chunks_mut().0, line.as_chunks().0, key)?,
            }
        }
        Some(())
    }

    /// 転送先の列 `x` の、転送元の行の中のバイトの位置。
    ///
    /// # 契約
    /// - 後: [`Transfer::scales`] の横の写像の列の位置 @test(transfers_follow_the_pixel_model)
    fn column(&self, x: i32) -> Option<usize> {
        let Transfer { from, to, mirror, .. } = self.transfer;
        let format = self.source.plane.format();
        let (across, _) = self.transfer.scales(format);
        let wide = to.width()?;
        let index = distance(to.left, x)?;
        let index = if mirror.across { wide.checked_sub(1)?.checked_sub(index)? } else { index };
        let column = u32::try_from(from.left).ok()?.checked_add(scale_index(across, Along { from: from.width()?, to: wide }, index)?)?;
        usize::try_from(column.checked_mul(format.bytes())?).ok()
    }

    /// 転送先の行 `y` へ写す転送元の行から後のバイト列。
    ///
    /// # 契約
    /// - 後: [`Transfer::scales`] の縦の写像の行から後 @test(transfers_follow_the_pixel_model)
    fn line(&self, plane: Plane, y: i32) -> Option<&[u8]> {
        let Transfer { from, to, mirror, .. } = self.transfer;
        let (_, down) = self.transfer.scales(plane.format());
        let high = to.height()?;
        let index = distance(to.top, y)?;
        let index = if mirror.down { high.checked_sub(1)?.checked_sub(index)? } else { index };
        let row = u32::try_from(from.top).ok()?.checked_add(scale_index(down, Along { from: from.height()?, to: high }, index)?)?;
        self.source.bytes.get(usize::try_from(row.checked_mul(self.source.plane.pitch())?).ok()?..)
    }

    /// 転送先の座標 `at` から右へ `count` 個の画素のバイト列。
    fn span<'d>(&self, dst: &'d mut [u8], plane: Plane, at: Point<i32>, count: usize) -> Option<&'d mut [u8]> {
        let first = plane.offset(Point { x: distance(self.corner.x, at.x)?, y: distance(self.corner.y, at.y)? })?;
        let first = usize::try_from(first).ok()?;
        let length = count.checked_mul(usize::try_from(plane.format().bytes()).ok()?)?;
        dst.get_mut(first..first.checked_add(length)?)
    }

    /// 転送先の矩形の左の余分な画素のうち `cut` に入るものを書く。
    ///
    /// 実機の規則 (kikizake dd8 の overlap8front・overlap8padpoke): 余分な画素は、動かす前の位置の番地のバイト。
    /// 行の左端を越えれば前の行の余りを読む。
    ///
    /// # 契約
    /// - 後: 矩形の左の [`Within::extra`] 個の画素のうち `cut` と面に入るものを、動かす前の番地のバイトにする @test(transfers_follow_the_pixel_model)
    fn trail(&self, dst: &mut [u8], plane: Plane, cut: Rect) -> Option<()> {
        let Transfer { from, to, key: _, mirror: _, within: Within { extra, floor: _ }, means: _, tint: _ } = self.transfer;
        let shifted = Rect { left: to.left.checked_sub(i32::from(extra))?, right: to.left, ..to };
        let bounds = plane.bounds().moved(self.corner)?;
        let Some(area) = shifted.overlap(cut).and_then(|area| area.overlap(bounds)) else { return Some(()) };
        for y in area.top..area.bottom {
            let row = u32::try_from(from.top).ok()?.checked_add(distance(to.top, y)?)?;
            for x in area.left..area.right {
                let behind = usize::try_from(distance(x, to.left)?).ok()?;
                let first = usize::try_from(row.checked_mul(self.source.plane.pitch())?.checked_add(u32::try_from(from.left).ok()?)?).ok()?;
                let byte = match first.checked_sub(behind) {
                    Some(at) => *self.source.bytes.get(at)?,
                    None => *self.source.lead.get(self.source.lead.len().checked_add(first)?.checked_sub(behind)?)?,
                };
                plane.put(dst, Point { x: distance(self.corner.x, x)?, y: distance(self.corner.y, y)? }, u32::from(byte))?;
            }
        }
        Some(())
    }
}

/// 続いて並ぶ転送元の画素 `line` を、キーと同じ画素を除いて `out` へ写す。
///
/// # 契約
/// - 後: キーと同じ画素を除いて、同じ番号の画素を写した @test(transfers_follow_the_pixel_model)
fn sift<const N: usize>(out: &mut [[u8; N]], line: &[[u8; N]], key: u32) -> Option<()> {
    let word = key.to_le_bytes();
    let key = word.first_chunk::<N>()?;
    for (cell, texel) in out.iter_mut().zip(line) {
        if key != texel {
            *cell = *texel;
        }
    }
    Some(())
}

/// 転送元の行 `line` の `columns` の位置の画素を、順に `out` へ写す。
///
/// # 契約
/// - 後: キーと同じ画素を除いて写した @test(transfers_follow_the_pixel_model)
fn pick_line<const N: usize>(out: &mut [[u8; N]], line: &[u8], columns: &[usize], key: Option<Key>) -> Option<()> {
    let word = key.and_then(|key| match key {
        Key::Whole(key) => Some(key.to_le_bytes()),
        Key::Color { .. } => None,
    });
    let key = word.as_ref().and_then(|word| word.first_chunk::<N>());
    for (cell, column) in out.iter_mut().zip(columns) {
        let texel = line.get(*column..)?.first_chunk::<N>()?;
        if key != Some(texel) {
            *cell = *texel;
        }
    }
    Some(())
}

/// 転送元の行 `line` の `columns` の位置の画素を、順に [`Transfer::tint`] で変えて `out` へ書く。
///
/// # 契約
/// - 後: キーの当たる画素を除いて、変えた画素を書いた @test(sake::guests ddcross::the_default_host_matches_windows) @test(sake::guests ddscale::the_default_host_matches_windows)
fn dye<const N: usize, const M: usize>(out: &mut [[u8; M]], line: &[u8], columns: &[usize], transfer: Transfer) -> Option<()> {
    for (cell, column) in out.iter_mut().zip(columns) {
        let texel = line.get(*column..)?.first_chunk::<N>()?;
        let mut word = [0; 4];
        word.first_chunk_mut::<N>()?.copy_from_slice(texel);
        let raw = u32::from_le_bytes(word);
        if transfer.key.is_some_and(|key| key.drops(raw)) {
            continue;
        }
        let made = match transfer.tint {
            Some(tint) => tint.apply(raw),
            None => raw,
        };
        *cell = *made.to_le_bytes().first_chunk::<M>()?;
    }
    Some(())
}

/// 転送元の矩形を転送先の矩形へ [`scale_index`] の規則で写した画のうち、面に入る部分だけを書く。面の左上の画素は、転送先の座標の
/// `corner` にある。転送先の矩形は面よりどれだけ大きくても (画面の外へ出ても) よく、面の外の画素は計算しない。
///
/// # 契約
/// - 拒む: 変換も無いのに画素のバイト数が違う、転送元の矩形が面の外、転送先の矩形が空なら何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(a_part_of_a_transfer_matches_the_whole)
/// - 後: 面の各画素のうち転送先の矩形 (と [`Within::extra`] の画素) に入るものは、矩形の全体へ写したときと同じ画素。色のキーと同じ画素、クリップの矩形の外、転送先の矩形の外は変えない @test(a_part_of_a_transfer_matches_the_whole) @test(transfers_follow_the_pixel_model)
pub fn stretch(dst: &mut [u8], plane: Plane, corner: Point<i32>, source: Source<'_>, transfer: Transfer, clip: Option<&[Rect]>) -> Option<()> {
    let Transfer { from, to, key: _, mirror: _, within: _, means: _, tint } = transfer;
    if tint.is_none() && plane.format().bytes() != source.plane.format().bytes() || !source.plane.contains(from) {
        return None;
    }
    to.width()?;
    to.height()?;
    let bounds = plane.bounds().moved(corner)?;
    // 転送先の矩形が面の外でも、左の余分な画素は面に入りうる。
    let part = to.overlap(bounds).absent(Absent::NotFound, Rect { right: to.left, ..to });
    let work = Work { source, transfer, corner, part };
    match clip {
        None => {
            work.region(dst, plane, bounds)?;
            work.trail(dst, plane, bounds)?;
        }
        // クリップの矩形があるとき、どれかに入る画素だけを写す (実機: ddclip)。重なる矩形は同じ画素を同じ値で書き直すだけ。
        Some(rects) => {
            for rect in rects {
                work.region(dst, plane, *rect)?;
                work.trail(dst, plane, *rect)?;
            }
        }
    }
    Some(())
}

/// 座標 `from` から `to` までの隔たり。
///
/// # 契約
/// - 拒む: `to` が `from` より小さければ `None` @kani(ddraw_distances_cover_every_coordinate)
/// - 後: `to` - `from` (32 ビットの全ての座標の組で正しい) @kani(ddraw_distances_cover_every_coordinate)
pub(super) const fn distance(from: i32, to: i32) -> Option<u32> {
    if to < from { None } else { Some(to.abs_diff(from)) }
}

/// 矩形の中の 32 ビットの画素の上の 8 ビットを 0 にする。
///
/// # 契約
/// - 後: 矩形の中の画素の上の 8 ビットは 0。色と、矩形の外は変えない @test(high_bits_are_cleared_only_in_the_rectangle)
pub fn clear_high_bits(bytes: &mut [u8], plane: Plane, rect: Rect) -> Option<()> {
    if !plane.contains(rect) {
        return None;
    }
    let columns = u32::try_from(rect.left).ok()?..u32::try_from(rect.right).ok()?;
    let rows = u32::try_from(rect.top).ok()?..u32::try_from(rect.bottom).ok()?;
    if plane.format().is_flat() && plane.format().bytes() == 4 {
        // 画素を一つずつ番地から引くと画面の大きさの矩形で重いので、行ごとに上の 1 バイトだけを消す。
        let length = usize::try_from(plane.format().row(columns.end.checked_sub(columns.start)?)?).ok()?;
        for y in rows {
            let start = usize::try_from(plane.offset(Point { x: columns.start, y })?).ok()?;
            for [_, _, _, high] in bytes.get_mut(start..start.checked_add(length)?)?.as_chunks_mut::<4>().0 {
                *high = 0;
            }
        }
        return Some(());
    }
    for y in rows {
        for x in columns.clone() {
            let color = plane.get(bytes, Point { x, y })? & 0x00FF_FFFF;
            plane.put(bytes, Point { x, y }, color)?;
        }
    }
    Some(())
}
