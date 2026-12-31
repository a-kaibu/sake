//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

mod operations;

pub(super) use self::operations::{Unary, Binary, Lod, Sample, System, TexelLoad};

mod step;

pub(super) use self::step::{Exit, Step};

mod atomic;

pub(super) use self::atomic::Atomic;

mod operand_kinds;

pub(super) use self::operand_kinds::{Place, Moved, Value, Read, Write};

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeSet;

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

/// 資源の口の宣言した次元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Form {
    /// 2D の一枚。
    Plane,
    /// 2D の枚の並び。
    Planes,
    /// 3D。
    Volume,
    /// 立方体。
    Cube,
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
    /// 宣言した出力のレジスタの印 (番号 0 が最下位)。
    pub(super) declared: u32,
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
    pub(super) forms: Vec<(u32, Form)>,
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
        Recipe { stage, steps: Vec::new(), temps: 0, arrays: Vec::new(), inputs: 0, outputs: 0, declared: 0, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(), forms: Vec::new(), depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new() }
    }

    /// 出力のレジスタ `register` を書くか (画素の段では、その番号の描く先を書くか)。
    ///
    /// # 契約
    /// - 後: 宣言した出力だけが真 @test(sake::guests d3d11mrt::the_default_host_matches_windows)
    #[must_use]
    pub fn writes(&self, register: usize) -> bool {
        u32::try_from(register).ok().and_then(|at| self.declared.checked_shr(at)).is_some_and(|rest| rest & 1 != 0)
    }

    /// テクスチャのテクセルを整数の番地で読むか。
    ///
    /// # 契約
    /// - 後: `ld` の命令があれば真 @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    #[must_use]
    pub fn loads(&self) -> bool {
        self.steps.iter().any(|step| matches!(step, Step::Texel(_)))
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

    /// 資源の口 `slot` の宣言した次元。
    ///
    /// # 契約
    /// - 後: 宣言の次元。宣言の無い口は [`Form::Plane`] @test(sake::guests d3d11volume::the_default_host_matches_windows) @test(sake::guests d3d11sheets::the_default_host_matches_windows)
    #[must_use]
    pub fn form(&self, slot: u32) -> Form {
        self.forms.iter().find(|(at, _)| *at == slot).map(|(_, form)| *form).absent(Absent::NotFound, Form::Plane)
    }

    /// 標本の結果を、そのまま出力に書くか。座標などの計算はしてよいが、出力に書くのは、標本の命令と、標本の結果の一時の
    /// レジスタの写しと、0 か 1 の即値の写しだけ。
    ///
    /// 実機 (Microsoft Basic Render Driver) は、このシェーダーで 8 ビットの描く先へ混ぜずに書くと、8 ビットのテクスチャの
    /// 線形の標本の端数を四捨五入せず切り捨てる。出力に書く前に計算すると四捨五入する (guest/d3d11filterfine.golden)。
    ///
    /// # 契約
    /// - 後: 出力に標本の結果を書き、出力への他の書き込みが 0 か 1 の写しだけで、分岐も捨てる命令も無ければ真 @test(a_shader_that_only_samples_passes_through) @test(arithmetic_into_an_output_never_passes_through) @test(sake::guests d3d11filterfine::the_default_host_matches_windows)
    #[must_use]
    pub fn passes_through(&self) -> bool {
        // 標本の結果のままの、一時のレジスタの要素。
        let mut fresh = BTreeSet::new();
        let mut sampled = false;
        for step in &self.steps {
            let (to, holds) = match step {
                Step::Sample(sample) => (&sample.to, Some(true)),
                Step::One(Unary::Move, to, read) if matches!(to.place, Some(Place::Output(_))) => (to, Self::copied(*to, read, &fresh)),
                Step::One(_, to, _) | Step::Two(_, to, ..) | Step::Mad(to, ..) | Step::Choose(to, ..) | Step::Dot(_, to, ..) => (to, None),
                Step::Return => continue,
                Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Loop | Step::Leave(..) | Step::EndLoop(_) | Step::SinCos(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Count(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) => return false,
            };
            match to.place {
                Some(Place::Output(_)) => match holds {
                    Some(from_sample) if to.moved.is_none() && !to.saturate => sampled |= from_sample,
                    Some(_) | None => return false,
                },
                Some(Place::Temp(temp)) => {
                    for part in 0..PARTS {
                        if to.mask.get(part) != Some(&true) {
                            continue;
                        }
                        if holds == Some(true) && to.moved.is_none() && !to.saturate {
                            fresh.insert((temp, part));
                        } else {
                            fresh.remove(&(temp, part));
                        }
                    }
                }
                Some(Place::Input(_) | Place::Constant(..) | Place::Array(..) | Place::Table(_) | Place::Depth) | None => {}
            }
        }
        sampled
    }

    /// 出力への写しが運ぶもの。標本の結果のままなら `Some(true)`、0 か 1 の即値なら `Some(false)`、他は `None`。
    fn copied(to: Write, read: &Read, fresh: &BTreeSet<(usize, usize)>) -> Option<bool> {
        if read.absolute || read.negative {
            return None;
        }
        let mut literals = false;
        for (part, written) in to.mask.into_iter().enumerate() {
            if !written {
                continue;
            }
            match read.value {
                Value::Literal(words) => {
                    let word = *words.get(part)?;
                    if word != 0 && word != 1.0f32.to_bits() {
                        return None;
                    }
                    literals = true;
                }
                Value::Register { place: Place::Temp(temp), moved: None, parts } => {
                    if !fresh.contains(&(temp, *parts.get(part)?)) {
                        return None;
                    }
                }
                Value::Register { .. } => return None,
            }
        }
        Some(!literals)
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
