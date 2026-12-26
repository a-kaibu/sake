//! 資源をゲストのメモリに写す写し方と、資源の面としての説明。

use super::resource::{CPU_READ, CPU_WRITE, Resource, Shape, Usage};

/// 形 `shape`・使い方 `usage`・CPU の触り方 `cpu` の資源を、写し方 `kind` (D3D11_MAP) で写せるか。
///
/// # 契約
/// - 後: DYNAMIC は WRITE_DISCARD と、バッファだけは WRITE_NO_OVERWRITE、STAGING は READ・WRITE・READ_WRITE のうち CPU の触り方が許すもの、他はどれも写せない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11nooverwrite::the_default_host_matches_windows) @kani(d3d11_map_kinds)
///
/// 篩型で絞らない: 写し方はどの値でも (全ての語で定まる)
#[must_use]
pub const fn allowed(shape: Shape, usage: Usage, cpu: u32, kind: u32) -> bool {
    match (usage, kind) {
        (Usage::Dynamic, 4) => true,
        (Usage::Dynamic, 5) => matches!(shape, Shape::Buffer),
        (Usage::Staging, 1) => cpu & CPU_READ != 0,
        (Usage::Staging, 2) => cpu & CPU_WRITE != 0,
        (Usage::Staging, 3) => cpu & (CPU_READ | CPU_WRITE) == CPU_READ | CPU_WRITE,
        _ => false,
    }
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
