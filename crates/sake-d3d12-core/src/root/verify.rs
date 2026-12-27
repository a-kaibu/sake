//! 根の署名の検査。根の旗、パラメーターを番号の順、静的なサンプラーを番号の順に見て、初めの誤り一つ ([`Fault`]) を知らせる。
//!
//! 知らせの文は [`Fault::text`]。直列化できるのは検査を通った記述 ([`Verified`]) だけで、他の所では作れない。

use super::{APPEND, Asked, Body, Class, DATA_VOLATILE, DESCRIPTORS_VOLATILE, Parameter, RANGE_SAMPLER, Range, Root, Sampler, UNBOUNDED};
mod faults;
pub use faults::{Fault, Warning};
mod samplers;
use samplers::{sampler_fields, bind};
mod tables;
pub(super) use tables::{root_flags};
use tables::{visible, parameter_binds};
#[cfg(kani)]
pub(super) use samplers::{filter_known, filter_unnormalized, meets};
#[cfg(kani)]
pub(super) use tables::{Next, descriptor_flags, placed, range_flags};

/// 直列化の入口が拒む根の旗 (31 番のビットは見ない)。
const ROOT_FLAGS_REFUSED: u32 = 0x7FFF_F000;
/// D3D12_ROOT_SIGNATURE_FLAG_LOCAL_ROOT_SIGNATURE。
const LOCAL: u32 = 0x80;
/// DATA_STATIC_WHILE_SET_AT_EXECUTE。
const DATA_STATIC_WHILE_SET: u32 = 4;
/// DATA_STATIC。
const DATA_STATIC: u32 = 8;
/// DATA_* の旗。
const DATA: u32 = DATA_VOLATILE | DATA_STATIC_WHILE_SET | DATA_STATIC;
/// DESCRIPTORS_STATIC_KEEPING_BUFFER_BOUNDS_CHECKS。
const BOUNDS_CHECKS: u32 = 0x1_0000;
/// D3D12_SAMPLER_FLAG_UINT_BORDER_COLOR。
const UINT_BORDER: u32 = 1;
/// D3D12_SAMPLER_FLAG_NON_NORMALIZED_COORDINATES。
const UNNORMALIZED: u32 = 2;
/// フィルターの還元の種類のビット (0x80 比べる、0x100 最小、0x180 最大)。
const FILTER_REDUCTION: u32 = 0x180;
/// 比べるフィルター。
const FILTER_COMPARISON: u32 = 0x80;
/// D3D12_FILTER_ANISOTROPIC。
const FILTER_ANISOTROPIC: u32 = 0x55;
/// 縮小・拡大・ミップの線形のビット。
const FILTER_LINEAR: u32 = 0x15;
/// 縮小と拡大の線形のビット。
const FILTER_MIN_MAG: u32 = 0x14;
/// MipLODBias の下の端。
const BIAS_LEAST: f32 = -16.0;
/// MipLODBias の上の端。
const BIAS_MOST: f32 = 15.99;
/// MaxAnisotropy の上の端。
const ANISOTROPY_MOST: u32 = 16;

/// 見える段 (D3D12_SHADER_VISIBILITY)。並びは番号の順で、重なりの相手を探す順でもある。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// 全ての段。
    All,
    /// 頂点。
    Vertex,
    /// ハル。
    Hull,
    /// ドメイン。
    Domain,
    /// ジオメトリ。
    Geometry,
    /// ピクセル。
    Pixel,
    /// 増幅。
    Amplification,
    /// メッシュ。
    Mesh,
}

impl Stage {
    /// 番号 `number` の段。
    ///
    /// # 契約
    /// - 拒む: 0〜7 でなければ `None`
    /// - 後: d3d12.h の番号の段 @test(sake::guests d3d12root::the_default_host_matches_windows)
    pub(super) const fn of(number: u32) -> Option<Stage> {
        Some(match number {
            0 => Stage::All,
            1 => Stage::Vertex,
            2 => Stage::Hull,
            3 => Stage::Domain,
            4 => Stage::Geometry,
            5 => Stage::Pixel,
            6 => Stage::Amplification,
            7 => Stage::Mesh,
            _ => return None,
        })
    }

    /// 知らせの文の中の名前。
    ///
    /// # 契約
    /// - 後: D3D12_SHADER_VISIBILITY_ の後の名前 @test(sake::guests d3d12root::the_default_host_matches_windows)
    pub(super) const fn name(self) -> &'static str {
        match self {
            Stage::All => "ALL",
            Stage::Vertex => "VERTEX",
            Stage::Hull => "HULL",
            Stage::Domain => "DOMAIN",
            Stage::Geometry => "GEOMETRY",
            Stage::Pixel => "PIXEL",
            Stage::Amplification => "AMPLIFICATION",
            Stage::Mesh => "MESH",
        }
    }
}

/// 最後の位置の次 (2 の 32 乗)。
const END: u64 = 1 << 32;

/// 誤りのある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// パラメーター。
    Parameter(u32),
    /// 表の中の範囲。
    Slot {
        /// パラメーターの番号。
        parameter: u32,
        /// 表の中の番号。
        slot: u32,
    },
    /// 静的なサンプラー。
    Sampler(u32),
}

/// 登録の範囲: 族と空間の中の、両端を含む区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// 族。
    pub(super) class: Class,
    /// 空間。
    pub(super) space: u32,
    /// 見える段。
    pub(super) stage: Stage,
    /// 初めの登録。
    pub(super) first: u32,
    /// 終わりの登録。
    pub(super) last: u32,
    /// 置いた所。
    pub(super) place: Place,
}

/// サンプラーの軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// AddressU。
    U,
    /// AddressV。
    V,
    /// AddressW。
    W,
}

/// 検査を通った記述。[`verify`] だけが作る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    root: Root<Body>,
    warning: Option<Warning>,
}

impl Verified {
    /// 記述。
    #[must_use]
    pub const fn root(&self) -> &Root<Body> {
        &self.root
    }
}

/// 記述 `root` を直列化の入口の規則で検査する。
///
/// # 契約
/// - 拒む: 根の旗、パラメーター、サンプラーの順の初めの誤り
/// - 後: 検査を通った記述と、語の数が 0 の定数の知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
pub fn verify(root: Root<Asked>) -> Result<Verified, Fault> {
    let local = root_flags(root.flags)?;
    let mut bound = Vec::new();
    let mut warning = None;
    let mut parameters = Vec::new();
    for (number, parameter) in (0u32..).zip(root.parameters) {
        let stage = visible(parameter.visibility, local, Place::Parameter(number))?;
        let body = parameter.body.map_err(|kind| Fault::ParameterType(kind, number))?;
        if let Some(said) = parameter_binds(&body, stage, number, &mut bound)? {
            warning = Some(said);
        }
        parameters.push(Parameter { visibility: parameter.visibility, body });
    }
    for (number, sampler) in (0u32..).zip(&root.samplers) {
        let place = Place::Sampler(number);
        let stage = visible(sampler.visibility, local, place)?;
        sampler_fields(sampler)?;
        bind(&mut bound, Binding { class: Class::Sampler, space: sampler.space, stage, first: sampler.reg, last: sampler.reg, place })?;
    }
    Ok(Verified { root: Root { parameters, samplers: root.samplers, flags: root.flags }, warning })
}
