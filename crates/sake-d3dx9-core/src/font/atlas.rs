//! 読み込んだ字と、字を置いたテクスチャ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::glyph::{self, Line, Outline, Placed};
use super::joined::Joined;
use super::text::layout::Shaped;

/// 字のテクスチャの一辺。
pub const EDGE: u32 = 256;
/// 字の無い画素 (透明な白)。
pub const BLANK: u32 = 0x00FF_FFFF;

/// 読み込んだ一字。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Loaded {
    /// テクスチャ (0 は画素の無い字)。
    pub texture: u32,
    /// テクスチャの上の左上右下。
    pub area: [i32; 4],
    /// ペンの位置と行の上端から箱の左上まで。
    pub cell: [i32; 2],
}

/// 一つのフォントの字。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Atlas {
    /// 作った順のテクスチャ。
    pub textures: Vec<u32>,
    /// 字を一つずつ置く終わりのテクスチャ (0 は無い)。
    pub texture: u32,
    /// 並びを一度に描いた字。
    pub joined: Joined,
    /// 字の番号ごとの読み込んだ字。
    pub loaded: BTreeMap<u16, Loaded>,
    /// 終わりのテクスチャの使った升目の数。
    pub used: u32,
}

/// 一字の画素と寸法。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Raster {
    /// 黒い箱の幅と高さ。
    pub size: [u16; 2],
    /// 原点から黒い箱の左端と上端まで (上端は上が正)。
    pub origin: [i16; 2],
    /// tmHeight と tmAscent。
    pub line: [u16; 2],
    /// 画素の範囲の左上右下 (基線のペンの位置が原点、下が正)。
    pub area: [i32; 4],
    /// 行ごとの濃さ。
    pub levels: Vec<u8>,
}

impl Raster {
    /// 画素のある字か。
    #[must_use]
    pub const fn inked(&self) -> bool {
        !self.levels.is_empty()
    }

    const fn outline(&self) -> Outline {
        let [width, height] = self.size;
        let [left, top] = self.origin;
        Outline { width, height, left, top }
    }

    const fn line(&self) -> Line {
        let [height, ascent] = self.line;
        Line { height, ascent }
    }
}

/// 升目の一辺 `side` のテクスチャに置ける字の数。
#[must_use]
pub fn capacity(side: u32) -> u32 {
    let across = EDGE.checked_div(side).absent(Absent::DividedByZero, 0);
    across.saturating_mul(across)
}

impl Atlas {
    /// 次の字に新しいテクスチャが要るか。
    #[must_use]
    pub fn full(&self, raster: &Raster) -> bool {
        self.texture == 0 || (raster.inked() && self.used >= capacity(glyph::side(raster.line())))
    }

    /// テクスチャを足す。
    pub fn grow(&mut self, texture: u32) {
        self.textures.push(texture);
        self.texture = texture;
        self.used = 0;
    }

    /// 並びを一度に描いた字のテクスチャを足す。
    pub fn grow_joined(&mut self, texture: u32) {
        self.textures.push(texture);
        self.joined.texture = texture;
        self.joined.used = 0;
    }

    /// 字 `index` を終わりのテクスチャの次の升目に置いて覚え、置いた所を返す。画素の無い字は升目を使わない。
    pub fn place(&mut self, index: u16, raster: &Raster) -> Option<(u32, Placed)> {
        let texture = Some(self.texture).filter(|texture| *texture != 0)?;
        if !raster.inked() {
            self.loaded.insert(index, Loaded::default());
            return None;
        }
        let placed = glyph::placed(raster.outline(), raster.line(), self.used);
        self.used = self.used.saturating_add(1);
        let [x, y] = placed.at;
        let [width, height] = placed.size;
        let area = [x, y, x.saturating_add(width), y.saturating_add(height)];
        self.loaded.insert(index, Loaded { texture, area, cell: placed.cell });
        Some((texture, placed))
    }
}

impl Atlas {
    /// `shaped` の字ごとの読み込んだ字。`joined` は並びごとの、一度に描いたか。
    #[must_use]
    pub fn letters(&self, shaped: &Shaped, joined: &[bool]) -> Vec<Option<Loaded>> {
        let mut out = Vec::new();
        for (span, joined) in shaped.spans.iter().zip(joined) {
            let letters = shaped.letters.get(span.first..span.end).absent_default(Absent::PastEnd);
            if *joined {
                let glyphs: Vec<u16> = letters.iter().map(|letter| letter.glyph).collect();
                let cells = self.joined.runs.get(&glyphs);
                out.extend((0..letters.len()).map(|at| cells.and_then(|cells| cells.get(at).copied())));
            } else {
                out.extend(letters.iter().map(|letter| self.loaded.get(&letter.glyph).copied()));
            }
        }
        out
    }
}

/// 置いた箱の左上 `corner` から `offset` 画素の位置。テクスチャの外は無い。
fn on_texture(corner: i32, offset: i32) -> Option<u32> {
    u32::try_from(corner.saturating_add(offset)).ok().filter(|at| *at < EDGE)
}

/// 置いた字の画素: テクスチャの位置と濃さの付いた白。縁の外と濃さ 0 は除く。
#[must_use]
pub fn texels(raster: &Raster, placed: Placed) -> Vec<([u32; 2], u32)> {
    let [origin_x, origin_y] = raster.origin.map(i32::from);
    let [_, ascent] = raster.line.map(i32::from);
    let [left, top, right, _] = raster.area;
    // 黒い箱の左上が、置いた箱の左上から何画素内側か。
    let inset = [origin_x.min(0).saturating_add(1), ascent.saturating_sub(origin_y).saturating_sub(placed.cell[1])];
    let shift = [left.saturating_sub(origin_x).saturating_add(inset[0]), top.saturating_add(origin_y).saturating_add(inset[1])];
    let Some(width) = usize::try_from(right.saturating_sub(left)).ok().filter(|width| *width != 0) else { return Vec::new() };
    let mut out = Vec::new();
    for (row, levels) in (0..).zip(raster.levels.chunks(width)) {
        let y = shift[1].saturating_add(row);
        for (column, level) in (0..).zip(levels) {
            let x = shift[0].saturating_add(column);
            let inside = x >= 1 && x < placed.size[0] && y >= 0 && y < placed.size[1];
            if *level == 0 || !inside {
                continue;
            }
            let (Some(x), Some(y)) = (on_texture(placed.at[0], x), on_texture(placed.at[1], y)) else { continue };
            out.push(([x, y], (u32::from(*level) << 24) | BLANK));
        }
    }
    out
}
