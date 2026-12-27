//! 立体の寸法とビューポート。

use super::*;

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
    pub fn of(words: [u32; 6], shape: Shape) -> Option<Self> {
        let [left, top, right, bottom, front, back] = words;
        let area = Rect { left, top, right, bottom };
        let inside = left < right && right <= shape.width && top < bottom && bottom <= shape.height && front < back && back <= shape.depth;
        if inside && shape.whole_blocks(area) { Some(Cuboid { area, front, back }) } else { None }
    }

    /// 一番大きい段のこの直方体が写る、`level` 段下の形 `shape` の段の直方体。
    ///
    /// # 契約
    /// - 後: 小さい端は切り捨て、大きい端は切り上げて段の中にしたもの (guest/d3d9volume.golden) @test(boxes_stay_inside_their_level) @test(sake::guests d3d9volume::the_default_host_matches_windows)
    #[must_use]
    pub fn lowered(self, level: u32, shape: Shape) -> Self {
        let down = |edge: u32, most: u32| edge.checked_shr(level).absent(Absent::OutOfRange, 0).min(most.saturating_sub(1));
        let up = |edge: u32, most: u32| edge.div_ceil(1u32.checked_shl(level).absent(Absent::OutOfRange, u32::MAX)).min(most);
        let area = Rect { left: down(self.area.left, shape.width), top: down(self.area.top, shape.height), right: up(self.area.right, shape.width), bottom: up(self.area.bottom, shape.height) };
        Cuboid { area: shape.aligned(area), front: down(self.front, shape.depth), back: up(self.back, shape.depth) }
    }
}

/// 16 ビットの色と DXT の形式の塊 (一辺の画素の数, バイト数)。
pub(super) const fn small(format: u32) -> Option<(u32, u32)> {
    match format {
        R5G6B5 | X1R5G5B5 | A1R5G5B5 | A4R4G4B4 | X4R4G4B4 => Some((1, 2)),
        DXT1 => Some((4, 8)),
        DXT2 | DXT3 | DXT4 | DXT5 => Some((4, 16)),
        _ => None,
    }
}

/// 視野の奥と手前の深度の、最も小さい隔たり。
pub(super) const THINNEST: f32 = 0.001;

/// 描く先の中の、描くことと塗ることを収める範囲 (D3DVIEWPORT9)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    /// 左・上・幅・高さ・最も手前と最も奥の深度 (単精度のビット)。
    pub(super) words: [u32; 6],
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
    #[must_use]
    pub const fn words(self) -> [u32; 6] {
        self.words
    }

    /// 渡された D3DVIEWPORT9 の視野。奥が手前より [`THINNEST`] 以上深くなければ、奥が半分以上なら手前を、他は奥を動かして隔てる。
    ///
    /// # 契約
    /// - 後: 範囲は渡した語のまま。深度は隔たりが足りていれば渡した語のまま、足りなければ冒頭の規則で動かした組 @test(sake::guests d3d9view::the_default_host_matches_windows)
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
    #[must_use]
    pub fn area(self, shape: Shape) -> Rect<u32> {
        let [left, top, width, height, _, _] = self.words;
        // 左と上は符号のある数で、面の左や上の外からも始まる。
        let span = |start: u32, len: u32| match start.cast_signed() {
            before @ ..0 => (0, len.saturating_sub(before.unsigned_abs())),
            0.. => (start, start.saturating_add(len)),
        };
        let ((left, right), (top, bottom)) = (span(left, width), span(top, height));
        Rect { left, top, right, bottom }.overlap(shape.bounds()).absent_default(Absent::Empty)
    }

    /// 形 `shape` の面の中の、三角形を描く画素の範囲。
    ///
    /// # 契約
    /// - 後: 面の左か上の外から始まる視野なら空、他は [`Viewport::area`] @kani(d3d9_viewport_areas) @test(sake::guests d3d9view::the_default_host_matches_windows)
    #[must_use]
    pub fn drawn(self, shape: Shape) -> Rect<u32> {
        let [left, top, _, _, _, _] = self.words;
        if left.cast_signed() < 0 || top.cast_signed() < 0 { Rect::default() } else { self.area(shape) }
    }

    /// 形 `shape` の面の左上から始まり、面からはみ出さないか。
    ///
    /// # 契約
    /// - 後: 左と上が 0 で、幅と高さが面以下なら真 @kani(d3d9_viewport_areas) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    #[must_use]
    pub const fn cornered(self, shape: Shape) -> bool {
        let [left, top, width, height, _, _] = self.words;
        left == 0 && top == 0 && width <= shape.width && height <= shape.height
    }
}
