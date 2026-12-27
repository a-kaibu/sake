//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態。
//!
//! 中身のある所 `M` は使う側が決める。ここの計算は中身に触れない。

use super::layout::{Chain, Level, layout};
use super::unit::Unit;
use sake_save::Save;
use sake_ordered::BTreeMap;

/// 使い方 (D3D11_USAGE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Usage {
    /// D3D11_USAGE_DEFAULT。
    #[save(1)]
    Default,
    /// D3D11_USAGE_IMMUTABLE。
    #[save(2)]
    Immutable,
    /// D3D11_USAGE_DYNAMIC。
    #[save(3)]
    Dynamic,
    /// D3D11_USAGE_STAGING。
    #[save(4)]
    Staging,
}

/// D3D11_BIND_VERTEX_BUFFER。
pub const BIND_VERTEX: u32 = 1;
/// D3D11_BIND_INDEX_BUFFER。
pub const BIND_INDEX: u32 = 2;
/// D3D11_BIND_CONSTANT_BUFFER。
pub const BIND_CONSTANT: u32 = 4;
/// D3D11_BIND_SHADER_RESOURCE。
pub const BIND_SHADER: u32 = 8;
/// D3D11_BIND_STREAM_OUTPUT。
pub const BIND_STREAM: u32 = 0x10;
/// D3D11_BIND_RENDER_TARGET。
pub const BIND_TARGET: u32 = 0x20;
/// D3D11_BIND_DEPTH_STENCIL。
pub const BIND_DEPTH: u32 = 0x40;
/// D3D11_BIND_UNORDERED_ACCESS。
pub const BIND_UNORDERED: u32 = 0x80;

/// D3D11_CPU_ACCESS_WRITE。
pub const CPU_WRITE: u32 = 0x1_0000;
/// D3D11_CPU_ACCESS_READ。
pub const CPU_READ: u32 = 0x2_0000;

/// D3D11_RESOURCE_MISC_GENERATE_MIPS。
pub const MISC_MIPS: u32 = 1;
/// D3D11_RESOURCE_MISC_SHARED。
pub const MISC_SHARED: u32 = 2;
/// D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX。
pub const MISC_KEYED: u32 = 0x100;
/// 共有のハンドルを持つ旗。二つは組めない。
pub const MISC_SHARING: u32 = MISC_SHARED | MISC_KEYED;
/// D3D11_RESOURCE_MISC_SHARED_NTHANDLE。
pub const MISC_SHARED_NT: u32 = 0x800;
/// D3D11_RESOURCE_MISC_TEXTURECUBE。
pub const MISC_CUBE: u32 = 4;
/// D3D11_RESOURCE_MISC_RESOURCE_CLAMP。
pub const MISC_CLAMP: u32 = 0x80;
/// D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS。
pub const MISC_INDIRECT: u32 = 0x10;
/// D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS。
pub const MISC_RAW: u32 = 0x20;
/// D3D11_RESOURCE_MISC_BUFFER_STRUCTURED。
pub const MISC_STRUCTURED: u32 = 0x40;

/// 作ったときの追い出しの優先度 (DXGI_RESOURCE_PRIORITY_NORMAL)。
pub const NORMAL: u32 = 0x7800_0000;

/// 次元 (値は D3D11_RESOURCE_DIMENSION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Shape {
    /// ID3D11Buffer。
    #[save(1)]
    Buffer,
    /// ID3D11Texture1D。
    #[save(2)]
    Line,
    /// ID3D11Texture2D。
    #[save(3)]
    Plane,
    /// ID3D11Texture3D。
    #[save(4)]
    Volume,
}

/// 資源。
#[derive(Debug, Save)]
pub struct Resource<M> {
    /// 次元。
    #[save(1)]
    pub shape: Shape,
    /// GetDesc の書く語。
    #[save(2)]
    pub desc: Vec<u32>,
    /// 形 (DXGI_FORMAT、バッファは 0)。
    #[save(3)]
    pub format: u32,
    /// 画素の単位 (バッファは 1 バイト)。
    #[save(4)]
    pub unit: Unit,
    /// 段の数 (`levels` の長さ)。
    #[save(5)]
    pub mips: u32,
    /// 枚の数。
    #[save(6)]
    pub array: u32,
    /// 画素ごとの標本の数。
    #[save(7)]
    pub samples: u32,
    /// 使い方。
    #[save(8)]
    pub usage: Usage,
    /// 結び先の旗。
    #[save(9)]
    pub bind: u32,
    /// CPU の触り方の旗。
    #[save(10)]
    pub cpu: u32,
    /// その他の旗。
    #[save(11)]
    pub misc: u32,
    /// 追い出しの優先度 (DXGI_RESOURCE_PRIORITY)。
    #[save(12)]
    pub priority: u32,
    /// 使う段の下限 (単精度のビットの並び)。
    #[save(13)]
    pub floor: u32,
    /// 段の並び。
    #[save(14)]
    pub levels: Vec<Level>,
    /// 中身。
    #[save(15)]
    pub memory: M,
    /// 版1の説明のテクスチャの並べ方 (D3D11_TEXTURE_LAYOUT)。版0で作った物とバッファは 0。
    #[save(16, absent = 0)]
    pub layout: u32,
    /// 番地を渡さない Map で開いている番と、その写し方 (D3D11_MAP)。
    #[save(17, absent = BTreeMap::new())]
    pub opened: BTreeMap<u32, u32>,
}

/// 番の段と枚。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subresource {
    /// 段。
    pub level: u32,
    /// 枚。
    pub slice: u32,
}

/// 一つの番 (段と枚)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 段。
    pub level: Level,
    /// 中身の中の先頭。
    pub offset: u32,
}

impl<M> Resource<M> {
    /// 番の数。
    ///
    /// # 契約
    /// - 後: 段の数と枚の数の積 (どちらも作るときに上限を確かめた) @test(sake::guests d3d11use::the_default_host_matches_windows)
    #[must_use]
    pub const fn subs(&self) -> u32 {
        self.mips.saturating_mul(self.array)
    }

    /// 番 `sub` (D3D11CalcSubresource の番号) の段と先頭。
    ///
    /// # 契約
    /// - 拒む: 番の外なら `None`
    /// - 後: 段は `sub` を段の数で割った余り、枚は商 @test(sake::guests d3d11use::the_default_host_matches_windows)
    #[must_use]
    pub fn part(&self, sub: u32) -> Option<Part> {
        let (slice, level) = (sub.checked_div(self.mips)?, sub.checked_rem(self.mips)?);
        self.at(Subresource { level, slice })
    }

    /// 段 `level`・枚 `slice` の段と先頭。
    ///
    /// # 契約
    /// - 拒む: 外なら `None`
    /// - 後: その段と、枚の先頭 @test(sake::guests d3d11use::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, Subresource { level, slice }: Subresource) -> Option<Part> {
        let level = *self.levels.get(usize::try_from(level).ok()?)?;
        if slice >= self.array {
            return None;
        }
        let offset = level.offset.checked_add(level.slice.checked_mul(slice)?)?;
        Some(Part { level, offset })
    }

    /// 中身のバイト数。
    ///
    /// # 契約
    /// - 拒む: 段が無いか、32 ビットに収まらなければ `None`
    /// - 後: 全ての段と枚を置く大きさ (バッファは作るときの大きさ) @test(sake::guests d3d11use::the_default_host_matches_windows)
    #[must_use]
    pub fn total(&self) -> Option<u32> {
        let first = self.levels.first()?;
        if self.shape == Shape::Buffer {
            return Some(first.slice);
        }
        layout(self.unit, Chain { size: first.size, mips: self.mips, array: self.array }).map(|(_, len)| len)
    }

    /// 確保するバイト数。
    ///
    /// # 契約
    /// - 拒む: [`Resource::total`] が無いか、符号付きの 32 ビットに収まらなければ `None`
    /// - 後: [`Resource::total`] の値 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub fn allocation(&self) -> Option<u32> {
        self.total().filter(|len| *len <= i32::MAX.unsigned_abs())
    }

    /// 中身を `memory` に替えた資源。
    #[must_use]
    pub fn holding<N>(self, memory: N) -> Resource<N> {
        let Resource { shape, desc, format, unit, mips, array, samples, usage, bind, cpu, misc, priority, floor, levels, memory: _, layout, opened } = self;
        Resource { shape, desc, format, unit, mips, array, samples, usage, bind, cpu, misc, priority, floor, levels, memory, layout, opened }
    }
}

/// 渡された `bits` (単精度) から作る、使う段の下限。
///
/// # 契約
/// - 拒む: 正の無限大か非数なら `None` (前の下限のまま)
/// - 後: 0 に近すぎて指数の無い数は同じ符号の 0、他は `bits` @test(sake::guests d3d11tags::the_default_host_matches_windows) @kani(d3d11_level_floor)
#[must_use]
pub const fn level_floor(bits: u32) -> Option<u32> {
    let number = f32::from_bits(bits);
    if number.is_nan() || bits == f32::INFINITY.to_bits() {
        None
    } else if number.is_subnormal() {
        Some(bits & 0x8000_0000)
    } else {
        Some(bits)
    }
}

/// 使い方 `usage` と結び先の旗 `bind` の資源の使い道 (DXGI_USAGE)。
///
/// # 契約
/// - 後: シェーダの入力・描く先・順番の無い見え方の旗の和に、DYNAMIC なら DXGI_CPU_ACCESS_DYNAMIC (1)、STAGING なら DXGI_CPU_ACCESS_SCRATCH (3) を足した値。他の結び先は現れない @test(sake::guests dxgiresource::the_default_host_matches_windows) @kani(d3d11_usage_flags)
#[flux_rs::spec(fn(Usage, u32) -> u32)]
#[must_use]
pub const fn purpose(usage: Usage, bind: u32) -> u32 {
    const INPUT: u32 = 0x10;
    const OUTPUT: u32 = 0x20;
    const UNORDERED: u32 = 0x400;
    let access = match usage {
        Usage::Default | Usage::Immutable => 0,
        Usage::Dynamic => 1,
        Usage::Staging => 3,
    };
    access
        | if bind & BIND_SHADER != 0 { INPUT } else { 0 }
        | if bind & BIND_TARGET != 0 { OUTPUT } else { 0 }
        | if bind & BIND_UNORDERED != 0 { UNORDERED } else { 0 }
}
