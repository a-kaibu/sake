//! ID3D11Device::CheckFeatureSupport。

use sake_d3d11_core::features::{Question, answer};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, ValueType};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::put_words;
use crate::dxgi::{Dxgi, E_INVALIDARG};
use sake::win::ole32::com::S_OK;

/// D3D11_FEATURE_FORMAT_SUPPORT。
const FORMAT_SUPPORT: u32 = 2;
/// D3D11_FEATURE_FORMAT_SUPPORT2。
const FORMAT_SUPPORT2: u32 = 3;
/// DXGI_FORMAT_R8G8B8A8_UNORM の InFormatSupport2。
const RGBA8_SUPPORT2: u32 = 0x106C0;

/// ID3D11Device::CheckFeatureSupport。
///
/// # 契約
/// - 拒む: 装置でない、読み書きできない番地、測っていない形の 3 番なら `End`
/// - 後: 番号と大きさが合えば語を書いて S_OK、合わなければ何も書かず E_INVALIDARG。2 番は渡した形の CheckFormatSupport と同じ語 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn check_feature_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, feature, data, size): (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckFeatureSupport";
    ctx.dll().device(API, this.0)?;
    let Some((words, longer)) = answer(Question { feature: feature.0, size: size.0 }) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    let mut words = words.to_vec();
    if longer {
        words.push(0);
    }
    if feature.0 == FORMAT_SUPPORT || feature.0 == FORMAT_SUPPORT2 {
        let format: u32 = abi::read_value(ctx.process(), ctx.env(), data).or_unsupported(API, D3d11Case::BadPointer)?;
        let support = match (feature.0, format) {
            (FORMAT_SUPPORT, _) => super::formats::of(API, format)?,
            (_, sake_d3d11_core::formats::RGBA8_UNORM) => RGBA8_SUPPORT2,
            _ => return Err(unsupported(API, D3d11Case::FeatureFormat)),
        };
        words = vec![format, support];
    }
    put_words(ctx, API, data, words)?;
    Ok(Reply::Return(S_OK))
}
