//! 一行ずつの写し。

use super::*;

/// 転送の途中の、転送先の全ての行で同じもの。
pub(super) struct Work<'a> {
    pub(super) source: Source<'a>,
    /// 転送。
    pub(super) transfer: Transfer,
    /// 転送先の面の左上の画素の、転送先の座標。
    pub(super) corner: Point<i32>,
    /// 転送先の矩形のうち面に入る部分。
    pub(super) part: Rect,
}

/// 一度に位置を求めておく列の数。
pub(super) const BLOCK: usize = 64;

impl Work<'_> {
    /// `part` のうち `cut` に入る画素を書く。
    ///
    /// # 契約
    /// - 後: `cut` と `part` の両方に入る画素を、写した転送元の画素にする。キーと同じ画素とほかの画素は変えない @test(transfers_follow_the_pixel_model)
    pub(super) fn region(&self, dst: &mut [u8], plane: Plane, cut: Rect) -> Option<()> {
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
    pub(super) fn straight(&self, dst: &mut [u8], plane: Plane, area: Rect) -> Option<()> {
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
    pub(super) fn column(&self, x: i32) -> Option<usize> {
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
    pub(super) fn line(&self, plane: Plane, y: i32) -> Option<&[u8]> {
        let Transfer { from, to, mirror, .. } = self.transfer;
        let (_, down) = self.transfer.scales(plane.format());
        let high = to.height()?;
        let index = distance(to.top, y)?;
        let index = if mirror.down { high.checked_sub(1)?.checked_sub(index)? } else { index };
        let row = u32::try_from(from.top).ok()?.checked_add(scale_index(down, Along { from: from.height()?, to: high }, index)?)?;
        self.source.bytes.get(usize::try_from(row.checked_mul(self.source.plane.pitch())?).ok()?..)
    }

    /// 転送先の座標 `at` から右へ `count` 個の画素のバイト列。
    pub(super) fn span<'d>(&self, dst: &'d mut [u8], plane: Plane, at: Point<i32>, count: usize) -> Option<&'d mut [u8]> {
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
    pub(super) fn trail(&self, dst: &mut [u8], plane: Plane, cut: Rect) -> Option<()> {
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
pub(super) fn sift<const N: usize>(out: &mut [[u8; N]], line: &[[u8; N]], key: u32) -> Option<()> {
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
pub(super) fn pick_line<const N: usize>(out: &mut [[u8; N]], line: &[u8], columns: &[usize], key: Option<Key>) -> Option<()> {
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
pub(super) fn dye<const N: usize, const M: usize>(out: &mut [[u8; M]], line: &[u8], columns: &[usize], transfer: Transfer) -> Option<()> {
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
