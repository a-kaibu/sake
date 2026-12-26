//! 面の形 (D3DSURFACE_DESC) と、その中の視野 (D3DVIEWPORT9)。

use std::rc::Rc;

use super::bits::{A1R5G5B5, A4R4G4B4, A8R8G8B8, DXT1, DXT2, DXT3, DXT4, DXT5, R5G6B5, X1R5G5B5, X4R4G4B4};
use super::state::{Key, State};
use sake_raster::drawing::Mixing;
use sake_raster::fixed3d::{Format, Rows};
use sake_raster::geom::Rect;
use sake_save::Save;

/// 面の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    /// 形式 (D3DFORMAT)。
    #[save(1)]
    pub format: u32,
    /// 使い道 (D3DUSAGE_*)。
    #[save(2)]
    pub usage: u32,
    /// 置き場所 (D3DPOOL)。
    #[save(3)]
    pub pool: u32,
    /// 幅。
    #[save(4)]
    pub width: u32,
    /// 高さ。
    #[save(5)]
    pub height: u32,
    /// 奥行き。立体のテクスチャの段の他は 1。
    #[save(6, absent = 1)]
    pub depth: u32,
}

impl Shape {
    /// 標本の数と質が `samples` の D3DSURFACE_DESC の八語。
    ///
    /// # 契約
    /// - 後: 形式、D3DRTYPE_SURFACE、使い道、置き場所、標本の数、質、幅、高さ @test(sake::guests d3d9init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    pub const fn desc(self, samples: [u32; 2]) -> [u32; 8] {
        let [count, quality] = samples;
        [self.format, 1, self.usage, self.pool, count, quality, self.width, self.height]
    }

    /// 立体の段の D3DVOLUME_DESC の七語。
    ///
    /// # 契約
    /// - 後: 形式、D3DRTYPE_VOLUME、使い道、置き場所、幅、高さ、奥行き @test(sake::guests d3d9volume::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    pub const fn volume_desc(self) -> [u32; 7] {
        [self.format, 2, self.usage, self.pool, self.width, self.height, self.depth]
    }

    /// 全体の直方体。
    #[must_use]
    pub const fn whole(self) -> Cuboid {
        Cuboid { area: self.bounds(), front: 0, back: self.depth }
    }

    /// 面の全体の矩形。
    #[must_use]
    pub const fn bounds(self) -> Rect<u32> {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    /// 塊の一辺の画素の数と、塊のバイト数。16 ビットの色は 2 バイトの画素、DXT は 4 × 4 画素の塊、他 (32 ビットの色と深度) は 4 バイトの画素。
    ///
    /// # 契約
    /// - 後: 形式の塊 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 形式はどの値でも (分けるだけ)
    #[must_use]
    pub const fn cell(self) -> (u32, u32) {
        match small(self.format) {
            Some(cell) => cell,
            None => (1, 4),
        }
    }

    /// 画素の並びが 32 ビットの色でない形式なら、読み方。
    #[must_use]
    pub const fn converted(self) -> Option<Format> {
        if small(self.format).is_some() { Format::of(self.format) } else { None }
    }

    /// アルファを持つ色の形式か。
    ///
    /// # 契約
    /// - 後: A8R8G8B8・A1R5G5B5・A4R4G4B4・DXT なら真 @test(sake::guests d3d9format::the_default_host_matches_windows)
    #[must_use]
    pub const fn has_alpha(self) -> bool {
        matches!(self.format, A8R8G8B8 | A1R5G5B5 | A4R4G4B4 | DXT1 | DXT2 | DXT3 | DXT4 | DXT5)
    }

    /// 線形の標本の混ぜ方 (guest/d3d9format.golden)。
    ///
    /// # 契約
    /// - 後: DXT は [`Mixing::Whole`]、16 ビットの色は段の一番大きい値の [`Mixing::Levels`]、他は [`Mixing::Fine`] @test(sake::guests d3d9format::the_default_host_matches_windows)
    #[must_use]
    pub(super) const fn mixing(self) -> Mixing {
        match self.format {
            R5G6B5 => Mixing::Levels([31, 63, 31, 1]),
            X1R5G5B5 | A1R5G5B5 => Mixing::Levels([31, 31, 31, 1]),
            A4R4G4B4 => Mixing::Levels([15, 15, 15, 15]),
            X4R4G4B4 => Mixing::Levels([15, 15, 15, 1]),
            DXT1 | DXT2 | DXT3 | DXT4 | DXT5 => Mixing::Whole,
            _ => Mixing::Fine,
        }
    }

    /// 幅 `width` 画素の一行の塊のバイト数 (詰め物の無い長さ)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 塊の数と塊のバイト数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ拒む)
    #[must_use]
    pub const fn line_bytes(self, width: u32) -> Option<u32> {
        let (side, bytes) = self.cell();
        width.div_ceil(side).checked_mul(bytes)
    }

    /// 高さ `height` 画素が並ぶ塊の行の数。
    ///
    /// # 契約
    /// - 後: 塊の辺で割って切り上げた数 @test(rows_cover_every_pixel)
    ///
    /// 篩型で絞らない: 高さはどの値でも (割るだけ)
    #[must_use]
    pub const fn rows(self, height: u32) -> u32 {
        height.div_ceil(self.cell().0)
    }

    /// 画素の行の幅 (バイト)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: [`Self::line_bytes`] を 4 の倍数に切り上げた値 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn row_bytes(self) -> Option<u32> {
        self.line_bytes(self.width)?.checked_next_multiple_of(4)
    }

    /// 奥行き一枚の画素のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 行の幅と塊の行の数の積 @test(sake::guests d3d9volume::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn slice_bytes(self) -> Option<u32> {
        let (side, _) = self.cell();
        self.row_bytes()?.checked_mul(self.height.div_ceil(side))
    }

    /// 一画素 4 バイトで写した段のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `width * height * 4` @test(a_shown_copy_takes_four_bytes_a_pixel)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn shown_bytes(self) -> Option<u32> {
        self.width.checked_mul(self.height)?.checked_mul(4)
    }

    /// 直方体 `part` の塊の行の、段の先頭からの位置と、一行のバイト数。
    ///
    /// # 契約
    /// - 前: `part` はこの段の中の直方体 ([`Cuboid::of`] か [`Cuboid::lowered`]) @caller
    /// - 拒む: 位置が 32 ビットに収まらなければ `None`
    /// - 後: 手前の枚から順の、直方体にかかる塊の行ごとの位置 @test(box_rows_cover_exactly_the_blocks_of_the_box) @test(sake::guests d3d9volume::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn box_rows(self, part: Cuboid) -> Option<(Vec<u32>, u32)> {
        let (pitch, slice) = (self.row_bytes()?, self.slice_bytes()?);
        let blocks = self.blocks(part.area);
        let line = self.line_bytes(part.area.right.checked_sub(part.area.left)?)?;
        let start = self.offset(part.area, pitch)?;
        let mut rows = Vec::new();
        for z in part.front..part.back {
            for row in 0..blocks.bottom.saturating_sub(blocks.top) {
                rows.push(z.checked_mul(slice)?.checked_add(row.checked_mul(pitch)?)?.checked_add(start)?);
            }
        }
        Some((rows, line))
    }

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 一枚のバイト数と奥行きの積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn total_bytes(self) -> Option<u32> {
        self.slice_bytes()?.checked_mul(self.depth)
    }

    /// 矩形 `part` が、塊ごとに写せるか。四つの端はどれも塊の境で、右と下は面の端でもよい (guest/d3d9format.golden)。
    ///
    /// # 契約
    /// - 後: 左と上が塊の一辺の倍数で、右と下が倍数か面の端なら真 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (割るだけ)
    #[must_use]
    pub const fn whole_blocks(self, part: Rect<u32>) -> bool {
        let (side, _) = self.cell();
        part.left.is_multiple_of(side)
            && part.top.is_multiple_of(side)
            && (part.right.is_multiple_of(side) || part.right == self.width)
            && (part.bottom.is_multiple_of(side) || part.bottom == self.height)
    }

    /// 矩形 `part` にかかる塊の、塊を単位とした矩形。
    ///
    /// # 契約
    /// - 後: 左上は切り捨て、右下は切り上げ @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (割るだけ)
    #[must_use]
    pub fn blocks(self, part: Rect<u32>) -> Rect<u32> {
        let (side, _) = self.cell();
        let down = |edge: u32| edge.checked_div(side).unwrap_or_default();
        Rect { left: down(part.left), top: down(part.top), right: part.right.div_ceil(side), bottom: part.bottom.div_ceil(side) }
    }

    /// 矩形 `part` にかかる塊の全ての画素の矩形を、面の中にしたもの。
    ///
    /// # 契約
    /// - 後: `part` を含む、塊の境に広げた矩形の面の中の所 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (掛けて面で切るだけ)
    #[must_use]
    fn aligned(self, part: Rect<u32>) -> Rect<u32> {
        let (side, _) = self.cell();
        let blocks = self.blocks(part);
        let right = blocks.right.saturating_mul(side);
        let bottom = blocks.bottom.saturating_mul(side);
        Rect {
            left: blocks.left.saturating_mul(side),
            top: blocks.top.saturating_mul(side),
            right: if right < self.width { right } else { self.width },
            bottom: if bottom < self.height { bottom } else { self.height },
        }
    }

    /// 矩形の左上の画素を含む塊の、行の幅 `pitch` の面の先頭からのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 上の塊の行の数と行の幅の積と、左の塊の数と塊のバイト数の積の和 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn offset(self, part: Rect<u32>, pitch: u32) -> Option<u32> {
        let ((_, bytes), blocks) = (self.cell(), self.blocks(part));
        blocks.top.checked_mul(pitch)?.checked_add(blocks.left.checked_mul(bytes)?)
    }

    /// [`Self::converted`] の形式の画素 `raw` の矩形 `part` を、幅が面と同じ 32 ビットの画素 `into` の同じ所に書く。
    ///
    /// # 契約
    /// - 前: `raw` はこの形の画素の並び @caller
    /// - 拒む: 行の幅が収まらなければ `None`
    /// - 後: `part` にかかる塊の画素が青・緑・赤・アルファ @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 変える: into
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 矩形はどの値でも (収まらない画素は書かない)
    #[must_use]
    pub fn unpack_part(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Option<()> {
        let wide = usize::try_from(self.width.checked_mul(4)?).ok()?;
        format.unpack_into(Rows { bytes: raw, pitch: usize::try_from(self.row_bytes()?).ok()? }, self.aligned(part), Rows { bytes: into, pitch: wide });
        Some(())
    }

    /// 画素 `raw` の全てを 32 ビットの色にしたもの。32 ビットの色の形式はそのまま。
    ///
    /// # 契約
    /// - 前: `raw` はこの形の画素の並び @caller
    /// - 拒む: 大きさが収まらなければ `None`
    /// - 後: 幅が面と同じ 32 ビットの画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどの値でも (読むだけ)
    #[must_use]
    pub fn expanded(self, raw: Rc<Vec<u8>>) -> Option<Rc<Vec<u8>>> {
        let Some(format) = self.converted() else { return Some(raw) };
        let mut made = vec![0; usize::try_from(self.width.checked_mul(self.height)?.checked_mul(4)?).ok()?];
        self.unpack_part(format, &raw, self.bounds(), &mut made)?;
        Some(Rc::new(made))
    }
}

/// 立体の段の中の直方体 (D3DBOX)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cuboid {
    /// 幅と高さの範囲。
    #[save(1)]
    pub area: Rect<u32>,
    /// 手前の端の枚。
    #[save(2)]
    pub front: u32,
    /// 奥の端の次の枚。
    #[save(3)]
    pub back: u32,
}

impl Cuboid {
    /// ゲストの渡した D3DBOX の六語 (左、上、右、下、手前、奥) の、形 `shape` の段の直方体。
    ///
    /// # 契約
    /// - 拒む: 空か、段の外か、塊の境でなければ `None` (guest/d3d9volume.golden)
    /// - 後: 段の中の空でない直方体 @test(boxes_stay_inside_their_level) @test(sake::guests d3d9volume::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(words: [u32; 6], shape: Shape) -> Option<Self> {
        let [left, top, right, bottom, front, back] = words;
        let area = Rect { left, top, right, bottom };
        let inside = left < right && right <= shape.width && top < bottom && bottom <= shape.height && front < back && back <= shape.depth;
        if inside && shape.whole_blocks(area) { Some(Cuboid { area, front, back }) } else { None }
    }

    /// 一番大きい段のこの直方体が写る、`level` 段下の形 `shape` の段の直方体。
    ///
    /// # 契約
    /// - 後: 小さい端は切り捨て、大きい端は切り上げて段の中にしたもの (guest/d3d9volume.golden) @test(boxes_stay_inside_their_level) @test(sake::guests d3d9volume::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (割って段で切るだけ)
    #[must_use]
    pub fn lowered(self, level: u32, shape: Shape) -> Self {
        let down = |edge: u32, most: u32| edge.checked_shr(level).unwrap_or(0).min(most.saturating_sub(1));
        let up = |edge: u32, most: u32| edge.div_ceil(1u32.checked_shl(level).unwrap_or(u32::MAX)).min(most);
        let area = Rect { left: down(self.area.left, shape.width), top: down(self.area.top, shape.height), right: up(self.area.right, shape.width), bottom: up(self.area.bottom, shape.height) };
        Cuboid { area: shape.aligned(area), front: down(self.front, shape.depth), back: up(self.back, shape.depth) }
    }
}

/// 16 ビットの色と DXT の形式の塊 (一辺の画素の数, バイト数)。
const fn small(format: u32) -> Option<(u32, u32)> {
    match format {
        R5G6B5 | X1R5G5B5 | A1R5G5B5 | A4R4G4B4 | X4R4G4B4 => Some((1, 2)),
        DXT1 => Some((4, 8)),
        DXT2 | DXT3 | DXT4 | DXT5 => Some((4, 16)),
        _ => None,
    }
}

/// 視野の奥と手前の深度の、最も小さい隔たり。
const THINNEST: f32 = 0.001;

/// 描く先の中の、描くことと塗ることを収める範囲 (D3DVIEWPORT9)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    /// 左・上・幅・高さ・最も手前と最も奥の深度 (単精度のビット)。
    words: [u32; 6],
}

impl Viewport {
    /// 装置の状態 `state` の視野。
    ///
    /// # 契約
    /// - 拒む: 六語でない視野なら `None`
    /// - 後: 最後に据えた視野か、描く先の全体 @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
    #[must_use]
    pub fn of(state: &State) -> Option<Self> {
        Some(Viewport { words: state.words(Key::Viewport)? })
    }

    /// 視野の六語。
    ///
    /// # 契約
    /// - 後: D3DVIEWPORT9 の語 @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[must_use]
    pub const fn words(self) -> [u32; 6] {
        self.words
    }

    /// 渡された D3DVIEWPORT9 の視野。奥が手前より [`THINNEST`] 以上深くなければ、奥が半分以上なら手前を、他は奥を動かして隔てる。
    ///
    /// # 契約
    /// - 後: 範囲は渡した語のまま。深度は隔たりが足りていれば渡した語のまま、足りなければ冒頭の規則で動かした組 @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
    #[must_use]
    pub fn new(words: [u32; 6]) -> Self {
        let [left, top, width, height, near, far] = words;
        let (from, to) = (f32::from_bits(near), f32::from_bits(far));
        let (near, far) = if to - from < THINNEST {
            if to >= 0.5 { ((to - THINNEST).to_bits(), far) } else { (near, (from + THINNEST).to_bits()) }
        } else {
            (near, far)
        };
        Viewport { words: [left, top, width, height, near, far] }
    }

    /// 形 `shape` の面の中の、この視野の画素の範囲。
    ///
    /// # 契約
    /// - 後: 視野と面の両方に入る画素の全て。無ければ空の矩形 @kani(d3d9_viewport_areas) @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (面の中へ切る)
    #[must_use]
    pub fn area(self, shape: Shape) -> Rect<u32> {
        let [left, top, width, height, _, _] = self.words;
        // 左と上は符号のある数で、面の左や上の外からも始まる。
        let span = |start: u32, len: u32| match start.cast_signed() {
            before @ ..0 => (0, len.saturating_sub(before.unsigned_abs())),
            0.. => (start, start.saturating_add(len)),
        };
        let ((left, right), (top, bottom)) = (span(left, width), span(top, height));
        Rect { left, top, right, bottom }.overlap(shape.bounds()).unwrap_or_default()
    }

    /// 形 `shape` の面の中の、三角形を描く画素の範囲。
    ///
    /// # 契約
    /// - 後: 面の左か上の外から始まる視野なら空、他は [`Viewport::area`] @kani(d3d9_viewport_areas) @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (面の中へ切る)
    #[must_use]
    pub fn drawn(self, shape: Shape) -> Rect<u32> {
        let [left, top, _, _, _, _] = self.words;
        if left.cast_signed() < 0 || top.cast_signed() < 0 { Rect::default() } else { self.area(shape) }
    }

    /// 形 `shape` の面の左上から始まり、面からはみ出さないか。
    ///
    /// # 契約
    /// - 後: 左と上が 0 で、幅と高さが面以下なら真 @kani(d3d9_viewport_areas) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (比べるだけ)
    #[must_use]
    pub const fn cornered(self, shape: Shape) -> bool {
        let [left, top, width, height, _, _] = self.words;
        left == 0 && top == 0 && width <= shape.width && height <= shape.height
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
