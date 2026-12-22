//! つないだコントローラが無いときの XInput の決まり。
//!
//! 全て Windows 実機 (guest/xinput.golden・guest/xinputoff.golden) で測った:
//! - 番号 0 から 3 は ERROR_DEVICE_NOT_CONNECTED で、最後のエラーを 0 にする。`XInputEnable(FALSE)` で止めた版は最後のエラーを
//!   変えない (音の装置を尋ねる関数だけは、止めていても 0 にする)。
//! - 4 以上の番号、NULL の入れ物、知らない旗は ERROR_BAD_ARGUMENTS で、最後のエラーを変えない。
//! - キーの列は番号 0xFF (どのコントローラでも) が ERROR_EMPTY。1.3 の番号 0 から 3 は、毎回 0 を返して番号だけを書く。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Xinput;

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

/// 版ごとの、コントローラの知らせを止めているか (`XInputEnable`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::win) enum Reports {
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
    ///
    /// 篩型で絞らない: BOOL はどの値でも (0 と比べるだけ)
    #[flux_rs::spec(fn(u32) -> Reports)]
    pub(in crate::win) const fn of(enable: u32) -> Reports {
        if enable == 0 { Reports::Off } else { Reports::On }
    }
}

/// 一つの呼び出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answer {
    /// 関数の値。
    value: u32,
    /// 最後のエラーを 0 にするか (他は変えない)。
    clears: bool,
}

/// 番号 `user` の、つないでいないコントローラの答え。`valid` は他の引数が正しいか。
///
/// # 契約
/// - 後: 他の引数が正しく番号が 4 より小さければ ERROR_DEVICE_NOT_CONNECTED で、知らせているときだけ最後のエラーを 0 にする。他は ERROR_BAD_ARGUMENTS で変えない @kani(xinput_absent_answers) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, Reports) -> Answer)]
const fn absent(user: u32, valid: bool, reports: Reports) -> Answer {
    if valid && user < PADS { Answer { value: NOT_CONNECTED, clears: matches!(reports, Reports::On) } } else { Answer { value: BAD_ARGUMENTS, clears: false } }
}

/// `XInputGetKeystroke` の版による違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Strokes {
    /// 1.4: つないでいない番号は他の関数と同じ。
    Refused,
    /// 1.3: つないでいない番号でも 0 を返し、番号だけを書く。
    Numbered,
}

/// キーの列の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stroke {
    /// 関数の答え。
    answer: Answer,
    /// XINPUT_KEYSTROKE の UserIndex に書く番号。
    user: Option<u8>,
}

/// 番号 `user` の、つないでいないコントローラのキーの列。`valid` は入れ物が NULL でないか。
///
/// # 契約
/// - 後: 入れ物が NULL なら ERROR_BAD_ARGUMENTS。0xFF は ERROR_EMPTY。1.3 の 0 から 3 は 0 と番号。他は [`absent`]。最後のエラーを 0 にするのは知らせているときだけ @kani(xinput_absent_strokes) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Strokes, u32, bool, Reports) -> Stroke)]
const fn stroke(version: Strokes, user: u32, valid: bool, reports: Reports) -> Stroke {
    let plain = absent(user, valid, reports);
    let clears = matches!(reports, Reports::On);
    if !valid {
        return Stroke { answer: plain, user: None };
    }
    if user == ANY_PAD {
        return Stroke { answer: Answer { value: EMPTY, clears }, user: None };
    }
    let [low, ..] = user.to_le_bytes();
    match version {
        Strokes::Numbered if user < PADS => Stroke { answer: Answer { value: SUCCESS, clears }, user: Some(low) },
        Strokes::Numbered | Strokes::Refused => Stroke { answer: plain, user: None },
    }
}

/// 状態を持つ版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Version {
    /// xinput1_3.dll。
    V1_3,
    /// xinput1_4.dll。
    V1_4,
    /// xinput9_1_0.dll (`XInputEnable` が無く、いつも知らせる)。
    V9_1_0,
}

/// 版 `version` が知らせているか。
///
/// # 契約
/// - 後: その版の `XInputEnable` の最後の指定。9.1.0 はいつも知らせる @test(sake::guests xinputoff::the_default_host_matches_windows)
const fn reports(xinput: &Xinput, version: Version) -> Reports {
    match version {
        Version::V1_3 => xinput.v1_3,
        Version::V1_4 => xinput.v1_4,
        Version::V9_1_0 => Reports::On,
    }
}

/// 答え `answer` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 頼まれていれば最後のエラーを 0 にして、値を返す @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Answer) -> Result<Reply, End>)]
fn reply(ctx: &mut Ctx<'_, '_, Xinput>, answer: Answer) -> Result<Reply, End> {
    if answer.clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer.value))
}

/// 番号 `user` の状態を尋ねるか変える関数の答え。`valid` は他の引数が正しいか。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`absent`] の答え。入れ物には書かない @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Version, u32, bool) -> Result<Reply, End>)]
pub(in crate::win) fn ask(ctx: &mut Ctx<'_, '_, Xinput>, version: Version, user: u32, valid: bool) -> Result<Reply, End> {
    let answer = absent(user, valid, reports(ctx.dll(), version));
    reply(ctx, answer)
}

/// `XInputGetCapabilities` の答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 旗が 0 か XINPUT_FLAG_GAMEPAD で入れ物が NULL でなければ正しい引数の [`ask`]。入れ物には書かない @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Version, u32, u32, Va) -> Result<Reply, End>)]
pub(in crate::win) fn capabilities(ctx: &mut Ctx<'_, '_, Xinput>, version: Version, user: u32, flags: u32, out: Va) -> Result<Reply, End> {
    ask(ctx, version, user, flags <= GAMEPAD && out.get() != 0)
}

/// `XInputGetBatteryInformation` の答え (装置の種類は見ない)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: つないでいない正しい番号なら入れ物の二つのバイト (種類と残り) を 0 にする。答えは [`ask`] @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物に書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Version, u32, Va) -> Result<Reply, End>)]
pub(in crate::win) fn battery(ctx: &mut Ctx<'_, '_, Xinput>, version: Version, user: u32, out: Va) -> Result<Reply, End> {
    let answer = absent(user, out.get() != 0, reports(ctx.dll(), version));
    if answer.value == NOT_CONNECTED
        && let Err(raised) = ctx.write_or_raise(out, &[0, 0])?
    {
        return Ok(raised);
    }
    reply(ctx, answer)
}

/// `XInputGetKeystroke` の答え (予約の引数は見ない)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: [`stroke`] の答えで、番号があれば入れ物の UserIndex に書く @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物に書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Version, Strokes, u32, Va) -> Result<Reply, End>)]
pub(in crate::win) fn keystroke(ctx: &mut Ctx<'_, '_, Xinput>, version: Version, strokes: Strokes, user: u32, out: Va) -> Result<Reply, End> {
    let got = stroke(strokes, user, out.get() != 0, reports(ctx.dll(), version));
    if let Some(number) = got.user
        && let Err(raised) = ctx.write_or_raise(out.wrapping_add(STROKE_USER_AT), &[number])?
    {
        return Ok(raised);
    }
    reply(ctx, got.answer)
}

/// `XInputGetDSoundAudioDeviceGuids` の答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: 二つの入れ物のどちらかが NULL なら ERROR_BAD_ARGUMENTS。9.1.0 は二つの GUID を 0 にし (番号に関わらず)、1.3 は書かない。答えは [`headset`] @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物に書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, Version, u32, Va, Va) -> Result<Reply, End>)]
pub(in crate::win) fn sound_devices(ctx: &mut Ctx<'_, '_, Xinput>, version: Version, user: u32, render: Va, capture: Va) -> Result<Reply, End> {
    const GUID_LEN: usize = 16;
    let valid = render.get() != 0 && capture.get() != 0;
    if valid && version == Version::V9_1_0 {
        for out in [render, capture] {
            if let Err(raised) = ctx.write_or_raise(out, &[0; GUID_LEN])? {
                return Ok(raised);
            }
        }
    }
    headset(ctx, user, valid)
}

/// ヘッドセットの音の装置を尋ねる関数の答え。`valid` は他の引数が正しいか。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`absent`] の答え。`XInputEnable(FALSE)` で止めていても最後のエラーを 0 にする @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, u32, bool) -> Result<Reply, End>)]
pub(in crate::win) fn headset(ctx: &mut Ctx<'_, '_, Xinput>, user: u32, valid: bool) -> Result<Reply, End> {
    reply(ctx, absent(user, valid, Reports::On))
}
