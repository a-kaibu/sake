//! 装置の能力を尋ねる方法: CheckFormatSupport、CheckMultisampleQualityLevels、CheckFeatureSupport。表は [`crate::formats`]。
//!
//! 実機 (guest/d3d11device.golden・d3d11formats.golden・d3d11later.golden): 「Microsoft Basic Render Driver」の装置の答え。

use sake_winapi::args::{ComObject, DataLength, DxgiFormat, Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::describing::Described;
use super::device::FormatUse;
use super::lookup;
use crate::cases::D3d11CoreCase;
use crate::features::{self, Question};
use crate::formats::{NoLevels, RGBA8_UNORM, Sampled, entry, flagged_quality, quality, samples, support};
use crate::ten::after_ten;

/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// D3D11_FEATURE_FORMAT_SUPPORT。
const FORMAT_SUPPORT: u32 = 2;
/// D3D11_FEATURE_FORMAT_SUPPORT2。
const FORMAT_SUPPORT2: u32 = 3;
/// DXGI_FORMAT_R8G8B8A8_UNORM の InFormatSupport2。
const RGBA8_SUPPORT2: u32 = 0x106C0;

/// 使い道の旗 `uses` を `out` へ書く。旗が無ければ E_FAIL。
fn written(mut view: Described<'_>, uses: u32, out: Va) -> Result<Answer, Halt> {
    view.guest.write(out, &uses.to_le_bytes())?;
    Ok(Answer::new(if uses == 0 { E_FAIL } else { 0 }))
}

/// ID3D11Device::CheckFormatSupport。
///
/// # 契約
/// - 拒む: 装置でない、書けない出力先 (NULL も)
/// - 後: 使い道の旗を書いて S_OK。使い道の無い形と、名のある番号の外の形は 0 を書いて E_FAIL @test(sake_d3d11_core::object::capabilities::tests::a_format_tells_its_uses) @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11formats::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_format_support(view: Described<'_>, (this, format, out): (ComObject, DxgiFormat, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    written(view, support(format.0), out)
}

/// ID3D10Device1::CheckFormatSupport。
///
/// # 契約
/// - 拒む: 装置でない、書けない出力先 (NULL も)
/// - 後: D3D10 の装置としての使い道の旗を書いて S_OK。旗が無ければ 0 を書いて E_FAIL @test(sake_d3d11_core::object::capabilities::tests::a_format_tells_its_uses) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_format_support10(view: Described<'_>, (this, format, out): (ComObject, DxgiFormat, Va)) -> Result<Answer, Halt> {
    let (_, device) = lookup::device(view.objects, this.0)?;
    let uses = device.ten_support(FormatUse { format: format.0, support: support(format.0) });
    written(view, uses, out)
}

/// 段の数の答え `levels` を `out` へ書く。
fn told(mut view: Described<'_>, levels: Result<u32, NoLevels>, out: Va) -> Result<Answer, Halt> {
    let (levels, answer) = match levels {
        _ if out.get() == 0 => return Ok(Answer::new(E_INVALIDARG)),
        Err(NoLevels::Format) => return Ok(Answer::new(E_INVALIDARG)),
        Err(NoLevels::Count) => (0, E_FAIL),
        Ok(levels) => (levels, 0),
    };
    view.guest.write(out, &levels.to_le_bytes())?;
    Ok(Answer::new(answer))
}

/// ID3D11Device::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でない、書けない出力先
/// - 後: 形が無いか出力先が NULL なら何も書かず E_INVALIDARG。他は段の数を書いて S_OK で、段を答えない数なら 0 を書いて E_FAIL @test(sake_d3d11_core::object::capabilities::tests::one_sample_has_one_level) @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11formats::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_multisample_quality_levels(view: Described<'_>, (this, format, count, out): (ComObject, DxgiFormat, DataLength, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    told(view, quality(samples(format.0), count.0), out)
}

/// ID3D10Device1::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でない、書けない出力先
/// - 後: D3D10 より後の形は何も書かず E_INVALIDARG。他は D3D11 と同じ @test(sake_d3d11_core::object::capabilities::tests::one_sample_has_one_level) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_multisample_quality_levels10(view: Described<'_>, args: (ComObject, DxgiFormat, DataLength, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, args.0.0)?;
    if after_ten(args.1.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    check_multisample_quality_levels(view, args)
}

/// ID3D11Device2::CheckMultisampleQualityLevels1。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗、書けない出力先
/// - 後: 形が無いか出力先が NULL なら何も書かず E_INVALIDARG。他は段の数を書いて S_OK で、段を答えない数なら 0 を書いて E_FAIL @test(sake_d3d11_core::object::capabilities::tests::one_sample_has_one_level) @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_multisample_quality_levels1(view: Described<'_>, (this, format, count, flags, out): (ComObject, DxgiFormat, DataLength, Flags, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    let levels = flagged_quality(Sampled { format: format.0, count: count.0, flags: flags.0 }).ok_or_else(|| Halt::Refused(D3d11CoreCase::SampleFlags.into()))?;
    told(view, levels, out)
}

/// ID3D11Device::CheckFeatureSupport。
///
/// # 契約
/// - 拒む: 装置でない、読み書きできない番地、測っていない形の 3 番
/// - 後: 番号と大きさが合えば語を書いて S_OK、合わなければ何も書かず E_INVALIDARG。2 番は渡した形の CheckFormatSupport と同じ語 @test(sake_d3d11_core::object::capabilities::tests::a_format_support_feature_matches_the_format_uses) @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_feature_support(mut view: Described<'_>, (this, feature, data, size): (ComObject, ValueType, Va, DataLength)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    let Some((words, longer)) = features::answer(Question { feature: feature.0, size: size.0 }) else {
        return Ok(Answer::new(E_INVALIDARG));
    };
    let mut words = words.to_vec();
    if longer {
        words.push(0);
    }
    if feature.0 == FORMAT_SUPPORT || feature.0 == FORMAT_SUPPORT2 {
        let format = u32::from_le_bytes(view.guest.read(data)?);
        let uses = match (feature.0, format) {
            (FORMAT_SUPPORT, _) => entry(format).map(|(uses, _)| uses).ok_or_else(|| Halt::Refused(D3d11CoreCase::Format.into()))?,
            (_, RGBA8_UNORM) => RGBA8_SUPPORT2,
            _ => return Err(Halt::Refused(D3d11CoreCase::FeatureFormat.into())),
        };
        words = vec![format, uses];
    }
    let mut at = data;
    for word in words {
        view.guest.write(at, &word.to_le_bytes())?;
        at = at.wrapping_add(4);
    }
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests;
