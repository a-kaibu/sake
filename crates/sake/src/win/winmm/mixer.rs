//! winmm のミキサー (`mixerGetNumDevs`・`mixerOpen`・`mixerClose`・`mixerGetDevCapsA`・`mixerGetLineInfoA`・
//! `mixerGetLineControlsA`・`mixerGetControlDetailsA`・`mixerSetControlDetails`)。
//!
//! 仮想の音の装置は CI の Windows の仮想の音声装置 (Scream) と同じ一つのミキサーを見せる。能力・線・コントロールと
//! コントロールの初めの値は、Windows 実機で測った表 (build/mixer.rs が guest/mixer.golden から作る `mixer_table.rs`)
//! だけから引く。線とコントロールの名前は 0 まで書き、その後ろのバイトは書かない (Windows 実機と同じ)。MIXERCAPSA の
//! szPname の 0 の後ろは、Windows 実機では winmm の内側の入れ物の残り (ポインタのような値、実行ごとに変わる) が入る。
//! sake は 0 を書く。
//!
//! 値はミキサーの装置の状態で、開き直しても残る (guest/mixer.golden の keep)。変えられるのは音量のコントロールの値だけ。

use std::collections::{BTreeMap, BTreeSet};

use crate::end::End;
use crate::guest::Va;
use crate::run::Speakers;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

use super::api::{read_words, write_word};

/// 実装しているミキサーの関数。
pub static APIS: [Api; 8] = [
    api!("winmm", "mixerGetNumDevs", mixer_get_num_devs, 0),
    api!("winmm", "mixerOpen", mixer_open, 5),
    api!("winmm", "mixerClose", mixer_close, 1),
    api!("winmm", "mixerGetDevCapsA", mixer_get_dev_caps_a, 3),
    api!("winmm", "mixerGetLineInfoA", mixer_get_line_info_a, 3),
    api!("winmm", "mixerGetLineControlsA", mixer_get_line_controls_a, 3),
    api!("winmm", "mixerGetControlDetailsA", mixer_get_control_details_a, 3),
    api!("winmm", "mixerSetControlDetails", mixer_set_control_details, 3),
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
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 数の欄 (0)、短い名前と 0 (40)、名前と 0 (56)、Target の 4 語 (120)、szPname と 0 (136) @test(sake::mixer mixer::the_default_host_matches_windows)
    /// - 変える: なし
    fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        vec![(0, bytes(&self.words)), (40, named(self.short)), (56, named(self.name)), (120, bytes(&self.target)), (136, named(self.pname))]
    }
}

impl Control {
    /// MIXERCONTROLA に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 数の欄 (0)、短い名前と 0 (20)、名前と 0 (36)、Bounds と Metrics (100) @test(sake::mixer mixer::the_default_host_matches_windows)
    /// - 変える: なし
    fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        let mut tail = bytes(&self.bounds);
        tail.extend(bytes(&self.metrics));
        vec![(0, bytes(&self.words)), (20, named(self.short)), (36, named(self.name)), (100, tail)]
    }
}

/// 語の並びの小さい端のバイト。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 各語の 4 バイトを順に並べたもの @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 名前と終わりの 0。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 名前のバイトと 0 @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
fn named(text: &[u8]) -> Vec<u8> {
    let mut out = text.to_vec();
    out.push(0);
    out
}

/// MIXERCAPSA の 48 バイト (szPname の 0 の後ろは 0)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: wMid と wPid、vDriverVersion、32 バイトの szPname、fdwSupport、cDestinations @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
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
/// - 前: なし
/// - 拒む: なし
/// - 後: 源の線なら `true`、行き先の線なら `false` @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
fn is_source(line: &Line) -> bool {
    line.words[LINE_FLAGS_AT] & LINE_SOURCE != 0
}

/// 番号のコントロール。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 表のどれかの線の、dwControlID が `id` のコントロール。無ければ `None` @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
fn control(id: u32) -> Option<&'static Control> {
    MIXER_LINES.iter().flat_map(|line| line.controls).find(|control| control.words[CONTROL_ID_AT] == id)
}

/// プロセスのミキサーの状態。
#[derive(Debug, Default)]
pub struct Mixers {
    /// 開いている HMIXER。
    open: BTreeSet<u32>,
    /// 次の HMIXER (0 なら FIRST_MIXER)。
    next: u32,
    /// ゲストが変えたコントロールの値 (コントロールの番号から値)。無ければ表の初めの値。
    values: BTreeMap<u32, u32>,
    /// mixerGetNumDevs を一度でも呼んだ (初めての呼び出しだけが最後のエラーを 0 にする)。
    counted: bool,
    /// mixerOpen が一度でも成功した (初めての成功だけが最後のエラーを 0 にする)。
    opened: bool,
}

impl Mixers {
    /// コントロールの今の値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: ゲストが変えた値、変えていなければ表の初めの値 @test(sake::mixer mixer::the_default_host_matches_windows)
    /// - 変える: なし
    fn value(&self, control: &Control) -> u32 {
        self.values.get(&control.words[CONTROL_ID_AT]).copied().unwrap_or(control.value)
    }
}

/// 仮想の音の装置が無ければ拒む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 音の装置の無い機械 (Windows 実機で測っていない) は `Unsupported`
/// - 後: 仮想の音の装置がある @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: なし
fn speakers(win: &Windows, api: &'static str) -> Result<(), End> {
    match win.winmm.speakers {
        Speakers::Virtual => Ok(()),
        Speakers::None => Err(unsupported(api, "音の装置の無い機械のミキサー")),
    }
}

/// 開いている HMIXER か。実機は開いていないハンドルを MMSYSERR_BADDEVICEID で返す
/// (membad プローブの mxline.zeros/devid — 読めるゴミや大きい番号は例外でなく失敗の返り値)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 開いている HMIXER なら真
/// - 変える: なし
fn opened(win: &Windows, mixer: u32) -> bool {
    // 実機は小さい番号を装置の番号としても受け付ける (membad プローブの mxline.null — 0 は装置 0 で成功)。
    // sake のミキサーは装置を 1 つだけ用意するので 0 だけを装置の番号として有効とする。
    mixer == 0 || win.winmm.mixers.open.contains(&mixer)
}

/// ゲストへ部分ごとに書く。書けなければ `false`。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `true`、どこかが書けなければ `false`
/// - 変える: env
/// - 失敗: 変えうる env — 書けた部分は残る
fn write_parts(win: &Windows, env: &mut Env<'_>, addr: u32, parts: &[(u32, Vec<u8>)]) -> Result<bool, End> {
    env.mem(win.process, |mem| {
        parts.iter().all(|(offset, data)| addr.checked_add(*offset).is_some_and(|at| mem.write(Va::new(at), data).is_ok()))
    })
}

/// # 契約
/// - 前: なし
/// - 拒む: 音の装置の無い機械は `Unsupported`
/// - 後: 1 (仮想の装置のミキサー一つ)。プロセスで初めての呼び出しだけが最後のエラーを 0 にする @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書く途中で止まる
fn mixer_get_num_devs(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    speakers(win, "mixerGetNumDevs")?;
    if !win.winmm.mixers.counted {
        win.winmm.mixers.counted = true;
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: 音の装置の無い機械、通知や MIXER_OBJECTF の指定、NULL か書けない出力先は `Unsupported`
/// - 後: 装置の番号が 0 でなければ MMSYSERR_BADDEVICEID (最後のエラーは変えない)。0 なら新しい HMIXER を書いて MMSYSERR_NOERROR。プロセスで初めての成功だけが最後のエラーを 0 にする @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — HMIXER の値を使い切れば `End`
fn mixer_open(win: &mut Windows, env: &mut Env<'_>, at: At, [out, id, callback, instance, flags]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "mixerOpen";
    speakers(win, API)?;
    if callback != 0 || instance != 0 || flags != 0 {
        return Err(unsupported(API, "通知や MIXER_OBJECTF の指定"));
    }
    if id != 0 {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    if out == 0 {
        return Err(unsupported(API, "NULL の HMIXER の出力先"));
    }
    let mixers = &mut win.winmm.mixers;
    let handle = if mixers.next == 0 { FIRST_MIXER } else { mixers.next };
    let next = handle.checked_add(MIXER_STEP).ok_or(unsupported(API, "HMIXER の値を使い切る"))?;
    if !write_word(win, env, out, handle)? {
        return Err(unsupported(API, "書けない HMIXER の出力先"));
    }
    let mixers = &mut win.winmm.mixers;
    mixers.next = next;
    mixers.open.insert(handle);
    let first = !mixers.opened;
    mixers.opened = true;
    if first {
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 開いている HMIXER なら閉じて MMSYSERR_NOERROR、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn mixer_close(win: &mut Windows, _: &mut Env<'_>, _: At, [mixer]: [u32; 1]) -> Result<Reply, End> {
    if win.winmm.mixers.open.remove(&mixer) {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    Ok(Reply::Return(MMSYSERR_INVALHANDLE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 音の装置の無い機械、48 と 4 以外の大きさ、書けない入れ物は `Unsupported`
/// - 後: MIXERCAPSA の初めの「大きさ」バイトを書いて MMSYSERR_NOERROR。0 でも開いている HMIXER でもない番号は MMSYSERR_BADDEVICEID (2)。最後のエラーは変えない @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn mixer_get_dev_caps_a(win: &mut Windows, env: &mut Env<'_>, _: At, [id, caps, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "mixerGetDevCapsA";
    speakers(win, API)?;
    if id != 0 {
        // 実機は開いていないハンドルか範囲の外の番号を MMSYSERR_BADDEVICEID (2) で graceful に失敗させる
        // (membad プローブの mixer.badid/wild は両方 2)。
        if !win.winmm.mixers.open.contains(&id) {
            return Ok(Reply::Return(2));
        }
    }
    if size != CAPS_LEN && size != CAPS_SHORT {
        return Err(unsupported(API, "測っていない大きさの MIXERCAPSA"));
    }
    let mut data = caps_bytes();
    data.truncate(usize::try_from(size).unwrap_or(0));
    if !write_parts(win, env, caps, &[(0, data)])? {
        return Err(unsupported(API, "書けない MIXERCAPSA"));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 前: なし
/// - 拒む: 開いていない HMIXER、読めないか大きさが 168 でない MIXERLINEA、無い行き先の源、測っていない引き方、書けない入れ物は `Unsupported`
/// - 後: 引き方 (行き先・源・線の番号) で表の線を探し、あればその MIXERLINEA を書いて MMSYSERR_NOERROR (行き先の線なら最後のエラーを ERROR_INVALID_PARAMETER にする)、無ければ MIXERR_INVALLINE (最後のエラーは変えない) @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn mixer_get_line_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [mixer, addr, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "mixerGetLineInfoA";
    // 実機は開いたハンドルでなくても装置の番号 (0 から装置数-1) をそのまま受け付ける
    // (mxsweep プローブ — 番号のある装置は番号で NOERROR)。sake の装置は 0 だけ。
    if !opened(win, mixer) && mixer != 0 {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    let [size, destination, source, id] = read_words::<4>(win, env, addr)?.ok_or(unsupported(API, "読めない MIXERLINEA"))?;
    if size != LINE_LEN {
        return Err(unsupported(API, "測っていない大きさの MIXERLINEA"));
    }
    let found = match flags {
        BY_DESTINATION => MIXER_LINES.iter().find(|line| !is_source(line) && line.words[DESTINATION_AT] == destination),
        BY_SOURCE => {
            if !MIXER_LINES.iter().any(|line| !is_source(line) && line.words[DESTINATION_AT] == destination) {
                return Err(unsupported(API, "無い行き先の源"));
            }
            MIXER_LINES.iter().find(|line| is_source(line) && line.words[DESTINATION_AT] == destination && line.words[SOURCE_AT] == source)
        }
        BY_LINE_ID => MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id),
        _ => return Err(unsupported(API, "測っていない MIXER_GETLINEINFOF の引き方")),
    };
    let Some(line) = found else { return Ok(Reply::Return(MIXERR_INVALLINE)) };
    if !write_parts(win, env, addr, &line.parts())? {
        return Err(unsupported(API, "書けない MIXERLINEA"));
    }
    if !is_source(line) {
        win.set_last_error(env, at.thread, WinError::INVALID_PARAMETER)?;
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 前: なし
/// - 拒む: 開いていない HMIXER、全て (MIXER_GETLINECONTROLSF_ALL) 以外の引き方、読めないか大きさの違う MIXERLINECONTROLSA、無い線、線のコントロールの数と違う数、148 でない MIXERCONTROLA の大きさ、書けない入れ物は `Unsupported`
/// - 後: 線の全てのコントロールの MIXERCONTROLA を並べて書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn mixer_get_line_controls_a(win: &mut Windows, env: &mut Env<'_>, _: At, [mixer, addr, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "mixerGetLineControlsA";
    if !opened(win, mixer) {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    if flags != 0 {
        return Err(unsupported(API, "MIXER_GETLINECONTROLSF_ONEBYID・ONEBYTYPE の引き方"));
    }
    let [size, id, _, count, control_size, array] = read_words::<6>(win, env, addr)?.ok_or(unsupported(API, "読めない MIXERLINECONTROLSA"))?;
    if size != LIST_LEN || control_size != CONTROL_LEN {
        return Err(unsupported(API, "測っていない大きさの MIXERLINECONTROLSA か MIXERCONTROLA"));
    }
    let line = MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id).ok_or(unsupported(API, "無い線のコントロール"))?;
    if usize::try_from(count).ok() != Some(line.controls.len()) {
        return Err(unsupported(API, "線のコントロールの数と違う cControls"));
    }
    for (index, control) in (0u32..).zip(line.controls) {
        let at = index.checked_mul(CONTROL_LEN).and_then(|offset| array.checked_add(offset)).ok_or(unsupported(API, "書けない MIXERCONTROLA"))?;
        if !write_parts(win, env, at, &control.parts())? {
            return Err(unsupported(API, "書けない MIXERCONTROLA"));
        }
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// MIXERCONTROLDETAILS (値を一つ、1 チャンネル) を読み、コントロールの番号と値の在りかを返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 開いていない HMIXER、MIXER_GETCONTROLDETAILSF_VALUE 以外の指定、読めないか測っていない形の MIXERCONTROLDETAILS は `Unsupported`
/// - 後: (dwControlID, paDetails)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
fn details(win: &Windows, env: &mut Env<'_>, api: &'static str, mixer: u32, addr: u32, flags: u32) -> Result<(u32, u32), End> {
    let _ = mixer;
    if flags != 0 {
        return Err(unsupported(api, "MIXER_GETCONTROLDETAILSF_LISTTEXT・MIXER_OBJECTF の指定"));
    }
    let [size, id, channels, multiple, value_size, values] = read_words::<6>(win, env, addr)?.ok_or(unsupported(api, "読めない MIXERCONTROLDETAILS"))?;
    if size != DETAILS_LEN || channels != 1 || multiple != 0 || value_size != VALUE_LEN {
        return Err(unsupported(api, "測っていない形の MIXERCONTROLDETAILS"));
    }
    Ok((id, values))
}

/// # 契約
/// - 前: なし
/// - 拒む: `details` が拒む形と、書けない値の入れ物は `Unsupported`
/// - 後: コントロールがあればその今の値を書いて MMSYSERR_NOERROR、無ければ MIXERR_INVALCONTROL。最後のエラーは変えない @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn mixer_get_control_details_a(win: &mut Windows, env: &mut Env<'_>, _: At, [mixer, addr, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "mixerGetControlDetailsA";
    if !opened(win, mixer) {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    let (id, values) = details(win, env, API, mixer, addr, flags)?;
    let Some(control) = control(id) else { return Ok(Reply::Return(MIXERR_INVALCONTROL)) };
    if !write_word(win, env, values, win.winmm.mixers.value(control))? {
        return Err(unsupported(API, "書けない MIXERCONTROLDETAILS の値"));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 前: なし
/// - 拒む: `details` が拒む形、無いか音量でないコントロール、読めない値は `Unsupported`
/// - 後: 値が Bounds の範囲なら覚えて MMSYSERR_NOERROR (最後のエラーは変えない)。範囲の外なら覚えずに MMSYSERR_NOERROR と最後のエラー ERROR_TOO_MANY_POSTS @test(sake::mixer mixer::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn mixer_set_control_details(win: &mut Windows, env: &mut Env<'_>, at: At, [mixer, addr, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "mixerSetControlDetails";
    if !opened(win, mixer) {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    let (id, values) = details(win, env, API, mixer, addr, flags)?;
    let control = control(id).filter(|control| control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME).ok_or(unsupported(API, "無いか音量でないコントロールの値を変える"))?;
    let [value] = read_words::<1>(win, env, values)?.ok_or(unsupported(API, "読めない MIXERCONTROLDETAILS の値"))?;
    if !(control.bounds[MINIMUM_AT]..=control.bounds[MAXIMUM_AT]).contains(&value) {
        win.set_last_error(env, at.thread, WinError::TOO_MANY_POSTS)?;
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    win.winmm.mixers.values.insert(id, value);
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
