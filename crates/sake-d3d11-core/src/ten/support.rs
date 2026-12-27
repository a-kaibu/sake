//! 形式ごとの使い道の答え。
use super::*;

/// ある水準の装置が形に許す使い道。
#[derive(Clone, Copy, Debug)]
pub struct Support {
    /// DXGI_FORMAT の番号。
    pub format: u32,
    /// 装置の機能の水準。
    pub level: u32,
    /// D3D11 の装置の答える使い道の旗。
    pub uses: u32,
}

/// 機能の段 `level` の D3D10 の装置の CheckFormatSupport の旗。`support` は D3D11 の装置の旗。
///
/// D3D11 にだけある旗 (型付きの順序の無いアクセスと比べる集め) を落とす。集め (gather) は 10.0 に無く、10.1 では赤だけの形と動画の
/// 形にある。10.0 は符号付き正規化の形で混ぜられず、深さの形の標本を読み出せない。
///
/// # 契約
/// - 後: 上の規則の旗。D3D10 に無い形は 0 @test(sake::guests d3d10pipe::the_default_host_matches_windows) @test(tests::ten_formats_never_gain_uses)
#[must_use]
pub const fn format_support(asked: Support) -> u32 {
    let Support { format, level, uses: support } = asked;
    if after_ten(format) {
        return 0;
    }
    if format == SHARED_EXPONENT {
        return SHARED_EXPONENT_USES;
    }
    let kept = support & !(TYPED_UNORDERED | GATHER_COMPARE);
    match Profile::of(level) {
        Some(Profile::Ten) => {
            let lost = match format {
                // R16G16B16A16・R8G8B8A8・R16G16・R8G8・R16・R8 の SNORM
                13 | 31 | 37 | 51 | 58 | 63 => BLENDABLE,
                // D32_FLOAT_S8X24・D32_FLOAT・D24_UNORM_S8・D16 の深さの組
                21 | 22 | 46 | 47 => MULTISAMPLE_LOAD,
                _ => 0,
            };
            kept & !(GATHER | lost)
        }
        Some(Profile::TenOne | Profile::Emulated) | None => match format {
            21 | 41 | 46 | 54 | 56 | 58 | 61 | 63 | 100..=105 | 107..=109 => kept,
            _ => kept & !GATHER,
        },
    }
}

/// D3D11_FORMAT_SUPPORT_BLENDABLE。
pub(super) const BLENDABLE: u32 = 0x8000;

/// D3D11_FORMAT_SUPPORT_MULTISAMPLE_LOAD。
pub(super) const MULTISAMPLE_LOAD: u32 = 0x0040_0000;

/// D3D11_FORMAT_SUPPORT_SHADER_GATHER。
pub(super) const GATHER: u32 = 0x0080_0000;

/// D3D11_FORMAT_SUPPORT_TYPED_UNORDERED_ACCESS_VIEW。
pub(super) const TYPED_UNORDERED: u32 = 0x0200_0000;

/// D3D11_FORMAT_SUPPORT_SHADER_GATHER_COMPARISON。
pub(super) const GATHER_COMPARE: u32 = 0x0400_0000;

/// D3D10 の装置の R9G9B9E5_SHAREDEXP の旗。
pub(super) const SHARED_EXPONENT_USES: u32 = 0x0002_13F0;
