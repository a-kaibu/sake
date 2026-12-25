//! 面の形 (D3DSURFACE_DESC) と、その中の視野 (D3DVIEWPORT9)。

use super::state::{Key, State};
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

    /// 面の全体の矩形。
    #[must_use]
    pub const fn bounds(self) -> Rect<u32> {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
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
