//! 字の並びを一度に描く DrawText の画素と、字ごとの升 (guest/d3dxjoin.golden)。
//!
//! 黒い箱が送り幅をはみ出す字のある並びは、字ごとのテクスチャを使わない。並びの全体を一枚の絵に描き、字ごとに、
//! ペンの位置から字の送り幅の分の列を切り出して、その中の画素の範囲に 1 画素の縁を付けて置く。はみ出した画素は隣の字の升に入る。

use sake_geom::{Point, Size, Span};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::atlas::{BLANK, EDGE, Loaded, Raster, capacity};
use super::glyph::{self, slot};
use super::text::layout::Letter;

/// 一度に描く並び。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Run {
    /// 字の番号。
    pub glyphs: Vec<u16>,
    /// 字ごとのペンの位置。
    pub pens: Vec<i32>,
    /// 字ごとの、詰め幅の無い送り幅。
    pub advances: Vec<i32>,
}

impl Run {
    /// 詰め幅を足した進みの字 `letters` と、送り幅 `own` の並び。
    #[must_use]
    pub fn new(letters: &[Letter], own: &[i32]) -> Self {
        let mut pen = 0_i32;
        let mut pens = Vec::new();
        for letter in letters {
            pens.push(pen);
            pen = pen.saturating_add(letter.advance);
        }
        Self { glyphs: letters.iter().map(|letter| letter.glyph).collect(), pens, advances: own.to_vec() }
    }

    /// 並びを描く絵の幅。
    #[must_use]
    pub fn width(&self) -> i32 {
        self.pens.iter().zip(&self.advances).fold(0, |widest, (pen, advance)| widest.max(pen.saturating_add(*advance)))
    }
}

/// 並びを描いた絵。高さは tmHeight。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Bitmap {
    width: u32,
    height: u32,
    levels: Vec<u8>,
}

impl Bitmap {
    /// 何も描いていない絵。大きさが負か、掛けて溢れれば `None`。
    #[must_use]
    pub fn new(Size { width, height }: Size<i32>) -> Option<Self> {
        let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        let pixels = usize::try_from(width.checked_mul(height)?).ok()?;
        Some(Self { width, height, levels: vec![0; pixels] })
    }

    /// 字 `raster` をペンの位置 `pen` に描く。重なる濃さは足して 255 で止め、絵の外は捨てる。
    ///
    /// # 契約
    /// - 後: 絵の中の画素は元の濃さと字の濃さの和 @test(glyphs_add_up_inside_the_bitmap)
    pub fn draw(&mut self, raster: &Raster, pen: i32) {
        let [_, ascent] = raster.line.map(i32::from);
        let [left, top, right, _] = raster.area;
        let Some(across) = usize::try_from(right.saturating_sub(left)).ok().filter(|across| *across != 0) else { return };
        for (row, levels) in (0..).zip(raster.levels.chunks(across)) {
            let y = ascent.saturating_add(top).saturating_add(row);
            for (column, level) in (0..).zip(levels) {
                let x = pen.saturating_add(left).saturating_add(column);
                if let Some(held) = self.index(x, y).and_then(|index| self.levels.get_mut(index)) {
                    *held = held.saturating_add(*level);
                }
            }
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let x = u32::try_from(x).ok().filter(|x| *x < self.width)?;
        let y = u32::try_from(y).ok().filter(|y| *y < self.height)?;
        usize::try_from(y.checked_mul(self.width)?.checked_add(x)?).ok()
    }

    /// 画素の濃さ。絵の外は 0。
    #[must_use]
    pub fn level(&self, Point { x, y }: Point<i32>) -> u8 {
        self.index(x, y).and_then(|index| self.levels.get(index).copied()).absent(Absent::PastEnd, 0)
    }

    /// 列 `column` の画素のある範囲に縁を付けた左、上、右、下。縁は上下左右の 1 画素で、上だけは絵の上で切る (左は絵の外に出て、描くときの矩形が切る)。画素が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 列の中の画素は全て範囲の縁より内側 @test(a_cell_holds_every_pixel_of_its_columns)
    #[must_use]
    pub fn cell(&self, column: Span<i32>) -> Option<[i32; 4]> {
        let width = i32::try_from(self.width).ok()?;
        let height = i32::try_from(self.height).ok()?;
        let mut found: Option<[i32; 4]> = None;
        for y in 0..height {
            for x in column.start.max(0)..column.start.saturating_add(column.len).min(width) {
                if self.level(Point { x, y }) == 0 {
                    continue;
                }
                found = Some(match found {
                    Some([left, top, right, bottom]) => [left.min(x), top.min(y), right.max(x), bottom.max(y)],
                    None => [x, y, x, y],
                });
            }
        }
        found.map(|[left, top, right, bottom]| [left.saturating_sub(1), top.saturating_sub(1).max(0), right.saturating_add(2), bottom.saturating_add(2)])
    }

    /// 範囲 `area` の画素を、テクスチャの位置 `at` から置くときの書く値。列 `column` の外は書かない。
    #[must_use]
    pub fn texels(&self, area: [i32; 4], column: Span<i32>, at: Point<i32>) -> Vec<([u32; 2], u32)> {
        let [left, top, right, bottom] = area;
        let mut out = Vec::new();
        for y in top..bottom {
            for x in left.max(column.start)..right.min(column.start.saturating_add(column.len)) {
                let level = self.level(Point { x, y });
                let place = [at.x.saturating_add(x.saturating_sub(left)), at.y.saturating_add(y.saturating_sub(top))];
                let inside = |value: i32| u32::try_from(value).ok().filter(|value| *value < EDGE);
                if let (true, Some(column), Some(row)) = (level != 0, inside(place[0]), inside(place[1])) {
                    out.push(([column, row], (u32::from(level) << 24) | BLANK));
                }
            }
        }
        out
    }
}

/// 一度に描く途中の並び。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Joining {
    /// 並び。
    pub run: Run,
    /// 描いた絵。
    pub bitmap: Bitmap,
    /// 絵に描いた字の数。
    pub drawn: u32,
    /// 置いた字の升。
    pub cells: Vec<Loaded>,
    /// tmHeight。
    pub height: u16,
}

impl Joining {
    /// 次に絵に描く字の番号。
    #[must_use]
    pub fn pending(&self) -> Option<u16> {
        self.run.glyphs.get(usize::try_from(self.drawn).ok()?).copied()
    }

    /// 次の字を絵に描く。最初の字で絵を作る。
    pub fn draw(&mut self, raster: &Raster) -> Option<()> {
        let at = usize::try_from(self.drawn).ok()?;
        if at == 0 {
            self.height = raster.line[0];
            self.bitmap = Bitmap::new(Size { width: self.run.width(), height: i32::from(self.height) })?;
        }
        self.bitmap.draw(raster, *self.run.pens.get(at)?);
        self.drawn = self.drawn.checked_add(1)?;
        Some(())
    }

    /// 次に置く升のペンの位置と送り幅。
    #[must_use]
    pub fn next_cell(&self) -> Option<Span<i32>> {
        let at = self.cells.len();
        Some(Span { start: *self.run.pens.get(at)?, len: *self.run.advances.get(at)? })
    }

    /// 升の一辺。
    #[must_use]
    pub fn side(&self) -> u32 {
        glyph::side(glyph::Line { height: self.height, ascent: 0 })
    }
}

/// 一度に描いた並びの升を置くテクスチャと、並びごとの升。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Joined {
    /// 終わりのテクスチャ (0 は無い)。
    pub texture: u32,
    /// 終わりのテクスチャの使った升目の数。
    pub used: u32,
    /// 並びの字の番号ごとの、字の升。
    pub runs: BTreeMap<Vec<u16>, Vec<Loaded>>,
}

impl Joined {
    /// 升の一辺 `side` の次の字に、新しいテクスチャが要るか。
    #[must_use]
    pub fn full(&self, side: u32) -> bool {
        self.texture == 0 || self.used >= capacity(side)
    }

    /// 次の字の升を置き、置いた升と書く画素を返す。画素の無い字は升目を使わない。
    pub fn place(&mut self, joining: &Joining) -> Option<(Loaded, Vec<([u32; 2], u32)>)> {
        let span = joining.next_cell()?;
        let Some(area) = joining.bitmap.cell(span) else { return Some((Loaded::default(), Vec::new())) };
        let [left, top, right, bottom] = area;
        let side = joining.side().cast_signed();
        let [column, row] = slot(self.used).map(|at| at.cast_signed().saturating_mul(side));
        let shift = [side.saturating_sub(span.len) >> 1, side.saturating_sub(i32::from(joining.height)) >> 1];
        let cell = [left.saturating_sub(span.start), top];
        let at = [column.saturating_add(shift[0]).saturating_add(cell[0]), row.saturating_add(shift[1]).saturating_add(cell[1])];
        self.used = self.used.saturating_add(1);
        let size = [right.saturating_sub(left), bottom.saturating_sub(top).min(side)];
        let found = Loaded { texture: self.texture, area: [at[0], at[1], at[0].saturating_add(size[0]), at[1].saturating_add(size[1])], cell };
        Some((found, joining.bitmap.texels(area, span, Point { x: at[0], y: at[1] })))
    }
}

#[cfg(test)]
mod tests;
