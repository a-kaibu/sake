//! 資源をゲストのメモリに写す写し方と、資源の面としての説明。

use super::resource::{CPU_READ, CPU_WRITE, Resource, Shape, Usage};

/// 写そうとする資源。
#[derive(Clone, Copy, Debug)]
pub struct MapTarget {
    /// 形。
    pub shape: Shape,
    /// 使い方。
    pub usage: Usage,
    /// CPU の触り方の旗。
    pub cpu: u32,
}

/// 資源 `found` を、写し方 `kind` (D3D11_MAP) で写せるか。
///
/// # 契約
/// - 後: DYNAMIC は WRITE_DISCARD と、バッファだけは WRITE_NO_OVERWRITE、STAGING は READ・WRITE・READ_WRITE のうち CPU の触り方が許すもの、他はどれも写せない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11nooverwrite::the_default_host_matches_windows) @kani(d3d11_map_kinds)
///
/// 篩型で絞らない: 写し方はどの値でも (全ての語で定まる)
#[must_use]
pub const fn allowed(found: MapTarget, kind: u32) -> bool {
    let MapTarget { shape, usage, cpu } = found;
    match (usage, kind) {
        (Usage::Dynamic, 4) => true,
        (Usage::Dynamic, 5) => matches!(shape, Shape::Buffer),
        (Usage::Staging, 1) => cpu & CPU_READ != 0,
        (Usage::Staging, 2) => cpu & CPU_WRITE != 0,
        (Usage::Staging, 3) => cpu & (CPU_READ | CPU_WRITE) == CPU_READ | CPU_WRITE,
        _ => false,
    }
}

/// 中身を読み書きする写し方 (D3D11_MAP の READ・WRITE・READ_WRITE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// D3D11_MAP_READ。
    Read,
    /// D3D11_MAP_WRITE。
    Write,
    /// D3D11_MAP_READ_WRITE。
    Both,
}

impl Access {
    /// 写し方 `kind` (D3D11_MAP)。
    ///
    /// # 契約
    /// - 拒む: 捨てる写し方と無い写し方は `None`
    /// - 後: 1 は読み、2 は書き、3 は両方 @test(sake::guests d3d11subres::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 写し方はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn of(kind: u32) -> Option<Self> {
        match kind {
            1 => Some(Self::Read),
            2 => Some(Self::Write),
            3 => Some(Self::Both),
            _ => None,
        }
    }

    /// 読みを含むか。
    #[must_use]
    pub const fn reads(self) -> bool {
        matches!(self, Self::Read | Self::Both)
    }

    /// 書きを含むか。
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Self::Write | Self::Both)
    }
}

/// 番地を渡さない (ppData が NULL の) Map を、形 `shape`・使い方 `usage`・CPU の触り方 `cpu` の資源が写し方 `access` で受けるか。
///
/// # 契約
/// - 後: DEFAULT のテクスチャで、CPU の触り方が写し方を許すものだけ真 @test(sake::guests d3d11subres::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[must_use]
pub const fn openable(shape: Shape, usage: Usage, cpu: u32, access: Access) -> bool {
    let readable = !access.reads() || cpu & CPU_READ != 0;
    let writable = !access.writes() || cpu & CPU_WRITE != 0;
    matches!(usage, Usage::Default) && !matches!(shape, Shape::Buffer) && readable && writable
}

/// 旗 DXGI_MAP_READ。
const READ: u32 = 1;

/// 旗 DXGI_MAP_WRITE。
const WRITE: u32 = 2;

/// 旗 DXGI_MAP_DISCARD。
const DISCARD: u32 = 4;

/// 使い方 `usage` の面の旗 `flags` (DXGI_MAP) に当たる、D3D11_MAP の写し方。
///
/// # 契約
/// - 拒む: DXGI が断る組なら `None` (0、写せない使い方、STAGING の DISCARD、DYNAMIC の READ と WRITE の無い DISCARD)
/// - 後: DISCARD なら WRITE_DISCARD (4)、他は READ と WRITE の旗の和 (どちらも無ければ、どの写し方でもない 0) @test(sake::guests dxgisurface::the_default_host_matches_windows) @kani(d3d11_surface_maps)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Usage, u32) -> Option<u32>)]
#[must_use]
pub const fn mapping(usage: Usage, flags: u32) -> Option<u32> {
    let (read, write, discard) = (flags & READ != 0, flags & WRITE != 0, flags & DISCARD != 0);
    let refused = match usage {
        Usage::Default | Usage::Immutable => true,
        Usage::Staging => discard,
        Usage::Dynamic => read || discard && !write,
    };
    if refused || flags == 0 {
        None
    } else if discard {
        Some(4)
    } else {
        Some(flags & (READ | WRITE))
    }
}

/// 資源の面の説明 (DXGI_SURFACE_DESC): 幅・高さ・形・標本の数と質。
///
/// # 契約
/// - 拒む: 面の無い 3D のテクスチャは `None`
/// - 後: 1D のテクスチャは高さ 1、バッファは幅がバイト数で高さ 1、2D でなければ標本は一つ @test(sake::guests dxgisurface::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn<M>(&Resource<M>) -> Option<[u32; _]>)]
#[must_use]
pub const fn described<M>(resource: &Resource<M>) -> Option<[u32; 5]> {
    match (resource.shape, resource.desc.as_slice()) {
        (Shape::Plane, [width, height, _, _, format, samples, grade, ..]) => Some([*width, *height, *format, *samples, *grade]),
        (Shape::Buffer | Shape::Line, [width, ..]) => Some([*width, 1, resource.format, 1, 0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
