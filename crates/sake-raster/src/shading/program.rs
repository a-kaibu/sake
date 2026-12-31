//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

mod operations;

pub(super) use self::operations::{Unary, Binary, Lod, Sample, System};

mod step;

pub(super) use self::step::{Exit, Step};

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
    Vertex,
    /// 画素。
    Pixel,
    /// 計算。
    Compute,
}

/// 読んだシェーダー。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Recipe {
    /// 段。
    pub(super) stage: Stage,
    /// 命令。
    pub(super) steps: Vec<Step>,
    /// 一時のレジスタの数。
    pub(super) temps: usize,
    /// 番号で引く並びの長さ。
    pub(super) arrays: Vec<usize>,
    /// 入力のレジスタの数。
    pub(super) inputs: usize,
    /// 出力のレジスタの数。
    pub(super) outputs: usize,
    /// 画素シェーダーの読む、頂点から来る入力のレジスタと要素。
    pub(super) reads: Vec<(usize, usize)>,
    /// 画素の段の、補間しない入力 (レジスタと要素)。
    pub(super) holds: Vec<(usize, usize)>,
    /// システムの作る入力のレジスタ。
    pub(super) systems: Vec<(usize, System)>,
    /// 位置の出力のレジスタ (頂点)。
    pub(super) position: Option<usize>,
    /// シェーダーの持つ定数の並び。
    pub(super) table: Vec<[u32; PARTS]>,
    /// 定数のバッファの口と、読む数。
    pub(super) buffers: Vec<(u32, u32)>,
    /// 取り方の口。
    pub(super) pickers: Vec<u32>,
    /// 2D の資源の口。
    pub(super) views: Vec<u32>,
    /// `views` のうち、2D の枚の並びとして宣言した口。
    pub(super) stacked: Vec<u32>,
    /// 深さを書くか。
    pub(super) depth: bool,
    /// 画素を捨てるか。
    pub(super) discards: bool,
    /// 計算の段の、一つの組の糸の数 (x・y・z)。
    pub(super) group: [u32; 3],
    /// 書く順番の無い見え方の口。
    pub(super) stores: Vec<u32>,
    /// 計算の段の、バッファを読み書きする口の宣言 (型のある順番の無い見え方の口は `stores` だけに在る)。
    pub(super) bindings: Vec<Binding>,
    /// 計算の段の、組の糸が分け持つ記憶の宣言。
    pub(super) shared: Vec<Shared>,
}

/// 一つの標本の命令の読む口の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tap {
    /// 資源の口。
    pub view: usize,
    /// 取り方の口。
    pub sampler: usize,
    /// 基準と比べる標本か。
    pub compared: bool,
}

impl Recipe {
    /// 段 `stage` の、何もしないシェーダー (シェーダーを結び付けていない段)。
    ///
    /// # 契約
    /// - 後: 命令も入出力も無い @test(sake::guests d3d11shadow::the_default_host_matches_windows)
    #[must_use]
    pub const fn nothing(stage: Stage) -> Self {
        Recipe { stage, steps: Vec::new(), temps: 0, arrays: Vec::new(), inputs: 0, outputs: 0, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(), stacked: Vec::new(), depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new() }
    }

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

    /// 口 `slot` の資源を、2D の枚の並びとして宣言したか。
    ///
    /// # 契約
    /// - 後: 宣言の次元が texture2darray の口は真 @test(the_used_shaders_are_read) @test(sake::guests d3d11sheets::the_default_host_matches_windows)
    #[must_use]
    pub fn stacked(&self, slot: u32) -> bool {
        self.stacked.contains(&slot)
    }

    /// 標本の結果を、そのまま出力に書くだけか。出力に書くのは、標本の結果か 0 か 1 の即値だけ。
    ///
    /// 実機 (Microsoft Basic Render Driver) は、このシェーダーで 8 ビットの描く先へ混ぜずに書くと、8 ビットのテクスチャの
    /// 線形の標本の端数を四捨五入せず切り捨てる (guest/d3d11filterfine.golden)。
    ///
    /// # 契約
    /// - 後: 標本が一つ以上あり、他の命令が出力への即値の写しと終わりだけなら真 @test(a_shader_that_only_samples_passes_through) @test(sake::guests d3d11filterfine::the_default_host_matches_windows)
    #[must_use]
    pub fn passes_through(&self) -> bool {
        let output = |to: &Write| matches!(to.place, Some(Place::Output(_))) && to.moved.is_none() && !to.saturate;
        let plain = |step: &Step| match step {
            Step::Sample(sample) => output(&sample.to),
            Step::One(Unary::Move, to, Read { value: Value::Literal(words), absolute: false, negative: false }) => {
                output(to) && words.iter().zip(to.mask).all(|(word, written)| !written || *word == 0 || *word == 1.0f32.to_bits())
            }
            Step::Return => true,
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::Choose(..) | Step::Dot(..) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Loop | Step::Leave(..) | Step::EndLoop(_) | Step::SinCos(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Count(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) => false,
        };
        self.steps.iter().any(|step| matches!(step, Step::Sample(_))) && self.steps.iter().all(plain)
    }

    /// 使う取り方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn samplers(&self) -> &[u32] {
        &self.pickers
    }

    /// 標本の命令ごとの、読む口の組と、基準と比べるか。
    ///
    /// # 契約
    /// - 後: 命令の順 @test(sake::guests d3d11compare::the_default_host_matches_windows)
    #[must_use]
    pub fn taps(&self) -> Vec<Tap> {
        self.steps.iter().filter_map(|step| if let Step::Sample(sample) = step { Some(Tap { view: sample.view, sampler: sample.sampler, compared: sample.reference.is_some() }) } else { None }).collect()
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
