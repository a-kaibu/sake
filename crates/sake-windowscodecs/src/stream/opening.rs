//! 流れを何かの上に作る方法。

use super::*;
use crate::cases::WindowscodecsCase;
use crate::hresult::code;
use crate::objects::given;
use sake::win::api::unsupported;
use sake_windowscodecs_core::refusal::Refusal;
use sake_num::Halves;
use sake::win::ole32::flow::Spot;
use sake::win::args::{AccessMask, DataLength, Offset};

/// 流れ `number` を、ほかの流れを持つ `flow` で初期化する。
///
/// # 契約
/// - 拒む: IWICStream でも ole32 の流れでもない `under` は `ForeignStream` で止まる
/// - 後: `under` の見える参照が一つ増え、流れは `flow` @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, Flow) -> Result<(), End>)]
pub(super) fn laid_over(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, number: u32, under: u32, flow: Flow) -> Result<(), End> {
    match flow::tap(ctx, api, under)? {
        Tap::Inner(_) => super::super::objects::retain(ctx, api, under).map(|_| ())?,
        Tap::Outer(_) => needs::retain_outer(ctx, api, under)?,
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream)),
    }
    flow::set_flow(ctx.dll_mut(), number, flow)
}

/// IWICStream::InitializeFromIStream。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ゲストの作った IStream なら `End`
/// - 後: 二度目は WINCODEC_ERR_WRONGSTATE、流れの NULL は E_INVALIDARG。他は流れに参照を足し、位置を分け合う流れにして S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn from_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromIStream";
    let number = flow::stream_number(ctx, API, this.0)?;
    settled(flow::unset(ctx, number).and_then(|()| given(Va::new(under.0))).and_then(|()| Ok(laid_over(ctx, API, number, under.0, Flow::Over(under.0))?)))
}

/// IWICStream::InitializeFromIStreamRegion。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ゲストの作った IStream なら `End`
/// - 後: 流れの NULL は ERROR_INVALID_HANDLE の HRESULT、二度目は WINCODEC_ERR_WRONGSTATE。他は流れに参照を足し、`start` からの `size` バイト (64 ビット) の、自分の位置を持つ流れにして S_OK。元の流れに在るかは見ない @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_num::halves::tests::a_value_and_its_halves_name_each_other)
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Offset, Offset, DataLength, Offset)) -> Result<Reply, End>)]
pub(super) fn from_region(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, start, start_high, size, size_high): (ComObject, ComObject, Offset, Offset, DataLength, Offset)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromIStreamRegion";
    let number = flow::stream_number(ctx, API, this.0)?;
    if under.0 == 0 {
        return Ok(Reply::Return(code(Refusal::InvalidHandle)));
    }
    let region = Flow::Region { under: under.0, start: Halves { low: start.0, high: start_high.0 }.whole(), size: Halves { low: size.0, high: size_high.0 }.whole(), at: Spot::At(0) };
    settled(flow::unset(ctx, number).and_then(|()| Ok(laid_over(ctx, API, number, under.0, region)?)))
}

/// IWICStream::InitializeFromFilename。
///
/// # 契約
/// - 拒む: IWICStream でない物と、[`opened`] の拒むものなら `End`
/// - 後: 名前の NULL は E_INVALIDARG、二度目は WINCODEC_ERR_WRONGSTATE。他は [`opened`] の答えで、ファイルを読み終えたらその上の流れにして S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, AccessMask)) -> Result<Reply, End>)]
pub(super) fn from_filename(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, access): (ComObject, Va, AccessMask)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromFilename";
    let number = flow::stream_number(ctx, API, this.0)?;
    match given(name).and_then(|()| flow::unset(ctx, number)) {
        Ok(()) => opened(ctx, name, access.0, Purpose::Stream(number)),
        Err(halt) => settled(Err(halt)),
    }
}
