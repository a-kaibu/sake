//! 音の圧縮の駆動部: 表、ハンドル、探す順、列挙、開くことと閉じること。
//!
//! 駆動部は Windows に初めから入っている六つで、説明と形式は Windows 実機 (guest/dxsound.golden) の記録から build/acm.rs が作る表。
//! 実機の最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・
//! 閉じる度に 0 にする。列挙が終わると 0 になる。

use super::{Msacm32, own};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 駆動部を答える関数。
pub static APIS: [Api; 5] = [
    api!(Msacm32, "acmDriverClose", acm_driver_close),
    api!(Msacm32, "acmDriverEnum", acm_driver_enum),
    api!(Msacm32, "acmDriverID", acm_driver_id),
    api!(Msacm32, "acmDriverOpen", acm_driver_open, loads Unmeasured),
    api!(Msacm32, "acmGetVersion", acm_get_version),
];

/// MMSYSERR_NOERROR。
pub(super) const NOERROR: u32 = 0;
/// MMSYSERR_INVALHANDLE。
pub(super) const INVALHANDLE: u32 = 5;
/// MMSYSERR_INVALPARAM。
pub(super) const INVALPARAM: u32 = 11;
/// ACMERR_NOTPOSSIBLE。
pub(super) const NOTPOSSIBLE: u32 = 512;
/// MMSYSERR_INVALFLAG。
pub(super) const INVALFLAG: u32 = 10;
/// MMSYSERR_NODRIVER。
pub(super) const NODRIVER: u32 = 6;
/// MMSYSERR_NOTSUPPORTED。
pub(super) const NOTSUPPORTED: u32 = 8;
/// acmDriverEnum の旗: ACM_DRIVERENUMF_NOLOCAL と ACM_DRIVERENUMF_DISABLED。
const ENUM_NO_LOCAL: u32 = 0x4000_0000;
const ENUM_DISABLED: u32 = 0x8000_0000;
/// fdwSupport の ACMDRIVERDETAILS_SUPPORTF_CODEC (別のファイルの駆動部)。
pub(super) const SUPPORT_CODEC: u32 = 1;
/// ハンドルの値の並びの始まりと、同じ種類の次への増え方。
const FIRST: u32 = 0x0000_A000;
const STEP: u32 = 8;

/// 一つの駆動部。
#[derive(Debug)]
pub(super) struct AcmDriver {
    /// ACMDRIVERDETAILSA の、cbStruct の後ろから cFilterTags までの語。
    pub(super) words: [u32; 8],
    /// 絵を持つか。
    pub(super) icon: bool,
    /// szShortName・szLongName・szCopyright・szLicensing・szFeatures (0 を含まない)。
    pub(super) texts: [&'static [u8]; 5],
    /// 形式の種類ごとの、dwFormatTag から cStandardFormats までの語と szFormatTag (0 を含まない)。
    pub(super) tags: &'static [([u32; 4], &'static [u8])],
}

include!(concat!(env!("OUT_DIR"), "/acm_table.rs"));

impl AcmDriver {
    /// fdwSupport。
    ///
    /// # 契約
    /// - 後: 説明の fdwSupport の語 @test(sake::guests dxsound::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 実機の語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn support(&self) -> u32 {
        let [_, _, _, _, _, support, _, _] = self.words;
        support
    }

    /// 別のファイルの駆動部か。
    ///
    /// # 契約
    /// - 後: fdwSupport に ACMDRIVERDETAILS_SUPPORTF_CODEC があれば真 @test(sake::guests dxsound::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 実機の語はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn is_codec(&self) -> bool {
        self.support() & SUPPORT_CODEC != 0
    }

    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u16) -> bool)]
    pub(super) fn handles(&self, tag: u16) -> bool {
        self.tags.iter().any(|([known, ..], _)| *known == u32::from(tag))
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 実機の語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Option<u32>) -> Option<u32>)]
    pub(super) fn size(&self, tag: Option<u32>) -> Option<u32> {
        // 合う形式を探してから畳むと、畳み始める位置が `tag` で変わり、証明の式が百倍になる (上限のメモリを超える)。
        self.tags.iter().map(|([known, size, ..], _)| tag.is_none_or(|tag| *known == tag).then_some(*size)).max().flatten()
    }

    /// 扱う形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 実機の語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) fn largest(&self) -> u32 {
        self.size(None).unwrap_or(0)
    }
}

/// 管理が渡すハンドルの種類。値の下の三ビットが種類を表すので、違う種類のハンドルは同じ値にならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Object {
    /// 駆動部 (HACMDRIVERID)。
    Driver,
    /// 開いた駆動部 (HACMDRIVER)。
    Open,
    /// 流れ (HACMSTREAM)。
    Stream,
    /// アプリが足した駆動部の、手続きへ渡す HDRVR。
    Module,
}

impl Object {
    /// 0 番目のハンドル。
    ///
    /// # 契約
    /// - 後: 種類ごとに下の三ビットが違う奇数 @kani(acm_handle_ordinals)
    #[flux_rs::spec(fn(Self) -> u32{v: v > 0})]
    const fn first(self) -> u32 {
        match self {
            Object::Driver => FIRST + 1,
            Object::Open => FIRST + 3,
            Object::Stream => FIRST + 5,
            Object::Module => FIRST + 7,
        }
    }

    /// `at` 番目のハンドル。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: [`Object::ordinal`] が `at` を答える値。種類か番号が違えば値も違う @kani(acm_handle_ordinals)
    ///
    /// 篩型で絞らない: 番号はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub(super) const fn handle(self, at: u32) -> Option<u32> {
        match at.checked_mul(STEP) {
            Some(past) => past.checked_add(self.first()),
            None => None,
        }
    }

    /// ハンドル `handle` の番号。
    ///
    /// # 契約
    /// - 拒む: この種類の値でなければ `None`
    /// - 後: 並びの中の番号 @kani(acm_handle_ordinals)
    ///
    /// 篩型で絞らない: 値はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub(super) const fn ordinal(self, handle: u32) -> Option<u32> {
        match handle.checked_sub(self.first()) {
            Some(past) if past % STEP == 0 => Some(past / STEP),
            Some(_) | None => None,
        }
    }
}

/// [`DRIVERS`] の中の駆動部の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place(u32);

impl Place {
    /// この番号の駆動部。
    ///
    /// # 契約
    /// - 拒む: 表の外の番号なら `None`
    /// - 後: 表の駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> Option<&AcmDriver>)]
    pub(super) fn driver(self) -> Option<&'static AcmDriver> {
        DRIVERS.get(usize::try_from(self.0).ok()?)
    }

    /// Windows に入っている駆動部の数。
    ///
    /// # 契約
    /// - 後: 表の行の数 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 決まった数
    #[flux_rs::spec(fn() -> u32)]
    pub(super) fn count() -> u32 {
        every().iter().map(|(place, _)| place.priority()).max().unwrap_or_default()
    }

    /// Windows に入っている駆動部のどれかが形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> bool)]
    pub(super) fn handled(tag: u32) -> bool {
        Place::largest(Some(tag)).is_some()
    }

    /// Windows に入っている駆動部の、種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱う駆動部が無ければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Option<u32>) -> Option<u32>)]
    pub(super) fn largest(tag: Option<u32>) -> Option<u32> {
        DRIVERS.iter().map(|driver| driver.size(tag)).max().flatten()
    }

    /// 優先の順位。
    ///
    /// # 契約
    /// - 後: 列挙の順に 1 から @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn priority(self) -> u32 {
        self.0.saturating_add(1)
    }
}

/// 全ての駆動部と番号。
///
/// # 契約
/// - 後: 列挙の順 @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表を並べるだけ
#[flux_rs::spec(fn() -> Vec<(Place, &AcmDriver)>)]
pub(super) fn every() -> Vec<(Place, &'static AcmDriver)> {
    (0u32..).zip(&DRIVERS).map(|(at, driver)| (Place(at), driver)).collect()
}

/// 形式を探すときの、全ての駆動部と番号。
///
/// # 契約
/// - 後: PCM の変換が初めで、他は列挙の順 @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表を並べるだけ
#[flux_rs::spec(fn() -> Vec<(Place, &AcmDriver)>)]
pub(super) fn searched() -> Vec<(Place, &'static AcmDriver)> {
    let (mut first, rest): (Vec<_>, Vec<_>) = every().into_iter().partition(|(_, driver)| !driver.is_codec());
    first.extend(rest);
    first
}

impl Place {
    /// HACMDRIVERID `id` の駆動部。
    ///
    /// # 契約
    /// - 拒む: NULL か、違う種類のハンドルか、渡していない値なら `None`
    /// - 後: その駆動部の番号 @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(u32) -> Option<Place>)]
    pub(super) fn listed(id: u32) -> Option<Place> {
        let place = Place(Object::Driver.ordinal(id)?);
        place.driver().map(|_| place)
    }
}

impl Msacm32 {
    /// 開いている HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 表の駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&AcmDriver>)]
    pub(super) fn opened(&self, handle: u32) -> Option<&'static AcmDriver> {
        self.open.get(&handle).and_then(|place| place.driver())
    }

    /// 説明を聞ける HACMDRIVERID か HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 表の駆動部 @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&AcmDriver>)]
    pub(super) fn named(&self, handle: u32) -> Option<&'static AcmDriver> {
        Place::listed(handle).and_then(Place::driver).or_else(|| self.opened(handle))
    }

    /// HACMDRIVERID か HACMDRIVER か HACMSTREAM `object` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 流れは変換している駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Place>)]
    fn behind(&self, object: u32) -> Option<Place> {
        let open = self.open.get(&object).copied();
        Place::listed(object).or(open).or_else(|| self.streams.get(&object).map(super::stream::Stream::place))
    }
}

/// 駆動部 `driver` を使うと最後のエラーが 0 になるなら、0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 別のファイルの駆動部なら最後のエラーは 0、PCM の変換なら変わらない @test(sake::guests acmadmin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &AcmDriver) -> Result<(), End>)]
pub(super) fn touch(ctx: &mut Ctx<'_, '_, Msacm32>, driver: &AcmDriver) -> Result<(), End> {
    if driver.is_codec() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 駆動部の一覧を使う。初めて使うときに実機は駆動部のファイルを読むので、最後のエラーが 0 になる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 初めてなら最後のエラーは 0、二度目からは何も変えない @test(sake::guests acmadmin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>) -> Result<(), End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Msacm32>) -> Result<(), End> {
    if !std::mem::replace(&mut ctx.dll_mut().loaded, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// acmGetVersion。
///
/// # 契約
/// - 拒む: なし
/// - 後: 5.0 (0x05000000)。最後のエラーは変えない @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, ()) -> Result<Reply, End>)]
const fn acm_get_version(_ctx: &mut Ctx<'_, '_, Msacm32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(VERSION))
}

/// acmDriverEnum。使えなくした駆動部は無いので、ACM_DRIVERENUMF_DISABLED は並びを変えない。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 呼び返しが NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも最後のエラーは変えない)、他はこのプロセスだけの駆動部 (ACM_DRIVERENUMF_NOLOCAL なら除く)、[`every`]、全てのプロセスの駆動部の順に呼び返しを呼ぶ @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_enum(ctx: &mut Ctx<'_, '_, Msacm32>, (target, instance, flags): (u32, u32, u32)) -> Result<Reply, End> {
    if target == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags & !(ENUM_NO_LOCAL | ENUM_DISABLED) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    load(ctx)?;
    if let Some(reply) = own::refresh(ctx, "acmDriverEnum", own::Refreshed::Enum { target, instance, flags })? {
        return Ok(reply);
    }
    listed(ctx, target, instance, flags)
}

/// 今の並びの全ての駆動部で、呼び返し `target` を呼び始める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: このプロセスだけの駆動部 (`flags` に ACM_DRIVERENUMF_NOLOCAL があれば除く)、[`every`]、全てのプロセスの駆動部の順の [`enumerate`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地と番号と旗はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn listed(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, flags: u32) -> Result<Reply, End> {
    let state = ctx.dll();
    let mut rest = if flags & ENUM_NO_LOCAL == 0 { state.own_ids(false) } else { Vec::new() };
    for (place, driver) in every() {
        rest.push((Object::Driver.handle(place.0).ok_or(crate::win::state("駆動部の番号"))?, driver.support()));
    }
    rest.extend(state.own_ids(true));
    enumerate(ctx, target, instance, rest)
}

/// 残りの駆動部 `rest` (HACMDRIVERID と fdwSupport) の初めで呼び返し `target` を呼ぶ。もう無ければ列挙を終える。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 駆動部があれば (HACMDRIVERID、`instance`、fdwSupport) の呼び返し、無ければ最後のエラーを 0 にして MMSYSERR_NOERROR @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, Vec<(u32, u32)>) -> Result<Reply, End>)]
fn enumerate(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, mut rest: Vec<(u32, u32)>) -> Result<Reply, End> {
    if rest.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(NOERROR));
    }
    let (id, support) = rest.remove(0);
    let args = vec![Arg::Value(id), Arg::Value(instance), Arg::Value(support)];
    Ok(Reply::Call(Callback { target, args, then: Then::AcmEnum { target, instance, rest } }))
}

/// acmDriverEnum の呼び返しが `result` を返した。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 0 なら列挙を終え、他は次の駆動部 @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, Vec<(u32, u32)>, u32) -> Result<Reply, End>)]
pub fn returned(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, rest: Vec<(u32, u32)>, result: u32) -> Result<Reply, End> {
    enumerate(ctx, target, instance, if result == 0 { Vec::new() } else { rest })
}

/// acmDriverID。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、0 でない旗は MMSYSERR_INVALFLAG。他は駆動部の HACMDRIVERID を書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests acmadmin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_id(ctx: &mut Ctx<'_, '_, Msacm32>, (object, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    let state = ctx.dll();
    let Some(id) = state.own_id(object).or_else(|| state.behind(object).and_then(|place| Object::Driver.handle(place.0))) else { return Ok(Reply::Return(INVALHANDLE)) };
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    put(ctx, "acmDriverID", out, 0, id)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverOpen。
///
/// # 契約
/// - 拒む: 書けない出力先、尽きた HACMDRIVER なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を NULL にし、0 でない旗は MMSYSERR_INVALFLAG、知らない駆動部は MMSYSERR_INVALHANDLE、他は開いた HACMDRIVER を書いて MMSYSERR_NOERROR @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_open(ctx: &mut Ctx<'_, '_, Msacm32>, (out, id, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmDriverOpen";
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    put(ctx, API, out, 0, 0)?;
    if flags != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if let Some(reply) = own::open(ctx, API, id, out)? {
        return Ok(reply);
    }
    let Some((place, driver)) = Place::listed(id).and_then(|place| place.driver().map(|driver| (place, driver))) else {
        return Ok(Reply::Return(INVALHANDLE));
    };
    let handle = ctx.dll_mut().issue_open().ok_or(unsupported(API, Msacm32Case::DriversRunOut))?;
    put(ctx, API, out, 0, handle)?;
    ctx.dll_mut().open.insert(handle, place);
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverClose。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 開いていない HACMDRIVER は旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は閉じて MMSYSERR_NOERROR @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_driver_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    if let Some(reply) = own::close(ctx, "acmDriverClose", handle, flags)? {
        return Ok(reply);
    }
    let Some(driver) = ctx.dll().opened(handle) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    ctx.dll_mut().open.remove(&handle);
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}

/// `addr` の `at` バイト目に語を書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 小さい端の順の語 @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, u32) -> Result<(), End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, at: u32, word: u32) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(at)), &word.to_le_bytes()).or_unsupported(api, Msacm32Case::UnwritableOut)
}
