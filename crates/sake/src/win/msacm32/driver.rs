//! 音の圧縮の駆動部: 列挙・説明・開くこと・形式の種類。
//!
//! 駆動部は Windows に初めから入っている六つで、説明と形式は Windows 実機 (guest/dxsound.golden) の記録から build/acm.rs が作る表。
//! 実機の最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・
//! 閉じる度に 0 にする。列挙が終わると 0 になる。

use super::Msacm32;
use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

#[cfg(kani)]
mod proofs;

/// 駆動部の関数。
pub static APIS: [Api; 6] = [
    api!(Msacm32, "acmDriverClose", acm_driver_close),
    api!(Msacm32, "acmDriverDetailsA", acm_driver_details_a),
    api!(Msacm32, "acmDriverEnum", acm_driver_enum),
    api!(Msacm32, "acmDriverOpen", acm_driver_open),
    api!(Msacm32, "acmFormatTagDetailsA", acm_format_tag_details_a),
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
/// ACM_DRIVERENUMF_DISABLED。
const ENUM_DISABLED: u32 = 0x8000_0000;
/// ACMDRIVERDETAILS_SUPPORTF_CODEC (別のファイルの駆動部)。
const SUPPORT_CODEC: u32 = 1;
/// ACMDRIVERDETAILSA のバイト数。
const DETAILS: u32 = 920;
/// ACMFORMATTAGDETAILSA のバイト数。
const TAG: u32 = 72;
/// 最初の HACMDRIVERID と HACMDRIVER、その次への増え方。
const FIRST_ID: u32 = 0x0000_A001;
const FIRST_OPEN: u32 = 0x0000_B001;
const STEP: u32 = 2;

/// 一つの駆動部。
#[derive(Debug)]
struct AcmDriver {
    /// ACMDRIVERDETAILSA の、cbStruct の後ろから cFilterTags までの語。
    words: [u32; 8],
    /// 絵を持つか。
    icon: bool,
    /// szShortName・szLongName・szCopyright・szLicensing・szFeatures (0 を含まない)。
    texts: [&'static [u8]; 5],
    /// 形式の種類ごとの、dwFormatTag から cStandardFormats までの語と szFormatTag (0 を含まない)。
    tags: &'static [([u32; 4], &'static [u8])],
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
    const fn support(&self) -> u32 {
        let [_, _, _, _, _, support, _, _] = self.words;
        support
    }

    /// ACMDRIVERDETAILSA の全てのバイト。文字列の後ろは 0。
    ///
    /// # 契約
    /// - 後: cbStruct、語、HICON、五つの文字列 @test(sake::guests dxsound::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 実機の語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn details(&self) -> Vec<u8> {
        let icon = if self.icon { super::needs::driver_icon() } else { 0 };
        let mut bytes = le_bytes(&[DETAILS]);
        bytes.extend(le_bytes(&self.words));
        bytes.extend(le_bytes(&[icon]));
        for (text, room) in self.texts.iter().zip([32, 128, 80, 128, 512]) {
            let mut text = text.to_vec();
            text.resize(room, 0);
            bytes.extend(text);
        }
        bytes
    }
}

/// `first` から [`STEP`] ずつ増える値の `at` 番目。
///
/// # 契約
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: [`ordinal`] が `at` を答える値 @kani(acm_handle_ordinals)
///
/// 篩型で絞らない: 番号はどの値でも (数えるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn numbered(first: u32, at: u32) -> Option<u32> {
    match at.checked_mul(STEP) {
        Some(past) => first.checked_add(past),
        None => None,
    }
}

/// `first` から [`STEP`] ずつ増える値 `handle` の番号。
///
/// # 契約
/// - 拒む: その並びの値でなければ `None`
/// - 後: 並びの中の番号 @kani(acm_handle_ordinals) @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (数えるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<usize>)]
fn ordinal(first: u32, handle: u32) -> Option<usize> {
    let past = handle.checked_sub(first)?;
    if past % STEP == 0 { usize::try_from(past / STEP).ok() } else { None }
}

/// どれかの駆動部が形式 `tag` を扱うか。
///
/// # 契約
/// - 後: 駆動部の表のどれかの形式なら真 @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[flux_rs::spec(fn(u16) -> bool)]
pub(super) fn known(tag: u16) -> bool {
    DRIVERS.iter().flat_map(|driver| driver.tags).any(|([own, ..], _)| *own == u32::from(tag))
}

/// 圧縮の駆動部 (別のファイル) の数と、変換だけの駆動部の数。
///
/// # 契約
/// - 後: 合わせると全ての駆動部の数 @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表の数を数えるだけ
#[flux_rs::spec(fn() -> (u32, u32))]
pub(super) fn counts() -> (u32, u32) {
    let (mut codecs, mut converters) = (0u32, 0u32);
    for driver in &DRIVERS {
        let kind = if driver.support() & SUPPORT_CODEC == 0 { &mut converters } else { &mut codecs };
        *kind = kind.saturating_add(1);
    }
    (codecs, converters)
}

/// 駆動部 `driver` を使うと最後のエラーが 0 になるなら、0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 別のファイルの駆動部なら最後のエラーは 0、PCM の変換なら変わらない @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn touch(ctx: &mut Ctx<'_, '_, Msacm32>, driver: &AcmDriver) -> Result<(), End> {
    if driver.support() & SUPPORT_CODEC != 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 測った旗 0 か確かめる。
///
/// # 契約
/// - 拒む: 0 でない旗なら `api` の `End`
/// - 後: 旗は 0
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<(), End>)]
fn plain(api: &'static str, flags: u32) -> Result<(), End> {
    if flags == 0 { Ok(()) } else { Err(unsupported(api, Msacm32Case::CallFlags)) }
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
/// - 拒む: 測っていない旗か、最後のエラーを書けなければ `End`
/// - 後: 呼び返しが NULL なら MMSYSERR_INVALPARAM (最後のエラーは変えない)、他は最初の駆動部で呼び返しを呼ぶ @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_enum(ctx: &mut Ctx<'_, '_, Msacm32>, (target, instance, flags): (u32, u32, u32)) -> Result<Reply, End> {
    if flags & !ENUM_DISABLED != 0 {
        return Err(unsupported("acmDriverEnum", Msacm32Case::CallFlags));
    }
    if target == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    enumerate(ctx, target, instance, 0)
}

/// `next` 番目の駆動部で呼び返し `target` を呼ぶ。もう無ければ列挙を終える。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 駆動部があれば (HACMDRIVERID、`instance`、fdwSupport) の呼び返し、無ければ最後のエラーを 0 にして MMSYSERR_NOERROR @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, usize) -> Result<Reply, End>)]
fn enumerate(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, next: usize) -> Result<Reply, End> {
    let Some((driver, place)) = DRIVERS.get(next).zip(u32::try_from(next).ok()) else {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(NOERROR));
    };
    let id = numbered(FIRST_ID, place).ok_or(state("駆動部の番号"))?;
    let args = vec![Arg::Value(id), Arg::Value(instance), Arg::Value(driver.support())];
    Ok(Reply::Call(Callback { target, args, then: Then::AcmEnum { target, instance, next: next.wrapping_add(1) } }))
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
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, usize, u32) -> Result<Reply, End>)]
pub fn returned(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, next: usize, result: u32) -> Result<Reply, End> {
    enumerate(ctx, target, instance, if result == 0 { DRIVERS.len() } else { next })
}

/// acmDriverDetailsA。
///
/// # 契約
/// - 拒む: 渡していない HACMDRIVERID、測っていない旗か大きさ、読めないか書けない構造なら `End`
/// - 後: NULL なら MMSYSERR_INVALHANDLE、他は cbStruct バイトだけ説明を書いて MMSYSERR_NOERROR @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, (id, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmDriverDetailsA";
    plain(API, flags)?;
    if id == 0 {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let driver = ordinal(FIRST_ID, id).and_then(|at| DRIVERS.get(at)).ok_or(unsupported(API, Msacm32Case::UnknownDriver))?;
    let size: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    if !(DETAILS - 1..=DETAILS).contains(&size) {
        return Err(unsupported(API, Msacm32Case::StructSize));
    }
    let mut bytes = driver.details();
    bytes.truncate(usize::try_from(size).map_err(|_| unsupported(API, Msacm32Case::StructSize))?);
    for (slot, byte) in bytes.iter_mut().zip(size.to_le_bytes()) {
        *slot = byte;
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverOpen。同じ駆動部を何度でも開け、開く度に別の HACMDRIVER になる。
///
/// # 契約
/// - 拒む: 渡していない HACMDRIVERID、測っていない旗、書けない出力先、尽きた HACMDRIVER なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、HACMDRIVERID が NULL なら MMSYSERR_INVALHANDLE、他は新しい HACMDRIVER を書いて MMSYSERR_NOERROR @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書いた後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_open(ctx: &mut Ctx<'_, '_, Msacm32>, (out, id, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmDriverOpen";
    plain(API, flags)?;
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if id == 0 {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let at = ordinal(FIRST_ID, id).ok_or(unsupported(API, Msacm32Case::UnknownDriver))?;
    let driver = DRIVERS.get(at).ok_or(unsupported(API, Msacm32Case::UnknownDriver))?;
    let made = ctx.dll().made;
    let handle = numbered(FIRST_OPEN, made).ok_or(unsupported(API, Msacm32Case::DriversRunOut))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &handle.to_le_bytes()).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    let state = ctx.dll_mut();
    state.made = made.saturating_add(1);
    state.open.insert(handle, at);
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverClose。
///
/// # 契約
/// - 拒む: 作ったことの無い HACMDRIVER か、測っていない旗なら `End`
/// - 後: 開いていれば閉じて MMSYSERR_NOERROR、NULL と閉じた後のものは MMSYSERR_INVALHANDLE (最後のエラーは変えない) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_driver_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmDriverClose";
    plain(API, flags)?;
    if let Some(driver) = ctx.dll_mut().open.remove(&handle).and_then(|at| DRIVERS.get(at)) {
        touch(ctx, driver)?;
        return Ok(Reply::Return(NOERROR));
    }
    let made = crate::guest::host_len(ctx.dll().made);
    if handle == 0 || ordinal(FIRST_OPEN, handle).is_some_and(|at| at < made) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    Err(unsupported(API, Msacm32Case::UnknownDriver))
}

/// acmFormatTagDetailsA (ACM_FORMATTAGDETAILSF_INDEX)。
///
/// # 契約
/// - 拒む: 開いていない HACMDRIVER、測っていない旗か大きさ、読めないか書けない構造なら `End`
/// - 後: 駆動部の dwFormatTagIndex 番目の形式を書いて MMSYSERR_NOERROR、番号が形式の数以上なら何も書かずに ACMERR_NOTPOSSIBLE @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_format_tag_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmFormatTagDetailsA";
    plain(API, flags)?;
    let driver = ctx.dll().open.get(&handle).and_then(|at| DRIVERS.get(*at)).ok_or(unsupported(API, Msacm32Case::UnknownDriver))?;
    let [size, index]: [u32; 2] = abi::read_value(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    if size != TAG {
        return Err(unsupported(API, Msacm32Case::StructSize));
    }
    touch(ctx, driver)?;
    let Some((words, name)) = usize::try_from(index).ok().and_then(|at| driver.tags.get(at)) else {
        return Ok(Reply::Return(NOTPOSSIBLE));
    };
    let mut bytes = le_bytes(&[size, index]);
    bytes.extend(le_bytes(words));
    let mut name = name.to_vec();
    name.resize(48, 0);
    bytes.extend(name);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    Ok(Reply::Return(NOERROR))
}
