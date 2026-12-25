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

use crate::win::cases::WinmmCase;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::end::End;
use crate::guest::Va;
use crate::run::Speakers;
use crate::win::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use kome::ProcessId;

use crate::win::{Env, Reply};

use super::Winmm;
use super::api::{read_words, write_word};
use super::volume::{self, Volume};

#[cfg(kani)]
mod proofs;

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

/// Windows 実機の MIXERCAPSA。
struct Caps {
    /// wMid と wPid。
    ids: u32,
    /// vDriverVersion。
    version: u32,
    /// szPname (0 を含まない)。
    pname: &'static [u8],
    /// fdwSupport。
    support: u32,
    /// cDestinations。
    destinations: u32,
}

/// Windows 実機の MIXERLINEA と、その線のコントロール。
struct Line {
    /// cbStruct から cControls までの 10 語。
    words: [u32; 10],
    /// szShortName (0 を含まない)。
    short: &'static [u8],
    /// szName (0 を含まない)。
    name: &'static [u8],
    /// Target の dwType・dwDeviceID・wMid と wPid・vDriverVersion。
    target: [u32; 4],
    /// Target の szPname (0 を含まない)。
    pname: &'static [u8],
    /// この線のコントロール。
    controls: &'static [Control],
}

/// Windows 実機の MIXERCONTROLA と、その初めの値。
struct Control {
    /// cbStruct・dwControlID・dwControlType・fdwControl・cMultipleItems。
    words: [u32; 5],
    /// szShortName (0 を含まない)。
    short: &'static [u8],
    /// szName (0 を含まない)。
    name: &'static [u8],
    /// Bounds の 6 語。
    bounds: [u32; 6],
    /// Metrics の 6 語。
    metrics: [u32; 6],
    /// 初めの値。
    value: u32,
}

include!(concat!(env!("OUT_DIR"), "/mixer_table.rs"));

/// MIXERLINEA の数の欄の位置 (dwDestination・dwSource・dwLineID・fdwLine)。
const DESTINATION_AT: usize = 1;
const SOURCE_AT: usize = 2;
const LINE_ID_AT: usize = 3;
const LINE_FLAGS_AT: usize = 4;
/// MIXERCONTROLA の数の欄の位置 (dwControlID・dwControlType)。
const CONTROL_ID_AT: usize = 1;
const CONTROL_TYPE_AT: usize = 2;
/// Bounds の dwMinimum・dwMaximum の位置。
const MINIMUM_AT: usize = 0;
const MAXIMUM_AT: usize = 1;

impl Line {
    /// MIXERLINEA に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 数の欄 (0)、短い名前と 0 (40)、名前と 0 (56)、Target の 4 語 (120)、szPname と 0 (136) @test(sake::guests mixer::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, Vec<u8>)>)]
    fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        vec![(0, bytes(&self.words)), (40, named(self.short)), (56, named(self.name)), (120, bytes(&self.target)), (136, named(self.pname))]
    }
}

impl Control {
    /// MIXERCONTROLA に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 数の欄 (0)、短い名前と 0 (20)、名前と 0 (36)、Bounds と Metrics (100) @test(sake::guests mixer::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, Vec<u8>)>)]
    fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        let mut tail = bytes(&self.bounds);
        tail.extend(bytes(&self.metrics));
        vec![(0, bytes(&self.words)), (20, named(self.short)), (36, named(self.name)), (100, tail)]
    }
}

/// 語の並びの小さい端のバイト。
///
/// # 契約
/// - 拒む: なし
/// - 後: 各語の 4 バイトを順に並べたもの @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u32]) -> Vec<u8>)]
fn bytes(words: &[u32]) -> Vec<u8> {
    crate::guest::le_bytes(words)
}

/// 名前と終わりの 0。
///
/// # 契約
/// - 拒む: なし
/// - 後: 名前のバイトと 0 @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
fn named(text: &[u8]) -> Vec<u8> {
    let mut out = text.to_vec();
    out.push(0);
    out
}

/// MIXERCAPSA の 48 バイト (szPname の 0 の後ろは 0)。
///
/// # 契約
/// - 拒む: なし
/// - 後: wMid と wPid、vDriverVersion、32 バイトの szPname、fdwSupport、cDestinations @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn() -> Vec<u8>)]
fn caps_bytes() -> Vec<u8> {
    let caps = &MIXER_CAPS;
    let mut out = bytes(&[caps.ids, caps.version]);
    let mut pname = caps.pname.to_vec();
    pname.resize(32, 0);
    out.extend(pname);
    out.extend(bytes(&[caps.support, caps.destinations]));
    out
}

/// 源の線か (fdwLine に MIXERLINE_LINEF_SOURCE)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 源の線なら `true`、行き先の線なら `false` @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
const fn is_source(line: &Line) -> bool {
    line.words[LINE_FLAGS_AT] & LINE_SOURCE != 0
}

/// 番号のコントロール。
///
/// # 契約
/// - 拒む: なし
/// - 後: 表のどれかの線の、dwControlID が `id` のコントロール。無ければ `None` @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<&Control>)]
fn control(id: u32) -> Option<&'static Control> {
    MIXER_LINES.iter().flat_map(|line| line.controls).find(|control| control.words[CONTROL_ID_AT] == id)
}

/// プロセスのミキサーの状態。
#[derive(Debug, Default)]
pub struct Mixers {
    /// 開いている HMIXER から、値が変わったことを知らせるウィンドウ (0 は知らせない)。
    open: BTreeMap<u32, u32>,
    /// 次の HMIXER (0 なら FIRST_MIXER)。
    next: u32,
    /// mixerGetNumDevs を一度でも呼んだ (初めての呼び出しだけが最後のエラーを 0 にする)。
    counted: bool,
    /// mixerOpen が一度でも成功した (初めての成功だけが最後のエラーを 0 にする)。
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

/// コントロールの今の値。
///
/// # 契約
/// - 後: 音量のコントロールはどの線でもプロセスの音の大きさの左右の大きい方、他は表の値 @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: コントロールは表のどれでも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Winmm, &Control) -> u32)]
fn value(winmm: &Winmm, control: &Control) -> u32 {
    if control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME { u32::from(winmm.loudness.volume().loudest()) } else { control.value }
}

/// 仮想の音の装置が無ければ拒む。
///
/// # 契約
/// - 拒む: 音の装置の無い機械 (Windows 実機で測っていない) は `Unsupported`
/// - 後: 仮想の音の装置がある @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
fn speakers(winmm: &Winmm, api: &'static str) -> Result<(), End> {
    match winmm.speakers {
        Speakers::Virtual => Ok(()),
        Speakers::None => Err(unsupported(api, WinmmCase::MixerWithoutDevice)),
    }
}

/// 開いている HMIXER でなければ拒む。
///
/// # 契約
/// - 拒む: 開いていないハンドルか装置の番号 (Windows 実機で測っていない) は `Unsupported`
/// - 後: 開いている HMIXER @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Winmm, &str, u32) -> Result<(), End>)]
fn opened(winmm: &Winmm, api: &'static str, mixer: u32) -> Result<(), End> {
    if winmm.mixers.open.contains_key(&mixer) {
        return Ok(());
    }
    Err(unsupported(api, WinmmCase::UnopenedMixer))
}

/// ゲストへ部分ごとに書く。書けなければ `false`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `true`、どこかが書けなければ `false`
/// - 変える: env
/// - 失敗: 変えうる env — 書けた部分は残る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, &[(u32, Vec<u8>)]) -> Result<bool, End>)]
fn write_parts(process: ProcessId, env: &mut Env<'_>, addr: u32, parts: &[(u32, Vec<u8>)]) -> Result<bool, End> {
    for (offset, data) in parts {
        let Some(at) = addr.checked_add(*offset) else { return Ok(false) };
        if abi::write_bytes(process, env, Va::new(at), data).or_none()?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// # 契約
/// - 拒む: 音の装置の無い機械は `Unsupported`
/// - 後: 1 (仮想の装置のミキサー一つ)。プロセスで初めての呼び出しだけが最後のエラーを 0 にする @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn mixer_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    speakers(ctx.dll(), "mixerGetNumDevs")?;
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
///
/// 篩型で絞らない: ゲストの値はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
const fn notified(callback: u32, instance: u32, flags: u32) -> Option<u32> {
    match (flags, instance) {
        (0, 0) if callback == 0 => Some(0),
        (CALLBACK_WINDOW, 0) => Some(callback),
        _ => None,
    }
}

/// MIXERCONTROLDETAILS の頭の語 (cbStruct・cChannels・cMultipleItems・cbDetails) は、全ての声部を一つにした一語の値の形か。
///
/// # 契約
/// - 後: 大きさ 24・声部 1・項目 0・値 4 バイトなら真 @kani(mixer_details_form)
///
/// 篩型で絞らない: ゲストの値はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 4]) -> bool)]
const fn single_value([size, channels, multiple, value_size]: [u32; 4]) -> bool {
    size == DETAILS_LEN && channels == 1 && multiple == 0 && value_size == VALUE_LEN
}

/// MIXERLINECONTROLSA の大きさの二語 (cbStruct・cbmxctrl) と旗の形。種類で一つを選ぶなら真、線の全てなら偽。
///
/// # 契約
/// - 拒む: 大きさが 24 と 148 でなければ `UnmeasuredControlsSize`、他の旗は `ControlsOneById`
/// - 後: MIXER_GETLINECONTROLSF_ONEBYTYPE なら真、MIXER_GETLINECONTROLSF_ALL なら偽 @kani(mixer_controls_form)
///
/// 篩型で絞らない: ゲストの値はどの値でも (分けるだけ)
#[flux_rs::spec(fn([u32; 2], u32) -> Result<bool, WinmmCase>)]
const fn selection([size, control_size]: [u32; 2], flags: u32) -> Result<bool, WinmmCase> {
    if size != LIST_LEN || control_size != CONTROL_LEN {
        return Err(WinmmCase::UnmeasuredControlsSize);
    }
    match flags {
        ALL_CONTROLS => Ok(false),
        BY_CONTROL_TYPE => Ok(true),
        _ => Err(WinmmCase::ControlsOneById),
    }
}

/// # 契約
/// - 拒む: 音の装置の無い機械、CALLBACK_WINDOW でない通知や MIXER_OBJECTF の指定、NULL か書けない出力先は `Unsupported`
/// - 後: 装置の番号が 0 でなければ MMSYSERR_BADDEVICEID (最後のエラーは変えない)。0 なら新しい HMIXER を書いて MMSYSERR_NOERROR。プロセスで初めての成功だけが最後のエラーを 0 にする @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — HMIXER の値を使い切れば `End`
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_open(ctx: &mut Ctx<'_, '_, Winmm>, (out, id, callback, instance, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerOpen";
    let (winmm, core, env) = ctx.parts();
    speakers(winmm, API)?;
    let window = notified(callback, instance, flags).ok_or(unsupported(API, WinmmCase::NotifyOrObjectFlags))?;
    if id != 0 {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    if out == 0 {
        return Err(unsupported(API, WinmmCase::NullMixerOut));
    }
    let mixers = &mut winmm.mixers;
    let handle = if mixers.next == 0 { FIRST_MIXER } else { mixers.next };
    let next = handle.checked_add(MIXER_STEP).ok_or(unsupported(API, WinmmCase::MixerHandlesExhausted))?;
    if !write_word(core.process, env, out, handle)? {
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
/// - 拒む: なし
/// - 後: 開いている HMIXER なら閉じて MMSYSERR_NOERROR、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn mixer_close(ctx: &mut Ctx<'_, '_, Winmm>, (mixer,): (u32,)) -> Result<Reply, End> {
    if ctx.dll_mut().mixers.open.remove(&mixer).is_some() {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    Ok(Reply::Return(MMSYSERR_INVALHANDLE))
}

/// # 契約
/// - 拒む: 音の装置の無い機械、0 でも開いている HMIXER でもない番号、48 と 4 以外の大きさ、書けない入れ物は `Unsupported`
/// - 後: MIXERCAPSA の初めの「大きさ」バイトを書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_get_dev_caps_a(ctx: &mut Ctx<'_, '_, Winmm>, (id, caps, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerGetDevCapsA";
    let (winmm, core, env) = ctx.parts();
    speakers(winmm, API)?;
    if id != 0 {
        opened(winmm, API, id)?;
    }
    if size != CAPS_LEN && size != CAPS_SHORT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMixerCapsSize));
    }
    let mut data = caps_bytes();
    data.truncate(crate::guest::host_len(size));
    if !write_parts(core.process, env, caps, &[(0, data)])? {
        return Err(unsupported(API, WinmmCase::UnwritableMixerCaps));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: 開いていない HMIXER、読めないか大きさが 168 でない MIXERLINEA、無い行き先の源、測っていない引き方、書けない入れ物は `Unsupported`
/// - 後: 引き方 (行き先・源・線の番号) で表の線を探し、あればその MIXERLINEA を書いて MMSYSERR_NOERROR (行き先の線なら最後のエラーを ERROR_INVALID_PARAMETER にする)、無ければ MIXERR_INVALLINE (最後のエラーは変えない) @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_get_line_info_a(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerGetLineInfoA";
    let (winmm, core, env) = ctx.parts();
    opened(winmm, API, mixer)?;
    let [size, destination, source, id] = read_words::<4>(core.process, env, addr)?.ok_or(unsupported(API, WinmmCase::UnreadableMixerLine))?;
    if size != LINE_LEN {
        return Err(unsupported(API, WinmmCase::UnmeasuredMixerLineSize));
    }
    let found = match flags {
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
    if !write_parts(core.process, env, addr, &line.parts())? {
        return Err(unsupported(API, WinmmCase::UnwritableMixerLine));
    }
    if !is_source(line) {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: 開いていない HMIXER、番号 (MIXER_GETLINECONTROLSF_ONEBYID) の引き方、読めないか大きさの違う MIXERLINECONTROLSA、無い線、線に無い種類、引いたコントロールの数と違う数、148 でない MIXERCONTROLA の大きさ、書けない入れ物は `Unsupported`
/// - 後: 線の全てのコントロールか、線の初めの、求めた種類のコントロールの MIXERCONTROLA を並べて書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_get_line_controls_a(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerGetLineControlsA";
    let (winmm, core, env) = ctx.parts();
    opened(winmm, API, mixer)?;
    let [size, id, wanted, count, control_size, array] = read_words::<6>(core.process, env, addr)?.ok_or(unsupported(API, WinmmCase::UnreadableLineControls))?;
    let by_type = selection([size, control_size], flags).map_err(|case| unsupported(API, case))?;
    let line = MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id).ok_or(unsupported(API, WinmmCase::MissingLineControl))?;
    let found = if by_type {
        let at = line.controls.iter().position(|control| control.words[CONTROL_TYPE_AT] == wanted).ok_or(unsupported(API, WinmmCase::MissingLineControl))?;
        line.controls.get(at..at.saturating_add(1)).unwrap_or(&[])
    } else {
        line.controls
    };
    if usize::try_from(count).ok() != Some(found.len()) {
        return Err(unsupported(API, WinmmCase::ControlCountMismatch));
    }
    for (index, control) in (0u32..).zip(found) {
        let at = index.checked_mul(CONTROL_LEN).and_then(|offset| array.checked_add(offset)).ok_or(unsupported(API, WinmmCase::UnwritableMixerControl))?;
        if !write_parts(core.process, env, at, &control.parts())? {
            return Err(unsupported(API, WinmmCase::UnwritableMixerControl));
        }
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// MIXERCONTROLDETAILS (値を一つ、1 チャンネル) を読み、コントロールの番号と値の在りかを返す。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、装置の番号 0 でも開いている HMIXER でもない番号、MIXER_GETCONTROLDETAILSF_VALUE と MIXER_OBJECTF_HMIXER 以外の指定、読めないか測っていない形の MIXERCONTROLDETAILS は `Unsupported`
/// - 後: (dwControlID, paDetails)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Winmm, ProcessId, &mut Env, &str, u32, u32, u32) -> Result<(u32, u32), End>)]
fn details(winmm: &Winmm, process: ProcessId, env: &mut Env<'_>, api: &'static str, mixer: u32, addr: u32, flags: u32) -> Result<(u32, u32), End> {
    speakers(winmm, api)?;
    if mixer != 0 || flags != 0 {
        opened(winmm, api, mixer)?;
    }
    if flags & !OBJECT_HANDLE != 0 {
        return Err(unsupported(api, WinmmCase::ListTextOrObjectFlags));
    }
    let [size, id, channels, multiple, value_size, values] = read_words::<6>(process, env, addr)?.ok_or(unsupported(api, WinmmCase::UnreadableControlDetails))?;
    if !single_value([size, channels, multiple, value_size]) {
        return Err(unsupported(api, WinmmCase::UnmeasuredControlDetailsForm));
    }
    Ok((id, values))
}

/// # 契約
/// - 拒む: `details` が拒む形と、書けない値の入れ物は `Unsupported`
/// - 後: コントロールがあればその今の値を書いて MMSYSERR_NOERROR、無ければ MIXERR_INVALCONTROL。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_get_control_details_a(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerGetControlDetailsA";
    let (winmm, core, env) = ctx.parts();
    let (id, values) = details(winmm, core.process, env, API, mixer, addr, flags)?;
    let Some(control) = control(id) else { return Ok(Reply::Return(MIXERR_INVALCONTROL)) };
    if !write_word(core.process, env, values, value(winmm, control))? {
        return Err(unsupported(API, WinmmCase::UnwritableControlDetails));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: `details` が拒む形、無いか音量でないコントロール、読めない値、ウィンドウへ知らせるミキサーが開いているときの変更は `Unsupported`
/// - 後: 値が Bounds の範囲ならプロセスの音の大きさを左右ともその値にして MMSYSERR_NOERROR (最後のエラーは変えない)。範囲の外なら変えずに MMSYSERR_NOERROR と最後のエラー ERROR_TOO_MANY_POSTS @test(sake::guests mixer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mixer_set_control_details(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mixerSetControlDetails";
    let (winmm, core, env) = ctx.parts();
    let (id, values) = details(winmm, core.process, env, API, mixer, addr, flags)?;
    let control = control(id).filter(|control| control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME).ok_or(unsupported(API, WinmmCase::SetMissingOrNonVolume))?;
    let [value] = read_words::<1>(core.process, env, values)?.ok_or(unsupported(API, WinmmCase::UnreadableControlDetailsValue))?;
    let level = u16::try_from(value).ok().filter(|_| (control.bounds[MINIMUM_AT]..=control.bounds[MAXIMUM_AT]).contains(&value));
    let Some(level) = level else {
        ctx.set_last_error(WinError::TOO_MANY_POSTS)?;
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    };
    volume::change(ctx, API, Volume::even(level))?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
