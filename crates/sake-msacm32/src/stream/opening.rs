//! 変換を開く: 変換の選び方、旗、acmStreamOpen。

use sake_msacm32_core::host::Listener;
use sake_save::Save;
use sake::win::args::{AcmHandle, Flags, Param};
use sake_ordered::BTreeMap;
use super::super::Msacm32;
use sake_msacm32_core::adpcm::{Care, Strides};
use super::super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, Place, load, put, searched};
use sake_msacm32_core::format::{Conversion, Format};
use super::super::own::{self};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::*;

/// 変換 `conversion` の駆動部を使った後の最後のエラー。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 別のファイルの駆動部なら最後のエラーは 0、PCM どうしなら変わらない @test(sake::guests acmadpcm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &Conversion) -> Result<(), End>)]
pub(super) fn touch(ctx: &mut Ctx<'_, '_, Msacm32>, conversion: &Conversion) -> Result<(), End> {
    if conversion.by_codec() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 変換 `conversion` をする駆動部。`asked` があればその駆動部だけを見る。
///
/// # 契約
/// - 拒む: 変換をする駆動部が無いか、`asked` がしなければ `None`
/// - 後: 元と先の形式を扱い、PCM どうしなら PCM の変換、他は別のファイルの駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
pub(super) fn converter(conversion: &Conversion, from: &Format, to: &Format, asked: Option<Place>) -> Option<Place> {
    let fits = |driver: &AcmDriver| driver.is_codec() == conversion.by_codec() && driver.handles(from.tag()) && driver.handles(to.tag());
    searched().into_iter().find(|(place, driver)| asked.is_none_or(|asked| asked == *place) && fits(driver)).map(|(place, _)| place)
}

/// フィルター `filter` を渡した acmStreamOpen の答え。フィルターを扱う駆動部は無い。
///
/// # 契約
/// - 拒む: 読めない `filter`、書けない最後のエラーなら `End`
/// - 後: 小さい cbStruct は MMSYSERR_INVALPARAM、他は ACMERR_NOTPOSSIBLE。元と先が同じ形式 (`same`) のときだけ最後のエラーが 0 になる @test(sake::guests acmedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, bool) -> Result<u32, End>)]
pub(super) fn filtered(ctx: &mut Ctx<'_, '_, Msacm32>, filter: u32, same: bool) -> Result<u32, End> {
    let size: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(filter)).or_unsupported("acmStreamOpen", Msacm32Case::UnreadableArgs)?;
    if size < FILTER {
        return Ok(INVALPARAM);
    }
    if same {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(NOTPOSSIBLE)
}

/// acmStreamOpen の旗 `flags` の、流れの開き方。
///
/// # 契約
/// - 後: ACM_STREAMOPENF_NONREALTIME があれば [`Care::Best`]、無ければ [`Care::Quick`] @test(sake::guests acmpack::the_default_host_matches_windows)
pub(super) const fn care(flags: u32) -> Care {
    if flags & OPEN_NONREALTIME == 0 { Care::Quick } else { Care::Best }
}

/// Windows に入っている駆動部が、駆動部を決めない `args` の変換をするか。扱わない圧縮の形式なら、開くときに断るように真。
///
/// # 契約
/// - 拒む: 読めない形式なら `End`
/// - 後: 元と先の種類を扱う駆動部があり、標準の形式どうしの変換ができれば真 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, OpenArgs) -> Result<bool, End>)]
pub(crate) fn converts(ctx: &mut Ctx<'_, '_, Msacm32>, args: OpenArgs) -> Result<bool, End> {
    const API: &str = "acmStreamOpen";
    let tags = [own::short(ctx, API, args.from)?, own::short(ctx, API, args.to)?];
    if !tags.iter().all(|tag| Place::handled(*tag)) {
        return Ok(false);
    }
    if tags.iter().any(|tag| !sake_msacm32_core::format::converted(*tag)) {
        return Ok(true);
    }
    let Some((from, to)) = super::super::format::read(ctx, API, args.from)?.zip(super::super::format::read(ctx, API, args.to)?) else { return Ok(false) };
    Ok(Conversion::new(&from, &to, care(args.flags)).is_some_and(|conversion| converter(&conversion, &from, &to, None).is_some()))
}

/// acmStreamOpen。非同期に変換する駆動部は無い。
///
/// # 契約
/// - 拒む: 扱わない形式、読めない形式とフィルター、書けない出力先、尽きた HACMSTREAM なら `End`
/// - 後: 出力先は始めに NULL。知らない旗は MMSYSERR_INVALFLAG、NULL の形式と問いでない NULL の出力先と受け取らない知らせの受け手は MMSYSERR_INVALPARAM、開いていない HACMDRIVER は MMSYSERR_INVALHANDLE、フィルターは [`filtered`] の答え。他は変換する駆動部が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR。最後のエラーは、決めた駆動部が PCM の変換か、決めた圧縮に PCM どうしを求めたのでなければ 0 @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, AcmHandle, Va, Va, Va, Va, Param, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_stream_open(
    ctx: &mut Ctx<'_, '_, Msacm32>,
    (out, driver, from, to, filter, callback, instance, flags): (Va, AcmHandle, Va, Va, Va, Va, Param, Flags),
) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    if out.get() != 0 {
        put(ctx, API, out.get(), 0, 0)?;
    }
    if flags.0 & !(OPEN_QUERY | OPEN_ASYNC | OPEN_NONREALTIME | CALLBACKS) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if from.get() == 0 || to.get() == 0 || (out.get() == 0 && flags.0 & OPEN_QUERY == 0) || !(Listener { callback: callback.get(), instance: instance.0, flags: flags.0 }).listens() {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = ctx.dll();
    if driver.0 != 0 && !state.open.contains_key(&driver.0) && !state.opened_own.contains_key(&driver.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let args = OpenArgs { out: out.get(), driver: driver.0, from: from.get(), to: to.get(), filter: filter.get(), callback: callback.get(), instance: instance.0, flags: flags.0 };
    if let Some(reply) = own::begin(ctx, API, args)? {
        return Ok(reply);
    }
    open_built_in(ctx, args)
}

/// acmStreamOpen の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct OpenArgs {
    /// HACMSTREAM を書く先。
    #[save(1)]
    pub(crate) out: u32,
    /// HACMDRIVER。
    #[save(2)]
    pub(crate) driver: u32,
    /// 元と先の形式。
    #[save(3)]
    pub(crate) from: u32,
    #[save(4)]
    pub(crate) to: u32,
    /// WAVEFILTER。
    #[save(5)]
    pub(crate) filter: u32,
    /// 知らせの受け手と、その値。
    #[save(6)]
    pub(crate) callback: u32,
    #[save(7)]
    pub(crate) instance: u32,
    /// fdwOpen。
    #[save(8)]
    pub(crate) flags: u32,
}

/// Windows に入っている駆動部で流れを開く。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 扱わない形式、読めない形式とフィルター、書けない出力先、尽きた HACMSTREAM なら `End`
/// - 後: フィルターは [`filtered`] の答え。他は変換する駆動部が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, OpenArgs) -> Result<Reply, End>)]
pub(crate) fn open_built_in(ctx: &mut Ctx<'_, '_, Msacm32>, args: OpenArgs) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    let OpenArgs { out, driver, from, to, filter, flags, .. } = args;
    let asked = ctx.dll().open.get(&driver).copied();
    // 片方の種類を扱う駆動部が無ければ、もう片方が測っていない圧縮でも開けない。
    let handled = Place::handled(own::short(ctx, API, from)?) && Place::handled(own::short(ctx, API, to)?);
    let formats = if handled { super::super::format::read(ctx, API, from)?.zip(super::super::format::read(ctx, API, to)?) } else { None };
    load(ctx)?;
    if filter != 0 {
        return filtered(ctx, filter, formats.is_some_and(|(from, to)| from == to)).map(Reply::Return);
    }
    let conversion = formats.and_then(|(from, to)| Conversion::new(&from, &to, care(flags)));
    let keeps = asked.and_then(Place::driver).is_some_and(|driver| !driver.is_codec() || conversion.is_some_and(|conversion| !conversion.by_codec()));
    if !keeps {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let found = formats.zip(conversion).and_then(|((from, to), conversion)| converter(&conversion, &from, &to, asked).map(|place| (place, conversion)));
    let Some((place, conversion)) = found else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    if flags & OPEN_ASYNC != 0 {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    if flags & OPEN_QUERY != 0 {
        return Ok(Reply::Return(NOERROR));
    }
    let handle = ctx.dll_mut().issue_stream().ok_or(unsupported(API, Msacm32Case::StreamsRunOut))?;
    put(ctx, API, out, 0, handle)?;
    ctx.dll_mut().streams.insert(handle, Stream { place, conversion, care: care(flags), strides: Strides::default(), prepared: BTreeMap::new() });
    Ok(Reply::Return(NOERROR))
}
