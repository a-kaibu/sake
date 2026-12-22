//! waveOut の装置の説明・音量・番号・メッセージ (`waveOutGetDevCapsA/W`・`waveOutGetVolume`・`waveOutSetVolume`・`waveOutGetID`・
//! `waveOutMessage`)。
//!
//! 装置は番号 0 の仮想の装置と WAVE_MAPPER で、説明は CI の Windows の仮想の音声装置 (Scream) と同じ。装置の引数には、
//! 開いている HWAVEOUT も渡せる (guest/waveinfo.golden、規則は docs/measured/winmm.md)。

use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::run::Speakers;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::folders::Chars;

use super::Winmm;
use super::api::{read_words, write_word};
use super::volume::{self, Volume};

/// 実装している関数。
pub static APIS: [Api; 6] = [
    api!(Winmm, "waveOutGetDevCapsA", wave_out_get_dev_caps_a, loads Unmeasured),
    api!(Winmm, "waveOutGetDevCapsW", wave_out_get_dev_caps_w, loads Unmeasured),
    api!(Winmm, "waveOutGetID", wave_out_get_id),
    api!(Winmm, "waveOutGetVolume", wave_out_get_volume, loads Unmeasured),
    api!(Winmm, "waveOutMessage", wave_out_message, loads Unmeasured),
    api!(Winmm, "waveOutSetVolume", wave_out_set_volume, loads Unmeasured),
];

/// MMSYSERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_NODRIVER: u32 = 6;
const MMSYSERR_NOTSUPPORTED: u32 = 8;
const MMSYSERR_INVALPARAM: u32 = 11;
/// WAVE_MAPPER。
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
/// WAVEOUTCAPSA と WAVEOUTCAPSW の大きさ。
const ANSI_LEN: u32 = 52;
const WIDE_LEN: u32 = 84;
/// szPname の文字の数。
const PNAME_LEN: usize = 32;
/// WAVEOUTCAPSW の dwSupport の位置。
const WIDE_SUPPORT_AT: u32 = 80;
/// dwFormats と、wChannels (2) と wReserved1 (0) の語と、dwSupport。装置も WAVE_MAPPER も同じ。
const FORMATS: u32 = 0x000F_FFFF;
const CHANNELS: u32 = 2;
const SUPPORT: u32 = 0x0000_002E;

/// 音を出す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Route {
    /// 番号 0 の仮想の装置。
    Device,
    /// WAVE_MAPPER。
    Mapper,
}

/// 音を出す先の説明のうち、先ごとに違う欄。
struct Caps {
    /// wMid と wPid。
    ids: u32,
    /// vDriverVersion。
    version: u32,
    /// szPname。
    pname: &'static str,
}

impl Route {
    /// 番号の先。
    ///
    /// # 契約
    /// - 拒む: 0 と WAVE_MAPPER の他の番号なら `None`
    /// - 後: 0 は仮想の装置、WAVE_MAPPER は [`Route::Mapper`] @kani(wave_routes)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Route>)]
    pub(super) const fn of(id: u32) -> Option<Route> {
        match id {
            0 => Some(Route::Device),
            WAVE_MAPPER => Some(Route::Mapper),
            _ => None,
        }
    }

    /// 先の番号。
    ///
    /// # 契約
    /// - 後: [`Route::of`] で同じ先に戻る番号 @kani(wave_routes)
    ///
    /// 篩型で絞らない: どの先でも (番号を選ぶだけ)
    #[flux_rs::spec(fn(Route) -> u32)]
    const fn id(self) -> u32 {
        match self {
            Route::Device => 0,
            Route::Mapper => WAVE_MAPPER,
        }
    }

    /// 先の説明。
    ///
    /// # 契約
    /// - 後: Windows の仮想の装置か Microsoft Sound Mapper の説明 @test(sake::guests waveinfo::the_default_host_matches_windows)
    const fn caps(self) -> Caps {
        match self {
            Route::Device => Caps { ids: 0x0064_0001, version: 0x0A00, pname: "Speakers (Scream (WDM))" },
            Route::Mapper => Caps { ids: 0x0002_0001, version: 0x0500, pname: "Microsoft Sound Mapper" },
        }
    }
}

impl Caps {
    /// WAVEOUTCAPSA か WAVEOUTCAPSW のバイト。
    ///
    /// # 契約
    /// - 後: wMid・wPid・vDriverVersion、後ろを 0 で埋めた 32 文字の szPname、dwFormats・wChannels・wReserved1 (0)・dwSupport @test(sake::guests waveinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの説明でも (並べるだけ)
    #[flux_rs::spec(fn(&Self, Chars) -> Vec<u8>)]
    fn bytes(&self, chars: Chars) -> Vec<u8> {
        let mut out = le_bytes(&[self.ids, self.version]);
        let units = self.pname.encode_utf16().chain(std::iter::repeat(0)).take(PNAME_LEN);
        out.extend(units.map(u16::to_le_bytes).flat_map(|[low, high]| match chars {
            Chars::Ansi => vec![low],
            Chars::Wide => vec![low, high],
        }));
        out.extend(le_bytes(&[FORMATS, CHANNELS, SUPPORT]));
        out
    }
}

/// 装置の引数の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// 先の番号。
    Route(Route),
    /// 開いている HWAVEOUT と、開いたときの先。
    Handle(Route),
}

impl Named {
    /// 指すものの先。
    ///
    /// # 契約
    /// - 後: 番号の先か、HWAVEOUT を開いたときの先 @test(sake::guests waveinfo::the_default_host_matches_windows)
    const fn route(self) -> Route {
        match self {
            Named::Route(route) | Named::Handle(route) => route,
        }
    }
}

/// 装置の引数 `word` の指すもの。
///
/// # 契約
/// - 拒む: 音の装置が無いか、先の番号でも開いている HWAVEOUT でもなければ `None`
/// - 後: 先の番号ならその先、開いている HWAVEOUT ならそれ @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Winmm, u32) -> Option<Named>)]
fn named(winmm: &Winmm, word: u32) -> Option<Named> {
    match winmm.speakers {
        Speakers::None => None,
        Speakers::Virtual => match Route::of(word) {
            Some(route) => Some(Named::Route(route)),
            None => winmm.waves.get(&word).filter(|wave| !wave.closed).map(|wave| Named::Handle(wave.route)),
        },
    }
}

/// 説明を求める大きさと入れ物の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    /// 大きさ 0 で、何もせずに成功する。
    Nothing,
    /// 入れ物が NULL。
    NoRoom,
    /// 説明の初めのこの大きさを写す。
    Copy(u32),
    /// WAVEOUTCAPSW より小さく、写さずに MMSYSERR_INVALPARAM。
    Short,
    /// 構造体より大きい。
    Long,
}

impl Wish {
    /// 大きさ `size` と入れ物 `caps` の扱い。
    ///
    /// # 契約
    /// - 後: 大きさ 0、NULL の順に調べ、A 版は構造体の大きさまでをそのまま写し、W 版は構造体の大きさだけを写す @kani(wave_caps_sizes)
    ///
    /// 篩型で絞らない: 大きさも番地もどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Chars, u32, u32) -> Wish)]
    const fn of(chars: Chars, size: u32, caps: u32) -> Wish {
        if size == 0 {
            return Wish::Nothing;
        }
        if caps == 0 {
            return Wish::NoRoom;
        }
        match chars {
            Chars::Ansi if size <= ANSI_LEN => Wish::Copy(size),
            Chars::Wide if size < WIDE_LEN => Wish::Short,
            Chars::Wide if size == WIDE_LEN => Wish::Copy(size),
            Chars::Ansi | Chars::Wide => Wish::Long,
        }
    }
}

/// 説明の関数 `api` の処理。
///
/// # 契約
/// - 拒む: 構造体より大きい大きさ (Windows は後ろにも何かを書く) と、書けない入れ物は `Unsupported`
/// - 後: 大きさ 0 は MMSYSERR_NOERROR、NULL は MMSYSERR_INVALPARAM (どちらも最後のエラーを変えない)。無い装置は MMSYSERR_BADDEVICEID で、W 版だけが最後のエラーを 0 にする。他は説明を写して MMSYSERR_NOERROR、W 版の小さい大きさは仮想の装置の dwSupport の位置に旗を足すだけで MMSYSERR_INVALPARAM。どちらも最後のエラーは、開いている装置があれば ERROR_SXS_KEY_NOT_FOUND、無ければ 0 @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (u32, u32, u32)) -> Result<Reply, End>)]
fn dev_caps(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (device, caps, size): (u32, u32, u32)) -> Result<Reply, End> {
    let wish = Wish::of(chars, size, caps);
    match wish {
        Wish::Nothing => return Ok(Reply::Return(MMSYSERR_NOERROR)),
        Wish::NoRoom => return Ok(Reply::Return(MMSYSERR_INVALPARAM)),
        Wish::Copy(_) | Wish::Short | Wish::Long => {}
    }
    let Some(named) = named(ctx.dll(), device) else {
        return match chars {
            Chars::Ansi => Ok(Reply::Return(MMSYSERR_BADDEVICEID)),
            Chars::Wide => ctx.fail(WinError::SUCCESS, MMSYSERR_BADDEVICEID),
        };
    };
    let (winmm, core, env) = ctx.parts();
    let error = if winmm.any_open() { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS };
    let (written, answer) = match wish {
        Wish::Copy(keep) => {
            let mut bytes = named.route().caps().bytes(chars);
            bytes.truncate(host_len(keep));
            (abi::write_bytes(core.process, env, Va::new(caps), &bytes).or_none()?.is_some(), MMSYSERR_NOERROR)
        }
        Wish::Short => (named.route() == Route::Mapper || flag_support(core.process, env, caps)?, MMSYSERR_INVALPARAM),
        Wish::Nothing | Wish::NoRoom | Wish::Long => return Err(unsupported(api, WinmmCase::LongWaveCaps)),
    };
    if !written {
        return Err(unsupported(api, WinmmCase::UnwritableWaveCaps));
    }
    ctx.fail(error, answer)
}

/// 写さない WAVEOUTCAPSW の dwSupport の位置に、仮想の装置の旗を足す。書けなければ `false`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読み書きできれば、元の語と旗の和を書いて `true` @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(kome::ProcessId, &mut crate::win::Env, u32) -> Result<bool, End>)]
fn flag_support(process: kome::ProcessId, env: &mut crate::win::Env<'_>, caps: u32) -> Result<bool, End> {
    let Some(at) = caps.checked_add(WIDE_SUPPORT_AT) else { return Ok(false) };
    match read_words::<1>(process, env, at)? {
        Some([support]) => write_word(process, env, at, support | SUPPORT),
        None => Ok(false),
    }
}

/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSA @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_get_dev_caps_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (u32, u32, u32)) -> Result<Reply, End> {
    dev_caps(ctx, "waveOutGetDevCapsA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSW @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_get_dev_caps_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (u32, u32, u32)) -> Result<Reply, End> {
    dev_caps(ctx, "waveOutGetDevCapsW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: 開いている HWAVEOUT なら、開いたときの番号 (0 か WAVE_MAPPER) を書いて MMSYSERR_NOERROR。NULL の出力先は MMSYSERR_INVALPARAM、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32)) -> Result<Reply, End>)]
fn wave_out_get_id(ctx: &mut Ctx<'_, '_, Winmm>, (wave, out): (u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    match named(ctx.dll(), wave) {
        Some(Named::Handle(route)) => answer(ctx, "waveOutGetID", out, route.id()),
        Some(Named::Route(_)) | None => Ok(Reply::Return(MMSYSERR_INVALHANDLE)),
    }
}

/// 関数 `api` の出力先 `out` へ `value` を書いて成功を返す。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: `value` を書いて MMSYSERR_NOERROR @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32, value: u32) -> Result<Reply, End> {
    let (_, core, env) = ctx.parts();
    if write_word(core.process, env, out, value)? { Ok(Reply::Return(MMSYSERR_NOERROR)) } else { Err(unsupported(api, WinmmCase::UnwritableWaveAnswer)) }
}

/// 今の音量を関数 `api` の出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: 音量の語を書いて MMSYSERR_NOERROR、最後のエラーは [`volume::succeeded`] @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Reply, End>)]
fn tell_volume(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32) -> Result<Reply, End> {
    let volume = ctx.dll().loudness.volume().word();
    let reply = answer(ctx, api, out, volume)?;
    volume::succeeded(ctx)?;
    Ok(reply)
}

/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: NULL の出力先は MMSYSERR_INVALPARAM、無い装置は MMSYSERR_BADDEVICEID (どちらも最後のエラーを変えない)。他は [`tell_volume`] @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32)) -> Result<Reply, End>)]
fn wave_out_get_volume(ctx: &mut Ctx<'_, '_, Winmm>, (wave, out): (u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    if named(ctx.dll(), wave).is_none() {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    tell_volume(ctx, "waveOutGetVolume", out)
}

/// # 契約
/// - 拒む: [`volume::change`] の拒むもの
/// - 後: 無い装置は MMSYSERR_BADDEVICEID (最後のエラーは変えない)。他はどの装置や HWAVEOUT でもプロセスに一つの音量を変えて MMSYSERR_NOERROR、最後のエラーは [`volume::succeeded`] @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32)) -> Result<Reply, End>)]
fn wave_out_set_volume(ctx: &mut Ctx<'_, '_, Winmm>, (wave, level): (u32, u32)) -> Result<Reply, End> {
    if named(ctx.dll(), wave).is_none() {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    volume::change(ctx, "waveOutSetVolume", Volume::of(level))?;
    volume::succeeded(ctx)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 駆動の側のメッセージの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// この値を返すだけ。
    Value(u32),
    /// 音量を一つ目の引数の指す先へ書く。
    Volume,
    /// 装置の名前の大きさを一つ目の引数の指す先へ書く。
    NameLen,
}

/// waveOutMessage のメッセージの番号のうち、Windows 実機で測ったもの (駆動の側の WODM_* と DRV_*)。
const WODM_INIT: u32 = 0;
const WODM_GETNUMDEVS: u32 = 3;
const WODM_GETDEVCAPS: u32 = 4;
const WODM_OPEN: u32 = 5;
const WODM_GETVOLUME: u32 = 0x10;
const WODM_BUSY: u32 = 0x15;
const WODM_LAST: u32 = 0x17;
const DRV_QUERYDEVICEINTERFACESIZE: u32 = 0x80D;
const DRV_QUERYMAPID: u32 = 0x815;
const DRV_USER: u32 = 0x4000;
const DRV_END: u32 = 0xFFFF;
/// 番号 0 の装置への WODM_GETNUMDEVS の答え。
const DRIVER_DEVICES: u32 = 0x0006_0000;
/// WAVE_MAPPER で開いた装置への WODM_GETNUMDEVS の答え。
const MAPPER_DEVICES: u32 = 1;
/// 仮想の装置の装置の道筋の大きさ (バイト)。
const INTERFACE_SIZE: u32 = 0x80;

/// メッセージ `message` の答え。
///
/// # 契約
/// - 拒む: Windows 実機で測っていないメッセージなら `None`
/// - 後: 番号 3 は 0x60000 (WAVE_MAPPER で開いた HWAVEOUT は 1)、4 と 5 は MMSYSERR_NODRIVER、音量は HWAVEOUT だけが答え (番号なら MMSYSERR_NODRIVER)、装置の道筋の大きさは番号 0 だけが答える。他は MMSYSERR_NOTSUPPORTED @kani(wave_messages)
///
/// 篩型で絞らない: メッセージはどの値でも (分けるだけ)
#[flux_rs::spec(fn(Named, u32) -> Option<Told>)]
const fn told(named: Named, message: u32) -> Option<Told> {
    match (named, message) {
        (Named::Route(Route::Mapper), DRV_QUERYMAPID)
        | (Named::Handle(Route::Device), DRV_QUERYDEVICEINTERFACESIZE)
        | (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_INIT | WODM_BUSY | WODM_LAST | DRV_QUERYMAPID | DRV_USER | DRV_END) => Some(Told::Value(MMSYSERR_NOTSUPPORTED)),
        (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_GETNUMDEVS) => Some(Told::Value(DRIVER_DEVICES)),
        (Named::Handle(Route::Mapper), WODM_GETNUMDEVS) => Some(Told::Value(MAPPER_DEVICES)),
        (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_GETDEVCAPS | WODM_OPEN) | (Named::Route(Route::Device), WODM_GETVOLUME) => Some(Told::Value(MMSYSERR_NODRIVER)),
        (Named::Handle(_), WODM_GETVOLUME) => Some(Told::Volume),
        (Named::Route(Route::Device), DRV_QUERYDEVICEINTERFACESIZE) => Some(Told::NameLen),
        (Named::Route(_) | Named::Handle(_), _) => None,
    }
}

/// # 契約
/// - 拒む: Windows 実機で測っていないメッセージ、書けない出力先は `Unsupported`
/// - 後: 無い装置は MMSYSERR_BADDEVICEID。他は [`told`] の答えで、音量のメッセージの成功だけが [`volume::succeeded`] の最後のエラー @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_message(ctx: &mut Ctx<'_, '_, Winmm>, (wave, message, one, _two): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutMessage";
    let Some(named) = named(ctx.dll(), wave) else { return Ok(Reply::Return(MMSYSERR_BADDEVICEID)) };
    match told(named, message).ok_or(unsupported(API, WinmmCase::UnmeasuredWaveMessage))? {
        Told::Value(value) => Ok(Reply::Return(value)),
        Told::Volume => tell_volume(ctx, API, one),
        Told::NameLen => answer(ctx, API, one, INTERFACE_SIZE),
    }
}

#[cfg(kani)]
mod proofs;
