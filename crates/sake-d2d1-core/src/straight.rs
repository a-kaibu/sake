//! DXGI の面へ直に描く描画先の、記述の答え (guest/d2dstraight.golden)。

use super::{Refused, Unmeasured};
use sake_d3d11_core::resource::BIND_SHADER;
use sake_vector::form::{BGRA, Format, IGNORED, PREMULTIPLIED, RGBA};
use sake_vector::real::Real;

/// D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE。
const GDI_COMPATIBLE: u32 = 2;
/// DXGI_FORMAT_B8G8R8X8_UNORM: 描画先にできない面の形式。
pub const BGRX: u32 = 88;

/// 描画先の記述 (D2D1_RENDER_TARGET_PROPERTIES) の、種類・形式・透けの扱い・使い方・機能の度合い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Described {
    /// D2D1_RENDER_TARGET_TYPE。
    pub kind: u32,
    /// DXGI_FORMAT (0 は面の形式)。
    pub code: u32,
    /// D2D1_ALPHA_MODE。
    pub alpha: u32,
    /// D2D1_RENDER_TARGET_USAGE。
    pub usage: u32,
    /// D2D1_FEATURE_LEVEL。
    pub level: u32,
}

/// 形式 `format`・結び付け `bind` の面へ、記述 `wanted` で直に描く描画先を作る答え。`dots` は記述の点の数が正しければその数。
///
/// # 契約
/// - 拒む: 測っていない種類・透けの扱い・使い方・面の形式は [`Refused::Unmeasured`]
/// - 後: ソフトウェアの描画の種類、誤った点の数、知らない機能の度合いと使い方、面と違う形式は E_INVALIDARG。その後で、B8G8R8X8 の面と、
///   透けの扱いが掛けた色でも見ないでもない記述は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT、次に GDI に合わせる使い方と
///   シェーダーから読めるだけの面は E_INVALIDARG。作れれば面の形式と記述の透けの扱いと点の数 @kani(d2d_straight_targets) @test(sake::guests d2dstraight::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
pub const fn judge(wanted: Described, dots: Option<[Real; 2]>, format: u32, bind: u32) -> Result<(Format, [Real; 2]), Refused> {
    let Described { kind, code, alpha, usage, level } = wanted;
    if kind > 3 {
        return Err(Refused::Unmeasured(Unmeasured::Options));
    }
    if !matches!(format, BGRA | RGBA | BGRX) {
        return Err(Refused::Unmeasured(Unmeasured::Format));
    }
    let (false, Some(dots), true) = (matches!(kind, 1 | 3), dots, matches!(level, 0 | 0x9100 | 0xA000)) else {
        return Err(Refused::Argument);
    };
    match usage {
        0..=2 => {}
        4 => return Err(Refused::Argument),
        _ => return Err(Refused::Unmeasured(Unmeasured::Options)),
    }
    if code != 0 && code != format {
        return Err(Refused::Argument);
    }
    if format == BGRX || matches!(alpha, 0 | 2) {
        return Err(Refused::PixelFormat);
    }
    if !matches!(alpha, PREMULTIPLIED | IGNORED) {
        return Err(Refused::Unmeasured(Unmeasured::Format));
    }
    if usage == GDI_COMPATIBLE || bind == BIND_SHADER {
        return Err(Refused::Argument);
    }
    Ok((Format { code: format, alpha }, dots))
}

#[cfg(test)]
mod tests;
