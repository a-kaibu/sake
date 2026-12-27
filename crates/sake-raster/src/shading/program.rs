//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

mod operations;

pub(super) use self::operations::{Unary, Binary, Lod, Sample, System};

mod step;

pub(super) use self::step::Step;

mod atomic;

pub(super) use self::atomic::Atomic;

mod operand_kinds;

pub(super) use self::operand_kinds::{Place, Moved, Value, Read, Write};

use sake_save::Save;

pub mod reader;
mod binding;
pub use binding::{Binding, Layout, Shared, Source, Space};


/// 一つのレジスタの要素の数。
pub(super) const PARTS: usize = 4;

/// 動かすシェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 頂点。
    #[save(1)]
    Vertex,
    /// 画素。
    #[save(2)]
    Pixel,
    /// 計算。
    #[save(3)]
    Compute,
}

/// 読んだシェーダー。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Recipe {
    /// 段。
    #[save(1)]
    pub(super) stage: Stage,
    /// 命令。
    #[save(2)]
    pub(super) steps: Vec<Step>,
    /// 一時のレジスタの数。
    #[save(3)]
    pub(super) temps: usize,
    /// 番号で引く並びの長さ。
    #[save(4)]
    pub(super) arrays: Vec<usize>,
    /// 入力のレジスタの数。
    #[save(5)]
    pub(super) inputs: usize,
    /// 出力のレジスタの数。
    #[save(6)]
    pub(super) outputs: usize,
    /// 画素シェーダーの読む、頂点から来る入力のレジスタと要素。
    #[save(7)]
    pub(super) reads: Vec<(usize, usize)>,
    /// 画素の段の、補間しない入力 (レジスタと要素)。
    #[save(16, absent = Vec::new())]
    pub(super) holds: Vec<(usize, usize)>,
    /// システムの作る入力のレジスタ。
    #[save(8)]
    pub(super) systems: Vec<(usize, System)>,
    /// 位置の出力のレジスタ (頂点)。
    #[save(9)]
    pub(super) position: Option<usize>,
    /// シェーダーの持つ定数の並び。
    #[save(10)]
    pub(super) table: Vec<[u32; PARTS]>,
    /// 定数のバッファの口と、読む数。
    #[save(11)]
    pub(super) buffers: Vec<(u32, u32)>,
    /// 取り方の口。
    #[save(12)]
    pub(super) pickers: Vec<u32>,
    /// 2D の資源の口。
    #[save(13)]
    pub(super) views: Vec<u32>,
    /// 深さを書くか。
    #[save(14)]
    pub(super) depth: bool,
    /// 画素を捨てるか。
    #[save(15)]
    pub(super) discards: bool,
    /// 計算の段の、一つの組の糸の数 (x・y・z)。
    #[save(17, absent = [0; 3])]
    pub(super) group: [u32; 3],
    /// 書く順番の無い見え方の口。
    #[save(18, absent = Vec::new())]
    pub(super) stores: Vec<u32>,
    /// 計算の段の、バッファを読み書きする口の宣言 (型のある順番の無い見え方の口は `stores` だけに在る)。
    #[save(19, absent = Vec::new())]
    pub(super) bindings: Vec<Binding>,
    /// 計算の段の、組の糸が分け持つ記憶の宣言。
    #[save(20, absent = Vec::new())]
    pub(super) shared: Vec<Shared>,
}

impl Recipe {
    /// 読む定数のバッファの口と、読む数。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn constants(&self) -> Vec<(u32, u32)> {
        self.buffers.clone()
    }

    /// 標本する 2D の資源の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn views(&self) -> &[u32] {
        &self.views
    }

    /// 使う取り方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn samplers(&self) -> &[u32] {
        &self.pickers
    }

    /// 書く順番の無い見え方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn stores(&self) -> &[u32] {
        &self.stores
    }

    /// 隠れた数えを使う順番の無い見え方の口。
    ///
    /// # 契約
    /// - 後: 追記と取り出しの命令の口 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn counting(&self) -> Vec<u32> {
        self.steps.iter().filter_map(|step| if let Step::Count(_, slot, _) = step { Some(*slot) } else { None }).collect()
    }

    /// 読み書きするバッファの口の宣言の全て。
    ///
    /// # 契約
    /// - 後: 型のある順番の無い見え方の口と、他の口の宣言 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn bindings(&self) -> Vec<Binding> {
        let mut all = self.bindings.clone();
        for &slot in &self.stores {
            if !all.iter().any(|binding| binding.written && binding.slot == slot) {
                all.push(Binding { written: true, slot, layout: Layout::Typed });
            }
        }
        all
    }

    /// 頂点バッファから来る入力があるか。
    ///
    /// # 契約
    /// - 後: 入力のレジスタを読めば真 @test(the_used_shaders_are_read)
    #[must_use]
    pub const fn fed(&self) -> bool {
        self.inputs != 0
    }
}
