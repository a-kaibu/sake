//! 状態の物・シェーダ・資源の中身と、開いた共有の資源。

use std::rc::Rc;

use sake_mem::guest::Va;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::program::Recipe;
use sake_save::Save;

use crate::dxbc::Stage;
use crate::faces::Shape;
use crate::lives::Id;
use crate::resource::{self, Shape as Dimensions};
use crate::view;
use crate::states::Class;

/// ID3D11Resource の状態。
pub type Resource = resource::Resource<Memory>;

/// 見え方の状態。
pub type View = view::View<Id>;

/// 開いた共有の資源。中身は元の資源のもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opened {
    /// 中身を持つ資源。
    pub root: Id,
    /// 次元。
    pub dimensions: Dimensions,
    /// 番が一つか。
    pub single: bool,
    /// 構造の並びのバッファか。
    pub structured: bool,
}

impl Opened {
    /// 中身を持つ資源の番号。
    #[must_use]
    pub const fn root(self) -> Id {
        self.root
    }

    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 元の資源と同じ形 @test(sake::guests d3d11handle::the_default_host_matches_windows)
    #[must_use]
    pub const fn shape(self) -> Shape {
        match self.dimensions {
            Dimensions::Buffer => Shape::Buffer { structured: self.structured },
            Dimensions::Line if self.single => Shape::Line,
            Dimensions::Line => Shape::Lines,
            Dimensions::Plane if self.single => Shape::Plane,
            Dimensions::Plane => Shape::Planes,
            Dimensions::Volume => Shape::Volume,
        }
    }
}

/// 資源の中身のある所。
#[derive(Debug, Save)]
pub enum Memory {
    /// ゲストから見えない資源。
    Host(Contents),
    /// 写像できる資源 (ゲストのメモリの領域)。
    Guest(Va),
}

/// 状態の物。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct State {
    /// 種類。
    pub class: Class,
    /// 作った装置。
    pub device: Id,
    /// 直した説明の語 (混ぜ方と塗り方は版 1 の説明)。
    pub desc: Vec<u32>,
}

/// 作ったシェーダ。
#[derive(Debug, Save)]
pub struct Shader {
    /// 段。
    pub stage: Stage,
    /// 実行できる命令。答えを確かめていない命令があれば `None` (描くときに止まる)。
    pub code: Option<Rc<Recipe>>,
}
