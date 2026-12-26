//! 面の画素と、まだ塗っていない描く命令の列。
//!
//! Direct3D の描画は、アプリが画素を読むまで答えに現れない。面は元の画素に、塗る命令を順に溜めるだけにして、アプリが読むときに
//! ([`Drawing::pixels`]) 初めて塗る。見せた画面 (ホストに見せる画面) も命令の列のままホストへ渡すので、GPU を持つホストは同じ列を自分で
//! 描け、画素の要らないホストは何も塗らない。
//!
//! 描けるかと戻り値は、溜める前に呼ぶ側が決める。溜めた命令は必ず塗れる。塗る画素の規則は [`raster`] と [`sample`] にある。
//!
//! 元の画素とテクスチャの画素は `Rc` で分け持つ。書き換えるときだけ写すので、溜めた命令はその時のテクスチャを持ち続ける。

mod pipeline;
mod raster;
mod sample;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use sake_save::{LoadError, Save};

use self::raster::Canvas;
use sake_mem::guest::host_len;
use crate::geom::{Rect, Size};

pub use self::pipeline::{Pipeline, DrawWords};
pub use self::raster::{Blend, Channels, Corner, Dye, Mesh, Shade, Triangle};
pub(crate) use self::raster::Outline;
pub use self::sample::{Address, Filter, Mixing, Sheet};
pub(crate) use self::sample::{Plane, mixed_share};

/// 溜める命令の数の限り。超えたら塗る (画面を塗りつぶさずに描き続けるアプリで、列が伸び続けないように)。
const MOST: usize = 4096;
/// 溜めた命令が持ち続けるテクスチャのバイト数の限り。超えたら塗る。
const HEAVIEST: usize = 64 << 20;
/// 同じテクスチャを既に持っているか確かめる、直前の命令の数。
const RECENT: usize = 16;

/// 塗る命令。
#[derive(Clone, Debug)]
pub enum Stroke {
    /// 矩形を一つの語 (青・緑・赤・アルファの順のバイト) で塗る。
    Fill {
        /// 塗る範囲。
        part: Rect<u32>,
        /// 色。
        color: u32,
    },
    /// 三角形を描く。
    Triangle {
        /// 三角形。
        triangle: Triangle,
        /// 画素の元の色。
        shade: Shade,
        /// 描く先との混ぜ方。
        blend: Blend,
        /// 描く画素のアルファの下限 (アルファの試験をするとき)。
        floor: Option<u8>,
        /// 描いてよい画素の範囲。
        clip: Rect<u32>,
    },
}

impl Stroke {
    /// 命令が標本するテクスチャの画素。
    ///
    /// # 契約
    /// - 拒む: テクスチャを標本しない命令なら `None`
    /// - 後: 分け持っている画素 @test(a_long_list_is_painted)
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    const fn texels(&self) -> Option<&Rc<Vec<u8>>> {
        match self {
            Stroke::Triangle { shade: Shade::Texture { sheet, .. }, .. } => Some(&sheet.texels),
            Stroke::Triangle { shade: Shade::Diffuse | Shade::Flat(_), .. } | Stroke::Fill { .. } => None,
        }
    }
}

/// 面の画素: 元の画素と、その上にまだ塗っていない命令の列。
#[derive(Clone, Debug, Save)]
#[save(through = Painted)]
pub struct Drawing {
    /// 幅。
    width: u16,
    /// 高さ。
    height: u16,
    /// 四つ目のバイトがアルファか (A8R8G8B8)。
    alpha: bool,
    /// 元の画素 (行の詰まった 4 バイトずつ)。`plain` が在れば古い。
    base: Rc<Vec<u8>>,
    /// 元の画素の全てに替わる一つの語。
    plain: Option<u32>,
    /// 塗る命令。
    strokes: Rc<Vec<Stroke>>,
    /// 命令を塗った後で、四つ目のバイトを 0 にするか。
    strip: bool,
    /// 命令が持つテクスチャのバイト数。
    held: usize,
}

impl Drawing {
    /// 画素の全て 0 の面。`alpha` は四つ目のバイトがアルファか。
    ///
    /// # 契約
    /// - 後: 頼んだ大きさの、命令の無い面 @test(sake::guests d3d9init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (画素は塗るときに作る)
    #[must_use]
    pub fn new(Size { width, height }: Size<u16>, alpha: bool) -> Self {
        Drawing { width, height, alpha, base: Rc::default(), plain: Some(0), strokes: Rc::default(), strip: false, held: 0 }
    }

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 後: 幅と高さの積の 4 倍 @test(deferred_strokes_paint_the_same_pixels)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (16 ビットどうしなのであふれない)
    #[must_use]
    pub fn bytes(&self) -> usize {
        host_len(u32::from(self.width)).saturating_mul(host_len(u32::from(self.height))).saturating_mul(4)
    }

    /// 矩形 `part` を語 `color` で塗る命令を溜める。
    ///
    /// # 契約
    /// - 前: `part` は面の中 @caller
    /// - 後: 塗ると矩形の中の画素は `color`、外は変わらない。面の全てを塗る命令は、前の命令と画素に替わる @test(deferred_strokes_paint_the_same_pixels)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 色はどの値でも (書くだけ)
    #[flux_rs::spec(fn(&mut Self, Rect<u32>, u32))]
    pub fn fill(&mut self, part: Rect<u32>, color: u32) {
        if part == (Rect { left: 0, top: 0, right: u32::from(self.width), bottom: u32::from(self.height) }) {
            self.forget();
            self.plain = Some(color);
        } else {
            self.add(Stroke::Fill { part, color });
        }
    }

    /// 命令 `stroke` を溜める。
    ///
    /// # 契約
    /// - 後: 塗ると、前の命令の後に `stroke` を塗った画素。溜めた数かテクスチャのバイト数が限りを超えたら塗り終えている @test(deferred_strokes_paint_the_same_pixels) @test(a_long_list_is_painted)
    /// - 変える: self
    pub fn add(&mut self, stroke: Stroke) {
        if let Some(texels) = stroke.texels()
            && !self.strokes.iter().rev().take(RECENT).filter_map(Stroke::texels).any(|held| Rc::ptr_eq(held, texels))
        {
            self.held = self.held.saturating_add(texels.len());
        }
        Rc::make_mut(&mut self.strokes).push(stroke);
        if self.strokes.len() > MOST || self.held > HEAVIEST {
            self.settle();
        }
    }

    /// 溜めた命令を全て捨てる。
    ///
    /// # 契約
    /// - 後: 命令が無い @test(deferred_strokes_paint_the_same_pixels)
    /// - 変える: self
    fn forget(&mut self) {
        self.held = 0;
        if self.strokes.is_empty() {
            return;
        }
        // 見せた画面が同じ列を持っていれば、その列は残して新しい列にする。
        match Rc::get_mut(&mut self.strokes) {
            Some(strokes) => strokes.clear(),
            None => self.strokes = Rc::default(),
        }
    }

    /// 溜めた命令を全て塗り、[`Drawing::base`] を今の画素にする。
    ///
    /// # 契約
    /// - 後: 元の画素は行の詰まった青・緑・赤・アルファの今の画素で、溜めた命令は無い @test(deferred_strokes_paint_the_same_pixels) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    /// - 変える: self
    fn settle(&mut self) {
        if self.plain.is_none() && self.strokes.is_empty() && !self.strip {
            return;
        }
        // 全てを塗り替えるなら、分け持っている古い画素は写さない。
        if self.plain.is_some() && Rc::get_mut(&mut self.base).is_none() {
            self.base = Rc::default();
        }
        let bytes = self.bytes();
        let pixels = Rc::make_mut(&mut self.base);
        if let Some(color) = self.plain.take() {
            pixels.resize(bytes, 0);
            pixels.as_chunks_mut::<4>().0.fill(color.to_le_bytes());
        }
        let mut canvas = Canvas { width: self.width, height: self.height, alpha: self.alpha, pixels: pixels.as_chunks_mut::<4>().0 };
        for stroke in self.strokes.iter() {
            match stroke {
                Stroke::Fill { part, color } => canvas.fill(*part, color.to_le_bytes()),
                Stroke::Triangle { triangle, shade, blend, floor, clip } => canvas.paint(triangle, shade, *blend, *floor, *clip),
            }
        }
        if std::mem::take(&mut self.strip) {
            for [_, _, _, spare] in canvas.pixels {
                *spare = 0;
            }
        }
        self.forget();
    }

    /// 今の画素。溜めた命令は塗る。
    ///
    /// # 契約
    /// - 後: 行の詰まった青・緑・赤・アルファの画素。後で面が変わっても、分け持った画素は変わらない @test(deferred_strokes_paint_the_same_pixels) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Rc<Vec<u8>>)]
    pub fn pixels(&mut self) -> Rc<Vec<u8>> {
        self.settle();
        Rc::clone(&self.base)
    }

    /// 今の画素を `act` に書かせる。溜めた命令は先に塗る。
    ///
    /// # 契約
    /// - 後: `act` の答え。画素は `act` の残したもの @test(deferred_strokes_paint_the_same_pixels) @test(sake::guests d3d9tex::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<R, F>(&mut Self, F) -> R)]
    pub fn write<R, F: FnOnce(&mut [u8]) -> R>(&mut self, act: F) -> R {
        self.settle();
        act(Rc::make_mut(&mut self.base).as_mut_slice())
    }

    /// 溜めた命令を全て塗った画素を取り出す。
    ///
    /// # 契約
    /// - 後: [`Drawing::pixels`] の画素 @test(deferred_strokes_paint_the_same_pixels)
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    #[must_use]
    pub fn into_pixels(mut self) -> Vec<u8> {
        self.settle();
        Rc::unwrap_or_clone(self.base)
    }

    /// 四つ目のバイトを 0 にした、同じ見え方の面 (ウィンドウの面の並び)。塗るのは、画素を読むときまで延ばす。
    ///
    /// # 契約
    /// - 後: 塗った画素の青・緑・赤は同じで、四つ目は 0。自らは変わらない @test(deferred_strokes_paint_the_same_pixels) @test(sake::guests d3d9state::the_default_host_matches_windows)
    #[must_use]
    pub fn shown(&self) -> Self {
        let base = if self.plain.is_some() { Rc::default() } else { Rc::clone(&self.base) };
        Drawing { base, strokes: Rc::clone(&self.strokes), strip: true, ..*self }
    }
}

/// 保存する [`Drawing`]。溜めた命令は、いつ塗るかを選んでいるだけなので、塗った画素を書く。
#[derive(Save)]
struct Painted {
    #[save(1)]
    width: u16,
    #[save(2)]
    height: u16,
    #[save(3)]
    alpha: bool,
    /// 行の詰まった青・緑・赤・アルファの画素。
    #[save(4)]
    pixels: Vec<u8>,
}

impl From<&Drawing> for Painted {
    fn from(drawing: &Drawing) -> Painted {
        Painted { width: drawing.width, height: drawing.height, alpha: drawing.alpha, pixels: drawing.clone().into_pixels() }
    }
}

/// 大きさに合わない画素を拒む。
impl TryFrom<Painted> for Drawing {
    type Error = LoadError;

    fn try_from(saved: Painted) -> Result<Drawing, LoadError> {
        let mut drawing = Drawing::new(Size { width: saved.width, height: saved.height }, saved.alpha);
        if saved.pixels.len() != drawing.bytes() {
            return Err(LoadError::Malformed);
        }
        drawing.base = Rc::new(saved.pixels);
        drawing.plain = None;
        Ok(drawing)
    }
}

impl PartialEq for Drawing {
    /// # 契約
    /// - 後: 大きさと塗った画素が同じなら真 @test(deferred_strokes_paint_the_same_pixels)
    fn eq(&self, other: &Self) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.clone().into_pixels() == other.clone().into_pixels()
    }
}

impl Eq for Drawing {}
