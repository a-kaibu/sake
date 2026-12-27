//! winmm のミキサー (`mixerGetNumDevs`・`mixerOpen`・`mixerClose`・`mixerGetDevCapsA`・`mixerGetLineInfoA`・
//! `mixerGetLineControlsA`・`mixerGetControlDetailsA`・`mixerSetControlDetails`)。
//!
//! 仮想の音の装置は CI の Windows の仮想の音声装置 (Scream) と同じ一つのミキサーを見せる。能力・線・コントロールと
//! コントロールの初めの値は、Windows 実機で測った表 (build/mixer.rs が guest/mixer.golden から作る `mixer_table.rs`)
//! だけから引く。線とコントロールの名前は 0 まで書き、その後ろのバイトは書かない (Windows 実機と同じ)。MIXERCAPSA の
//! szPname の 0 の後ろは、Windows 実機では winmm の内側の入れ物の残り (ポインタのような値、実行ごとに変わる) が入る。
//! sake は 0 を書く。
//!
//! 変えられるのは音量のコントロールの値だけで、どの線の音量もプロセスに一つの音の大きさ ([`super::volume`]) と同じもの。
//! 開き直しても残る (guest/mixer.golden の keep)。

mod controls;
use self::controls::{write_parts, mixer_get_line_controls_a, mixer_get_control_details_a, mixer_set_control_details};
use sake_save::Save;
use sake::win::args::{DataLength, DeviceNumber, Flags, Mixer, Param};
use crate::cases::WinmmCase;
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::{guest::Va, run::Speakers};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::{Core, Reply};

use super::Winmm;
use super::api::{read_words, write_word};

#[cfg(kani)]
mod proofs;
mod table;
use self::table::{CONTROL_TYPE_AT, Control, DESTINATION_AT, LINE_ID_AT, MAXIMUM_AT, MINIMUM_AT, MIXER_LINES, SOURCE_AT, caps_bytes, control, is_source};

/// 実装しているミキサーの関数。
pub static APIS: [Api; 8] = [
    api!(Winmm, "mixerGetNumDevs", mixer_get_num_devs, loads WaveDevices),
    api!(Winmm, "mixerOpen", mixer_open, loads Unmeasured),
    api!(Winmm, "mixerClose", mixer_close),
    api!(Winmm, "mixerGetDevCapsA", mixer_get_dev_caps_a),
    api!(Winmm, "mixerGetLineInfoA", mixer_get_line_info_a),
    api!(Winmm, "mixerGetLineControlsA", mixer_get_line_controls_a),
    api!(Winmm, "mixerGetControlDetailsA", mixer_get_control_details_a),
    api!(Winmm, "mixerSetControlDetails", mixer_set_control_details),
];

/// MMSYSERR_* と MIXERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MIXERR_INVALLINE: u32 = 0x400;
const MIXERR_INVALCONTROL: u32 = 0x401;
/// mixerGetLineInfoA の引き方 (MIXER_GETLINEINFOF_DESTINATION・SOURCE・LINEID)。
const BY_DESTINATION: u32 = 0;
const BY_SOURCE: u32 = 1;
const BY_LINE_ID: u32 = 2;
/// mixerGetLineControlsA の引き方 (MIXER_GETLINECONTROLSF_ALL・ONEBYTYPE)。
const ALL_CONTROLS: u32 = 0;
const BY_CONTROL_TYPE: u32 = 2;
/// MIXERLINEA の fdwLine の源の印 (MIXERLINE_LINEF_SOURCE)。
const LINE_SOURCE: u32 = 0x8000_0000;
/// 音量のコントロール (MIXERCONTROL_CONTROLTYPE_VOLUME)。
const CONTROL_VOLUME: u32 = 0x5003_0001;
/// 構造体の大きさ。
const CAPS_LEN: u32 = 48;
const CAPS_SHORT: u32 = 4;
const LINE_LEN: u32 = 168;
const CONTROL_LEN: u32 = 148;
const LIST_LEN: u32 = 24;
const DETAILS_LEN: u32 = 24;
/// MIXERCONTROLDETAILS の値の大きさ (MIXERCONTROLDETAILS_UNSIGNED)。
const VALUE_LEN: u32 = 4;
/// 初めの引数が装置の番号ではなく HMIXER だと言う旗 (MIXER_OBJECTF_HMIXER)。
const OBJECT_HANDLE: u32 = 0x8000_0000;
/// mixerOpen の、値が変わったことをウィンドウへ知らせる旗。
const CALLBACK_WINDOW: u32 = 0x0001_0000;
/// 最初の HMIXER と、その次への増え方。
const FIRST_MIXER: u32 = 0x0000_E001;
const MIXER_STEP: u32 = 2;

/// プロセスのミキサーの状態。
#[derive(Debug, Default, Save)]
pub struct Mixers {
    /// 開いている HMIXER から、値が変わったことを知らせるウィンドウ (0 は知らせない)。
    #[save(1)]
    open: BTreeMap<u32, u32>,
    /// 次の HMIXER (0 なら FIRST_MIXER)。
    #[save(2)]
    next: u32,
    /// mixerGetNumDevs を一度でも呼んだ (初めての呼び出しだけが最後のエラーを 0 にする)。
    #[save(3)]
    counted: bool,
    /// mixerOpen が一度でも成功した (初めての成功だけが最後のエラーを 0 にする)。
    #[save(4)]
    opened: bool,
}

impl Mixers {
    /// 値の変わったことをウィンドウへ知らせるミキサーが開いているか。
    ///
    /// # 契約
    /// - 後: 知らせるウィンドウのある HMIXER が一つでもあれば真 @test(sake::guests mixer::the_default_host_matches_windows)
    pub(super) fn notifies(&self) -> bool {
        self.open.values().any(|window| *window != 0)
    }
}

/// 仮想の音の装置が無ければ拒む。
///
/// # 契約
/// - 拒む: 音の装置の無い機械 (Windows 実機で測っていない) は `Unsupported`
/// - 後: 仮想の音の装置がある @test(sake::guests mixer::the_default_host_matches_windows)
fn speakers(core: &Core, api: &'static str) -> Result<(), End> {
    match core.speakers {
        Speakers::Virtual => Ok(()),
        Speakers::None => Err(unsupported(api, WinmmCase::MixerWithoutDevice)),
    }
}

/// 開いている HMIXER でなければ拒む。
///
/// # 契約
/// - 拒む: 開いていないハンドルか装置の番号 (Windows 実機で測っていない) は `Unsupported`
/// - 後: 開いている HMIXER @test(sake::guests mixer::the_default_host_matches_windows)
fn opened(winmm: &Winmm, api: &'static str, mixer: u32) -> Result<(), End> {
    if winmm.mixers.open.contains_key(&mixer) {
        return Ok(());
    }
    Err(unsupported(api, WinmmCase::UnopenedMixer))
}

/// # 契約
/// - 拒む: 音の装置の無い機械は `Unsupported`
/// - 後: 1 (仮想の装置のミキサー一つ)。プロセスで初めての呼び出しだけが最後のエラーを 0 にする @test(sake::guests mixer::the_default_host_matches_windows)
fn mixer_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    speakers(ctx.core(), "mixerGetNumDevs")?;
    if !ctx.dll().mixers.counted {
        ctx.dll_mut().mixers.counted = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// mixerOpen の知らせる相手のウィンドウ (知らせないなら 0)。
///
/// # 契約
/// - 拒む: 渡す値があるか、ウィンドウの他の相手か、知らせないのに相手があれば `None`
/// - 後: 旗 0 は 0、CALLBACK_WINDOW は `callback` @kani(mixer_open_window)
const fn notified(callback: u32, instance: u32, flags: u32) -> Option<u32> {
    match (flags, instance) {
        (0, 0) if callback == 0 => Some(0),
        (CALLBACK_WINDOW, 0) => Some(callback),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 音の装置の無い機械、CALLBACK_WINDOW でない通知や MIXER_OBJECTF の指定、NULL か書けない出力先は `Unsupported`
/// - 後: 装置の番号が 0 でなければ MMSYSERR_BADDEVICEID (最後のエラーは変えない)。0 なら新しい HMIXER を書いて MMSYSERR_NOERROR。プロセスで初めての成功だけが最後のエラーを 0 にする @test(sake::guests mixer::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — HMIXER の値を使い切れば `End`
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, DeviceNumber, Param, Param, Flags)) -> Result<Reply, End>)]
fn mixer_open(ctx: &mut Ctx<'_, '_, Winmm>, (out, id, callback, instance, flags): (Va, DeviceNumber, Param, Param, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerOpen";
    let (winmm, core, env) = ctx.parts();
    speakers(core, API)?;
    let window = notified(callback.0, instance.0, flags.0).ok_or(unsupported(API, WinmmCase::NotifyOrObjectFlags))?;
    if id.0 != 0 {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    if out.get() == 0 {
        return Err(unsupported(API, WinmmCase::NullMixerOut));
    }
    let mixers = &mut winmm.mixers;
    let handle = if mixers.next == 0 { FIRST_MIXER } else { mixers.next };
    let next = handle.checked_add(MIXER_STEP).ok_or(unsupported(API, WinmmCase::MixerHandlesExhausted))?;
    if !write_word(core.process, env, out.get(), handle)? {
        return Err(unsupported(API, WinmmCase::UnwritableMixerOut));
    }
    mixers.next = next;
    mixers.open.insert(handle, window);
    let first = !mixers.opened;
    mixers.opened = true;
    if first {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 後: 開いている HMIXER なら閉じて MMSYSERR_NOERROR、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer,)) -> Result<Reply, End>)]
fn mixer_close(ctx: &mut Ctx<'_, '_, Winmm>, (mixer,): (Mixer,)) -> Result<Reply, End> {
    if ctx.dll_mut().mixers.open.remove(&mixer.0).is_some() {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    Ok(Reply::Return(MMSYSERR_INVALHANDLE))
}

/// # 契約
/// - 拒む: 音の装置の無い機械、0 でも開いている HMIXER でもない番号、48 と 4 以外の大きさ、書けない入れ物は `Unsupported`
/// - 後: MIXERCAPSA の初めの「大きさ」バイトを書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (DeviceNumber, Va, DataLength)) -> Result<Reply, End>)]
fn mixer_get_dev_caps_a(ctx: &mut Ctx<'_, '_, Winmm>, (id, caps, size): (DeviceNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "mixerGetDevCapsA";
    let (winmm, core, env) = ctx.parts();
    speakers(core, API)?;
    if id.0 != 0 {
        opened(winmm, API, id.0)?;
    }
    if size.0 != CAPS_LEN && size.0 != CAPS_SHORT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMixerCapsSize));
    }
    let mut data = caps_bytes();
    data.truncate(sake::guest::host_len(size.0));
    if !write_parts(core.process, env, caps.get(), &[(0, data)])? {
        return Err(unsupported(API, WinmmCase::UnwritableMixerCaps));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: 開いていない HMIXER、読めないか大きさが 168 でない MIXERLINEA、無い行き先の源、測っていない引き方、書けない入れ物は `Unsupported`
/// - 後: 引き方 (行き先・源・線の番号) で表の線を探し、あればその MIXERLINEA を書いて MMSYSERR_NOERROR (行き先の線なら最後のエラーを ERROR_INVALID_PARAMETER にする)、無ければ MIXERR_INVALLINE (最後のエラーは変えない) @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer, Va, Flags)) -> Result<Reply, End>)]
fn mixer_get_line_info_a(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (Mixer, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerGetLineInfoA";
    let (winmm, core, env) = ctx.parts();
    opened(winmm, API, mixer.0)?;
    let [size, destination, source, id] = read_words::<4>(core.process, env, addr.get())?.ok_or(unsupported(API, WinmmCase::UnreadableMixerLine))?;
    if size != LINE_LEN {
        return Err(unsupported(API, WinmmCase::UnmeasuredMixerLineSize));
    }
    let found = match flags.0 {
        BY_DESTINATION => MIXER_LINES.iter().find(|line| !is_source(line) && line.words[DESTINATION_AT] == destination),
        BY_SOURCE => {
            if !MIXER_LINES.iter().any(|line| !is_source(line) && line.words[DESTINATION_AT] == destination) {
                return Err(unsupported(API, WinmmCase::MissingDestinationSource));
            }
            MIXER_LINES.iter().find(|line| is_source(line) && line.words[DESTINATION_AT] == destination && line.words[SOURCE_AT] == source)
        }
        BY_LINE_ID => MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id),
        _ => return Err(unsupported(API, WinmmCase::UnmeasuredLineInfoQuery)),
    };
    let Some(line) = found else { return Ok(Reply::Return(MIXERR_INVALLINE)) };
    if !write_parts(core.process, env, addr.get(), &line.parts())? {
        return Err(unsupported(API, WinmmCase::UnwritableMixerLine));
    }
    if !is_source(line) {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
