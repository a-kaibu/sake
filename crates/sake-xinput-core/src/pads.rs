//! つないだコントローラが無いときの XInput の決まり。
//!
//! 全て Windows 実機 (guest/xinput.golden・guest/xinputoff.golden) で測った:
//! - 番号 0 から 3 は ERROR_DEVICE_NOT_CONNECTED で、最後のエラーを 0 にする。`XInputEnable(FALSE)` で止めた版は最後のエラーを
//!   変えない (音の装置を尋ねる関数だけは、止めていても 0 にする)。
//! - 4 以上の番号、NULL の入れ物、知らない旗は ERROR_BAD_ARGUMENTS で、最後のエラーを変えない。
//! - キーの列は番号 0xFF (どのコントローラでも) が ERROR_EMPTY。1.3 の番号 0 から 3 は、毎回 0 を返して番号だけを書く。

use sake_save::Save;
use sake_winapi::args::{Bool32, Flags, Index, Reserved, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// コントローラの数 (番号は 0 から 3)。
const PADS: u32 = 4;
/// どのコントローラでもの番号 (XUSER_INDEX_ANY)。
const ANY_PAD: u32 = 0xFF;
/// XINPUT_FLAG_GAMEPAD。
const GAMEPAD: u32 = 1;
/// ERROR_SUCCESS・ERROR_BAD_ARGUMENTS・ERROR_DEVICE_NOT_CONNECTED・ERROR_EMPTY (関数の値)。
const SUCCESS: u32 = 0;
const BAD_ARGUMENTS: u32 = 160;
const NOT_CONNECTED: u32 = 1167;
const EMPTY: u32 = 4306;
/// XINPUT_KEYSTROKE の UserIndex の位置。
const STROKE_USER_AT: u32 = 6;
/// GUID のバイト数。
const GUID_LEN: usize = 16;

/// 版ごとの、コントローラの知らせを止めているか (`XInputEnable`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
enum Reports {
    /// 知らせる。
    #[default]
    On,
    /// 止めている。
    Off,
}

impl Reports {
    /// `XInputEnable` の引数。
    ///
    /// # 契約
    /// - 後: 0 は止め、他は知らせる (guest/xinputoff.golden の on.two) @kani(xinput_absent_answers) @test(sake::guests xinputoff::the_default_host_matches_windows)
    const fn of(enable: u32) -> Reports {
        if enable == 0 { Reports::Off } else { Reports::On }
    }
}

/// 版ごとの知らせの指定。
#[derive(Debug, Default, Save)]
pub struct Switches {
    /// xinput1_3.dll の `XInputEnable`。
    v1_3: Reports,
    /// xinput1_4.dll の `XInputEnable`。
    v1_4: Reports,
}

/// 状態を持つ版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// xinput1_3.dll。
    V1_3,
    /// xinput1_4.dll。
    V1_4,
    /// xinput9_1_0.dll (`XInputEnable` が無く、いつも知らせる)。
    V9_1_0,
}

/// XInput の関数の借りる状態。
pub struct Pads<'a> {
    /// 版ごとの知らせの指定。
    pub switches: &'a mut Switches,
    /// 呼ばれた版。
    pub version: Version,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Pads<'_> {
    /// 呼ばれた版が知らせているか。
    ///
    /// # 契約
    /// - 後: その版の `XInputEnable` の最後の指定。9.1.0 はいつも知らせる @test(prop_every_call_follows_the_rules) @test(sake::guests xinputoff::the_default_host_matches_windows)
    const fn reports(&self) -> Reports {
        match self.version {
            Version::V1_3 => self.switches.v1_3,
            Version::V1_4 => self.switches.v1_4,
            Version::V9_1_0 => Reports::On,
        }
    }
}

/// 一つの呼び出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Verdict {
    /// 関数の値。
    value: u32,
    /// 最後のエラーを 0 にするか (他は変えない)。
    clears: bool,
}

impl Verdict {
    /// 関数の答え。
    const fn answer(self) -> Answer {
        if self.clears { Answer::fail(WinError::SUCCESS, self.value) } else { Answer::new(self.value) }
    }
}

/// 番号 `user` の、つないでいないコントローラの答え。`valid` は他の引数が正しいか。
///
/// # 契約
/// - 後: 他の引数が正しく番号が 4 より小さければ ERROR_DEVICE_NOT_CONNECTED で、知らせているときだけ最後のエラーを 0 にする。他は ERROR_BAD_ARGUMENTS で変えない @kani(xinput_absent_answers) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
const fn absent(user: u32, valid: bool, reports: Reports) -> Verdict {
    if valid && user < PADS { Verdict { value: NOT_CONNECTED, clears: matches!(reports, Reports::On) } } else { Verdict { value: BAD_ARGUMENTS, clears: false } }
}

/// `XInputGetKeystroke` の版による違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strokes {
    /// 1.4: つないでいない番号は他の関数と同じ。
    Refused,
    /// 1.3: つないでいない番号でも 0 を返し、番号だけを書く。
    Numbered,
}

/// キーの列の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stroke {
    /// 関数の答え。
    verdict: Verdict,
    /// XINPUT_KEYSTROKE の UserIndex に書く番号。
    user: Option<u8>,
}

/// 番号 `user` の、つないでいないコントローラのキーの列。`valid` は入れ物が NULL でないか。
///
/// # 契約
/// - 後: 入れ物が NULL なら ERROR_BAD_ARGUMENTS。0xFF は ERROR_EMPTY。1.3 の 0 から 3 は 0 と番号。他は [`absent`]。最後のエラーを 0 にするのは知らせているときだけ @kani(xinput_absent_strokes) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
const fn stroke(version: Strokes, user: u32, valid: bool, reports: Reports) -> Stroke {
    let plain = absent(user, valid, reports);
    let clears = matches!(reports, Reports::On);
    if !valid {
        return Stroke { verdict: plain, user: None };
    }
    if user == ANY_PAD {
        return Stroke { verdict: Verdict { value: EMPTY, clears }, user: None };
    }
    let [low, ..] = user.to_le_bytes();
    match version {
        Strokes::Numbered if user < PADS => Stroke { verdict: Verdict { value: SUCCESS, clears }, user: Some(low) },
        Strokes::Numbered | Strokes::Refused => Stroke { verdict: plain, user: None },
    }
}

/// XInputGetState・XInputSetState・序数 100 — コントローラ `user` の状態を尋ねるか振動させる。`given` は状態か振動の強さの番地。
///
/// # 契約
/// - 後: つないでいないコントローラの答え ([`absent`])。`given` の中身は読みも書きもしない @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn about_pad(pads: Pads<'_>, (user, given): (Index, Va)) -> Result<Answer, Halt> {
    Ok(absent(user.0, given.get() != 0, pads.reports()).answer())
}

/// XInputGetCapabilities — コントローラ `user` の持つものを尋ねる。
///
/// # 契約
/// - 後: 旗が 0 か XINPUT_FLAG_GAMEPAD で入れ物が NULL でなければ正しい引数の [`absent`]。入れ物には書かない @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_capabilities(pads: Pads<'_>, (user, flags, out): (Index, Flags, Va)) -> Result<Answer, Halt> {
    Ok(absent(user.0, flags.0 <= GAMEPAD && out.get() != 0, pads.reports()).answer())
}

/// XInputEnable — この版の知らせを止めるか戻す。
///
/// # 契約
/// - 後: 0 なら止め、他は知らせる。最後のエラーは変えない @test(prop_every_call_follows_the_rules) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn enable(pads: Pads<'_>, (enable,): (Bool32,)) -> Result<Answer, Halt> {
    let reports = Reports::of(enable.0);
    match pads.version {
        Version::V1_3 => pads.switches.v1_3 = reports,
        Version::V1_4 => pads.switches.v1_4 = reports,
        Version::V9_1_0 => {}
    }
    Ok(Answer::new(SUCCESS))
}

/// XInputGetBatteryInformation — コントローラ `user` の電池を尋ねる (装置の種類は見ない)。
///
/// # 契約
/// - 後: つないでいない正しい番号なら入れ物の二つのバイト (種類と残り) を 0 にする @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows)
///
/// # Errors
///
/// 入れ物に書けなければ [`Halt::Fault`]。
pub fn get_battery_information(mut pads: Pads<'_>, (user, _device, out): (Index, ValueType, Va)) -> Result<Answer, Halt> {
    let verdict = absent(user.0, out.get() != 0, pads.reports());
    if verdict.value == NOT_CONNECTED {
        pads.guest.write(out, &[0, 0])?;
    }
    Ok(verdict.answer())
}

/// XInputGetKeystroke — コントローラ `user` のキーの列から一つ取る (予約の引数は見ない)。
///
/// # 契約
/// - 後: [`stroke`] の答えで、番号があれば入れ物の UserIndex に書く。1.3 は番号だけを書く版 @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// # Errors
///
/// 入れ物に書けなければ [`Halt::Fault`]。
pub fn get_keystroke(mut pads: Pads<'_>, (user, _reserved, out): (Index, Reserved, Va)) -> Result<Answer, Halt> {
    let strokes = match pads.version {
        Version::V1_3 => Strokes::Numbered,
        Version::V1_4 | Version::V9_1_0 => Strokes::Refused,
    };
    let got = stroke(strokes, user.0, out.get() != 0, pads.reports());
    if let Some(number) = got.user {
        pads.guest.write(out.wrapping_add(STROKE_USER_AT), &[number])?;
    }
    Ok(got.verdict.answer())
}

/// XInputGetDSoundAudioDeviceGuids — コントローラ `user` のヘッドセットの DirectSound の装置を尋ねる。
///
/// # 契約
/// - 後: 二つの入れ物のどちらかが NULL なら ERROR_BAD_ARGUMENTS。9.1.0 は二つの GUID を 0 にし (番号に関わらず)、1.3 は書かない。`XInputEnable(FALSE)` で止めていても最後のエラーを 0 にする @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// # Errors
///
/// 入れ物に書けなければ [`Halt::Fault`]。
pub fn get_dsound_audio_device_guids(mut pads: Pads<'_>, (user, render, capture): (Index, Va, Va)) -> Result<Answer, Halt> {
    let valid = render.get() != 0 && capture.get() != 0;
    if valid && pads.version == Version::V9_1_0 {
        for out in [render, capture] {
            pads.guest.write(out, &[0; GUID_LEN])?;
        }
    }
    Ok(absent(user.0, valid, Reports::On).answer())
}

/// XInputGetAudioDeviceIds — コントローラ `user` のヘッドセットの音の端点の名前を尋ねる。
///
/// # 契約
/// - 後: 二つの長さのどちらかが NULL なら ERROR_BAD_ARGUMENTS (名前の入れ物は NULL でもよい)。止めていても最後のエラーを 0 にする。入れ物にも長さにも書かない @test(prop_every_call_follows_the_rules) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_audio_device_ids(_pads: Pads<'_>, (user, _render, render_count, _capture, capture_count): (Index, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    Ok(absent(user.0, render_count.get() != 0 && capture_count.get() != 0, Reports::On).answer())
}
