//! ID3D11Device::CheckFeatureSupport の答えの表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::put;
use crate::win::dxgi::{Dxgi, E_INVALIDARG};
use crate::win::ole32::com::S_OK;

/// D3D11_FEATURE_FORMAT_SUPPORT。
const FORMAT_SUPPORT: u32 = 2;
/// D3D11_FEATURE_FORMAT_SUPPORT2。
const FORMAT_SUPPORT2: u32 = 3;
/// D3D11_FEATURE_D3D11_OPTIONS3 の後の、欄を足した大きさのある番号 (D3D11_FEATURE_D3D11_OPTIONS2)。
const OPTIONS2: u32 = 14;
/// DXGI_FORMAT_R8G8B8A8_UNORM の InFormatSupport2。
const RGBA8_SUPPORT2: u32 = 0x106C0;

/// 番号ごとの答えの語 (形を渡す 2 番と 3 番は語の数だけが合う)。語の数の 4 倍が、受ける大きさである。
static ANSWERS: [&[u32]; 21] = [
    &[1, 0],
    &[1],
    &[0, 0],
    &[0, 0],
    &[1],
    &[1; 14],
    &[0],
    &[1],
    &[3, 3],
    &[1],
    &[2, 1, 1, 1],
    &[1],
    &[1],
    &[1, 1, 1, 1],
    &[1, 1, 1, 3, 3, 1, 1, 1],
    &[1],
    &[0x1F, 0x1F],
    &[1],
    &[0],
    &[3],
    &[0, 3],
];

/// 番号 `feature` を大きさ `size` で尋ねた答えの語。
///
/// # 契約
/// - 拒む: 無い番号か、合わない大きさは `None`
/// - 後: 番号の語。14 番は 0 の語を一つ足した大きさも受ける @test(sake::guests d3d11device::the_default_host_matches_windows) @kani(d3d11_feature_sizes)
///
/// 篩型で絞らない: 番号と大きさはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<(&[u32], bool)>)]
pub(super) fn answer(feature: u32, size: u32) -> Option<(&'static [u32], bool)> {
    let words = *ANSWERS.get(usize::try_from(feature).ok()?)?;
    let plain = u32::try_from(words.len()).ok()?.checked_mul(4)?;
    let longer = feature == OPTIONS2 && plain.checked_add(4) == Some(size);
    (size == plain || longer).then_some((words, longer))
}

/// ID3D11Device::CheckFeatureSupport。
///
/// # 契約
/// - 拒む: 装置でない、読み書きできない番地、測っていない形の 3 番なら `End`
/// - 後: 番号と大きさが合えば語を書いて S_OK、合わなければ何も書かず E_INVALIDARG。2 番は渡した形の CheckFormatSupport と同じ語 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn check_feature_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, feature, data, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckFeatureSupport";
    ctx.dll().device(API, this)?;
    let Some((words, longer)) = answer(feature, size) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    let mut words = words.to_vec();
    if longer {
        words.push(0);
    }
    if feature == FORMAT_SUPPORT || feature == FORMAT_SUPPORT2 {
        let format: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(data)).or_unsupported(API, D3d11Case::BadPointer)?;
        let support = match (feature, format) {
            (FORMAT_SUPPORT, _) => super::formats::of(API, format)?.0,
            (_, super::formats::RGBA8_UNORM) => RGBA8_SUPPORT2,
            _ => return Err(unsupported(API, D3d11Case::FeatureFormat)),
        };
        words = vec![format, support];
    }
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, API, data, &bytes)?;
    Ok(Reply::Return(S_OK))
}
