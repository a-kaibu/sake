//! DXGI の面から作るビットマップの、形式と選択肢の答え (guest/d2dsurface.golden)。

use super::{Refused, Unmeasured};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_d3d11_core::lives::Id;
use sake_save::Save;
use sake_vector::form::{BGRA, BGRX, Format, RGBA, Requested};
use sake_vector::real::Real;

/// D2D1_BITMAP_OPTIONS_TARGET。
pub const TARGET: u32 = 1;
/// D2D1_BITMAP_OPTIONS_CANNOT_DRAW。
pub const CANNOT_DRAW: u32 = 2;
/// D2D1_BITMAP_OPTIONS_CPU_READ。
const CPU_READ: u32 = 4;
/// CPU で読むビットマップの選択肢。
pub const READBACK: u32 = CPU_READ | CANNOT_DRAW;
/// D2D1_ALPHA_MODE_PREMULTIPLIED。
pub const PREMULTIPLIED: u32 = 1;
/// D2D1_ALPHA_MODE_IGNORE。
const IGNORE: u32 = 3;
/// DXGI_FORMAT_R32G32B32A32_FLOAT・R10G10B10A2_UNORM・R8G8B8A8_UNORM・B8G8R8A8_UNORM・B8G8R8A8_UNORM_SRGB: 透けを持っても
/// 無いことにしてもよい形式。
const EITHER: [u32; 5] = [2, 10, 28, 87, 91];
/// DXGI_FORMAT_R8_UNORM と B8G8R8X8_UNORM: 透けを無いことにして、描く先にしないときだけ作れる形式。
const OPAQUE: [u32; 2] = [61, 88];
/// DXGI_FORMAT_A8_UNORM: 透けを掛けた値としてだけ作れる形式。
const COVERAGE: u32 = 65;

/// 記述 (D2D1_BITMAP_PROPERTIES1) の、形式と透けの扱いと選択肢。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Asked {
    /// DXGI_FORMAT (0 は面の形式)。
    pub format: u32,
    /// D2D1_ALPHA_MODE。
    pub alpha: u32,
    /// D2D1_BITMAP_OPTIONS。
    pub options: u32,
}

/// 描かれる面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    /// 形式 (DXGI_FORMAT)。
    pub format: u32,
    /// 結び付け (D3D11_BIND_FLAG)。
    pub bind: u32,
}

/// 面から、記述 `asked` (NULL なら `None`) のビットマップを作る答え。
///
/// # 契約
/// - 拒む: 測っていない結び付け・形式・透けの扱い・選択肢は [`Refused::Unmeasured`]
/// - 後: 記述が無ければ、透けを掛けた値で、選択肢は面の結び付けで決まる。CPU で読む選択肢と、面の結び付けに合わない選択肢は E_INVALIDARG、その後で調べる形式に合わない透けの扱いは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。作れれば面の形式と透けの扱いと選択肢 @kani(d2d_surface_bitmaps) @test(sake-d2d1-core surface::tests) @test(sake::guests d2dsurface::the_default_host_matches_windows)
pub fn judge(Surface { format, bind }: Surface, asked: Option<Asked>) -> Result<(Format, u32), Refused> {
    if !matches!(bind, BIND_SHADER | BIND_TARGET) && bind != BIND_SHADER | BIND_TARGET {
        return Err(Refused::Unmeasured(Unmeasured::Surface));
    }
    let (opaque, coverage) = (OPAQUE.contains(&format), format == COVERAGE);
    if !(opaque || coverage || EITHER.contains(&format)) {
        return Err(Refused::Unmeasured(Unmeasured::Format));
    }
    let (draws, targets) = (bind & BIND_SHADER != 0, bind & BIND_TARGET != 0);
    let (alpha, options) = match asked {
        None => (PREMULTIPLIED, match (targets, draws) {
            (false, _) => 0,
            (true, true) => TARGET,
            (true, false) => TARGET | CANNOT_DRAW,
        }),
        Some(Asked { format: named, alpha, options }) => {
            if (named != 0 && named != format) || !matches!(alpha, PREMULTIPLIED | IGNORE) {
                return Err(Refused::Unmeasured(Unmeasured::Format));
            }
            if options > CPU_READ {
                return Err(Refused::Unmeasured(Unmeasured::Options));
            }
            (alpha, options)
        }
    };
    if options == CPU_READ || (options & TARGET != 0 && !targets) || (options & CANNOT_DRAW == 0 && !draws) {
        return Err(Refused::Argument);
    }
    let fits = if opaque {
        alpha == IGNORE && options & TARGET == 0
    } else {
        !coverage || alpha == PREMULTIPLIED
    };
    if fits { Ok((Format { code: format, alpha }, options)) } else { Err(Refused::PixelFormat) }
}

/// CreateBitmap1 の選択肢の無いビットマップに、`asked` を頼んだときの形式。
///
/// # 契約
/// - 拒む: 色の形式の透けを掛けない値と指定の無い値と、形式の指定の無いものは `PixelFormat`。他の測っていない組は `Unmeasured`
/// - 後: 頼んだとおりの組 (guest/d2dmake1.golden) @test(sake_d2d1_core::surface::tests::plain_bitmaps_take_the_measured_formats) @test(sake::guests d2dmake1::the_default_host_matches_windows)
pub const fn plain_format(Requested { code, alpha }: Requested) -> Result<Format, Refused> {
    match (code, alpha) {
        (BGRA | RGBA, PREMULTIPLIED | IGNORE) | (BGRX, IGNORE) | (COVERAGE, PREMULTIPLIED) => Ok(Format { code, alpha }),
        (BGRA, 0 | STRAIGHT) | (0, 0 | PREMULTIPLIED) => Err(Refused::PixelFormat),
        _ => Err(Refused::Unmeasured(Unmeasured::Options)),
    }
}

/// D2D1_ALPHA_MODE_STRAIGHT。
const STRAIGHT: u32 = 2;

#[cfg(test)]
mod tests;

/// 面のビットマップが持つ、面の参照の数。
pub const SURFACE_REFS: u32 = 2;

/// 面のビットマップ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shared {
    /// 面の資源 (dxgi のオブジェクトの表の番号)。
    pub surface: Id,
    /// 画素の幅と高さ。
    pub pixels: [u32; 2],
    /// 形式と透けの扱い。
    pub format: Format,
    /// 横と縦の一インチの点の数 (渡された値のまま)。
    pub dots: [Real; 2],
    /// D2D1_BITMAP_OPTIONS。
    pub options: u32,
}
