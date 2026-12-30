//! winmm のミキサー (`mixerGetNumDevs`・`mixerOpen`・`mixerClose`・`mixerGetDevCapsA`・`mixerGetLineInfoA`・
//! `mixerGetLineControlsA`・`mixerGetControlDetailsA`・`mixerSetControlDetails`)。
//!
//! 仮想の音の装置は CI の Windows の仮想の音声装置 (Scream) と同じ一つのミキサーを見せる。能力・線・コントロールと
//! コントロールの初めの値は、Windows 実機で測った表 (build/mixer.rs が guest/mixer.golden から作る `mixer_table.rs`)
//! だけから引く。線とコントロールの名前は 0 まで書き、その後ろのバイトは書かない (Windows 実機と同じ)。MIXERCAPSA の
//! szPname の 0 の後ろは、Windows 実機では winmm の内側の入れ物の残り (ポインタのような値、実行ごとに変わる) が入る。
//! sake は 0 を書く。
//!
//! 変えられるのは音量のコントロールの値だけで、どの線の音量もプロセスに一つの音の大きさと同じもの。
//! 開き直しても残る (guest/mixer.golden の keep)。

use sake_num::Table;
use sake_save::Save;
use sake_winapi::args::{DataLength, DeviceNumber, Flags, Mixer};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::portable::{HandleOut, MixerLineAt, SizeT};
use sake_ordered::BTreeMap;

pub use self::setting::{Adjusting, SetControlDetails};
pub use self::controls::{mixer_get_control_details_a, mixer_get_line_controls_a, mixer_set_control_details};
use self::table::{DESTINATION_AT, LINE_ID_AT, MIXER_LINES, SOURCE_AT, caps_bytes, is_source};

mod controls;
mod layout;
#[cfg(kani)]
mod proofs;
mod setting;
mod table;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// ミキサーの関数の、扱わない使い方。
    MixerCase {
        ControlCountMismatch = "線のコントロールの数と違う cControls",
        ControlsOneById = "MIXER_GETLINECONTROLSF_ONEBYID の引き方",
        ListTextOrObjectFlags = "MIXER_GETCONTROLDETAILSF_LISTTEXT・測っていない MIXER_OBJECTF の指定",
        MissingDestinationSource = "無い行き先の源",
        MissingLineControl = "無い線のコントロール",
        MixerNotice = "値の変わったことをウィンドウへ知らせるミキサーの、値の変更",
        MixerHandlesExhausted = "HMIXER の値を使い切る",
        MixerWithoutDevice = "音の装置の無い機械のミキサー",
        NotifyOrObjectFlags = "通知や 測っていない MIXER_OBJECTF の指定",
        NullMixerOut = "NULL の HMIXER の出力先",
        SetMissingOrNonVolume = "無いか音量でないコントロールの値を変える",
        UnmeasuredControlDetailsForm = "測っていない形の MIXERCONTROLDETAILS",
        UnmeasuredControlsSize = "測っていない大きさの MIXERLINECONTROLSA か MIXERCONTROLA",
        UnmeasuredLineInfoQuery = "測っていない MIXER_GETLINEINFOF の引き方",
        UnmeasuredMixerCapsSize = "測っていない大きさの MIXERCAPSA",
        UnmeasuredMixerLineSize = "測っていない大きさの MIXERLINEA",
        UnopenedMixer = "開いていないミキサーのハンドルか装置の番号",
        UnreadableControlDetails = "読めない MIXERCONTROLDETAILS",
        UnreadableControlDetailsValue = "読めない MIXERCONTROLDETAILS の値",
        UnreadableLineControls = "読めない MIXERLINECONTROLSA",
        UnreadableMixerLine = "読めない MIXERLINEA",
        UnwritableControlDetails = "書けない MIXERCONTROLDETAILS の値",
        UnwritableMixerCaps = "書けない MIXERCAPSA",
        UnwritableMixerControl = "書けない MIXERCONTROLA",
        UnwritableMixerLine = "書けない MIXERLINEA",
        UnwritableMixerOut = "書けない HMIXER の出力先",
    }
}

/// ミキサーの関数の借りる状態。
pub struct Mixing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// ミキサーの状態。
    pub mixers: &'a mut Mixers,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
    /// プロセスの音の大きさの、左右の大きい方。
    pub loudest: u16,
}

impl Mixing<'_> {
    /// 仮想の音の装置が無ければ拒む。
    fn speakers(&self) -> Result<(), Halt> {
        if self.speakers { Ok(()) } else { Err(refused(MixerCase::MixerWithoutDevice)) }
    }

    /// 開いている HMIXER でなければ拒む。
    fn opened(&self, mixer: u32) -> Result<(), Halt> {
        if self.mixers.open.contains_key(&mixer) { Ok(()) } else { Err(refused(MixerCase::UnopenedMixer)) }
    }

    /// `addr` の語を読む。読めなければ `case` で拒む。
    fn words<const N: usize>(&mut self, addr: u32, case: MixerCase) -> Result<[u32; N], Halt> {
        self.guest.words(Va::new(addr)).map_err(|_| refused(case))
    }

    /// `base` からの位置ごとに部分を書く。書けなければ `case` で拒む。
    fn write_parts(&mut self, base: u32, parts: &[(u32, Vec<u8>)], case: MixerCase) -> Result<(), Halt> {
        for (offset, data) in parts {
            let at = Table { base, stride: 1 }.at(*offset).ok_or(refused(case))?;
            self.guest.write(Va::new(at), data).map_err(|_| refused(case))?;
        }
        Ok(())
    }
}

/// 扱わない使い方で止める。
fn refused(case: MixerCase) -> Halt {
    Halt::Refused(case.into())
}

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
const CONTROL_LEN: u32 = 148;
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
    /// - 後: 知らせるウィンドウのある HMIXER が一つでもあれば真 @test(prop_only_a_window_mixer_notifies) @test(sake::guests mixer::the_default_host_matches_windows)
    #[must_use]
    pub fn notifies(&self) -> bool {
        self.open.values().any(|window| *window != 0)
    }
}

/// mixerGetNumDevs。
///
/// # 契約
/// - 拒む: 音の装置の無い機械
/// - 後: 1 (仮想の装置のミキサー一つ)。プロセスで初めての呼び出しだけが最後のエラーを 0 にする @test(prop_the_first_count_and_open_clear_the_error) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_num_devs(view: Mixing<'_>, (): ()) -> Result<Answer, Halt> {
    view.speakers()?;
    if view.mixers.counted {
        return Ok(Answer::new(1));
    }
    view.mixers.counted = true;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// mixerOpen の知らせる相手のウィンドウ (知らせないなら 0)。
///
/// # 契約
/// - 拒む: 渡す値があるか、ウィンドウの他の相手か、知らせないのに相手があるか、相手が 32 ビットに収まらなければ `None`
/// - 後: 旗 0 は 0、CALLBACK_WINDOW は `callback` @kani(mixer_open_window)
const fn notified(callback: u64, instance: u64, flags: u32) -> Option<u32> {
    match (flags, instance) {
        (0, 0) if callback == 0 => Some(0),
        (CALLBACK_WINDOW, 0) => match callback.to_le_bytes() {
            [first, second, third, fourth, 0, 0, 0, 0] => Some(u32::from_le_bytes([first, second, third, fourth])),
            _ => None,
        },
        _ => None,
    }
}

/// mixerOpen。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、CALLBACK_WINDOW でない通知や MIXER_OBJECTF の指定、NULL か書けない出力先、HMIXER の値を使い切る
/// - 後: 装置の番号が 0 でなければ MMSYSERR_BADDEVICEID (最後のエラーは変えない)。0 なら新しい HMIXER を書いて MMSYSERR_NOERROR。プロセスで初めての成功だけが最後のエラーを 0 にする @test(prop_the_first_count_and_open_clear_the_error) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_open(mut view: Mixing<'_>, (out, id, callback, instance, flags): (HandleOut, DeviceNumber, SizeT, SizeT, Flags)) -> Result<Answer, Halt> {
    view.speakers()?;
    let window = notified(callback.0, instance.0, flags.0).ok_or(refused(MixerCase::NotifyOrObjectFlags))?;
    if id.0 != 0 {
        return Ok(Answer::new(MMSYSERR_BADDEVICEID));
    }
    if out.at().get() == 0 {
        return Err(refused(MixerCase::NullMixerOut));
    }
    let handle = if view.mixers.next == 0 { FIRST_MIXER } else { view.mixers.next };
    let next = handle.checked_add(MIXER_STEP).ok_or(refused(MixerCase::MixerHandlesExhausted))?;
    view.guest.write(out.at(), &out.encoded(handle)).map_err(|_| refused(MixerCase::UnwritableMixerOut))?;
    view.mixers.next = next;
    view.mixers.open.insert(handle, window);
    if view.mixers.opened {
        return Ok(Answer::new(MMSYSERR_NOERROR));
    }
    view.mixers.opened = true;
    Ok(Answer::fail(WinError::SUCCESS, MMSYSERR_NOERROR))
}

/// mixerClose。
///
/// # 契約
/// - 後: 開いている HMIXER なら閉じて MMSYSERR_NOERROR、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(prop_only_a_window_mixer_notifies) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn mixer_close(view: Mixing<'_>, (mixer,): (Mixer,)) -> Result<Answer, Halt> {
    let closed = view.mixers.open.remove(&mixer.0).is_some();
    Ok(Answer::new(if closed { MMSYSERR_NOERROR } else { MMSYSERR_INVALHANDLE }))
}

/// mixerGetDevCapsA。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、0 でも開いている HMIXER でもない番号、48 と 4 以外の大きさ、書けない入れ物
/// - 後: MIXERCAPSA の初めの「大きさ」バイトを書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(prop_caps_are_cut_to_the_asked_size) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_dev_caps_a(mut view: Mixing<'_>, (id, caps, size): (SizeT, Va, DataLength)) -> Result<Answer, Halt> {
    view.speakers()?;
    if id.0 != 0 {
        view.opened(u32::try_from(id.0).map_err(|_| refused(MixerCase::UnopenedMixer))?)?;
    }
    if size.0 != CAPS_LEN && size.0 != CAPS_SHORT {
        return Err(refused(MixerCase::UnmeasuredMixerCapsSize));
    }
    let mut data = caps_bytes();
    data.truncate(sake_num::host_len(size.0));
    view.write_parts(caps.get(), &[(0, data)], MixerCase::UnwritableMixerCaps)?;
    Ok(Answer::new(MMSYSERR_NOERROR))
}

/// mixerGetLineInfoA。
///
/// # 契約
/// - 拒む: 開いていない HMIXER、読めないか大きさが幅の MIXERLINEA (32 ビットで 168、x64 で 172) と違う MIXERLINEA、無い行き先の源、測っていない引き方、書けない入れ物
/// - 後: 引き方 (行き先・源・線の番号) で表の線を探し、あればその MIXERLINEA を書いて MMSYSERR_NOERROR (行き先の線なら最後のエラーを ERROR_INVALID_PARAMETER にする)、無ければ MIXERR_INVALLINE (最後のエラーは変えない) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_line_info_a(mut view: Mixing<'_>, (mixer, addr, flags): (Mixer, MixerLineAt, Flags)) -> Result<Answer, Halt> {
    view.opened(mixer.0)?;
    let width = addr.width();
    let addr = addr.at();
    let [size, destination, source, id] = view.words::<4>(addr.get(), MixerCase::UnreadableMixerLine)?;
    if size != layout::sizes(width).line {
        return Err(refused(MixerCase::UnmeasuredMixerLineSize));
    }
    let found = match flags.0 {
        BY_DESTINATION => MIXER_LINES.iter().find(|line| !is_source(line) && line.words[DESTINATION_AT] == destination),
        BY_SOURCE => {
            if !MIXER_LINES.iter().any(|line| !is_source(line) && line.words[DESTINATION_AT] == destination) {
                return Err(refused(MixerCase::MissingDestinationSource));
            }
            MIXER_LINES.iter().find(|line| is_source(line) && line.words[DESTINATION_AT] == destination && line.words[SOURCE_AT] == source)
        }
        BY_LINE_ID => MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id),
        _ => return Err(refused(MixerCase::UnmeasuredLineInfoQuery)),
    };
    let Some(line) = found else { return Ok(Answer::new(MIXERR_INVALLINE)) };
    view.write_parts(addr.get(), &line.parts(width), MixerCase::UnwritableMixerLine)?;
    if is_source(line) {
        return Ok(Answer::new(MMSYSERR_NOERROR));
    }
    Ok(Answer::fail(WinError::INVALID_PARAMETER, MMSYSERR_NOERROR))
}
