//! 描く頼み。

use sake_gdi32_core::surface::Rgb;
use sake_geom::{Point, Size};
use sake_pe::Key;
use sake_winapi::step::Ask;

use super::{Method, drawn, stretched};
use crate::cursors::Picture;
use crate::stretched::{Cells, Side, source};

/// 描く絵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Art {
    /// 覚えている絵。
    Kept(Picture),
    /// LoadIcon で読んだモジュールの資源のアイコンの組。描くときに像を読んで [`crate::icon::shaded`] で描く。
    Loaded {
        /// モジュール。
        module: u32,
        /// 組の名前。
        name: Key,
    },
}

/// 描く頼み。DC `dc` の (`x`, `y`) から大きさ `size` に、絵を描く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paint {
    /// DC。
    pub dc: u32,
    /// 左。
    pub x: i32,
    /// 上。
    pub y: i32,
    /// 描く大きさ。
    pub size: Size<u32>,
    /// 絵。
    pub art: Art,
    /// 描き方。
    pub method: Method,
}

impl Paint {
    /// 描く範囲の (`at.x`, `at.y`) の、元の色 `old` の上に描いた色。絵の無い画素は `None`。
    ///
    /// # 契約
    /// - 拒む: 絵の無い画素と、[`Art::Loaded`] (像を読んで描く) は `None` @test(the_paint_draws_the_planes)
    /// - 後: [`Method::Exact`] は面の画素、[`Method::Stretched`] は元の区間を畳んだ画素 @test(the_paint_draws_the_planes) @test(sake::guests drawsize::the_default_host_matches_windows)
    #[must_use]
    pub fn pixel(&self, at: Point<u32>, old: Rgb) -> Option<Rgb> {
        let Art::Kept(picture) = &self.art else {
            return None;
        };
        match self.method {
            Method::Exact { part } => drawn(picture, part, at, old),
            Method::Stretched { width, height } => stretched(picture, Cells { columns: source(at.x, Side(width)), lines: source(at.y, Side(height)) }, old),
        }
    }
}

impl Ask for Paint {
    type Reply = ();
}
