//! xinput1_4 の関数の表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use super::Xinput;
use super::pads::{self, Reports, Strokes, Version};

/// 実装している xinput1_4 の関数。
pub static APIS: [Api; 8] = [
    api!(Xinput1_4, "XInputGetState", get_state),
    api!(Xinput1_4, "XInputSetState", set_state),
    api!(Xinput1_4, "XInputGetCapabilities", get_capabilities),
    api!(Xinput1_4, "XInputEnable", enable),
    api!(Xinput1_4, "XInputGetBatteryInformation", get_battery_information),
    api!(Xinput1_4, "XInputGetKeystroke", get_keystroke),
    api!(Xinput1_4, "XInputGetStateEx", get_state_ex),
    api!(Xinput1_4, "XInputGetAudioDeviceIds", get_audio_device_ids),
];

/// XInputGetState — コントローラ `user` の状態を尋ねる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`pads::ask`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, Va)) -> Result<Reply, End>)]
fn get_state(ctx: &mut Ctx<'_, '_, Xinput>, (user, state): (u32, Va)) -> Result<Reply, End> {
    pads::ask(ctx, Version::V1_4, user, state.get() != 0)
}

/// XInputSetState — コントローラ `user` を振動させる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`pads::ask`] の答え (振動の強さは読まない) @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, Va)) -> Result<Reply, End>)]
fn set_state(ctx: &mut Ctx<'_, '_, Xinput>, (user, vibration): (u32, Va)) -> Result<Reply, End> {
    pads::ask(ctx, Version::V1_4, user, vibration.get() != 0)
}

/// XInputGetCapabilities — コントローラ `user` の持つものを尋ねる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`pads::capabilities`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_capabilities(ctx: &mut Ctx<'_, '_, Xinput>, (user, flags, out): (u32, u32, Va)) -> Result<Reply, End> {
    pads::capabilities(ctx, Version::V1_4, user, flags, out)
}

/// XInputEnable — この版の知らせを止めるか戻す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 0 なら止め、他は知らせる。最後のエラーは変えない @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32,)) -> Result<Reply, End>)]
fn enable(ctx: &mut Ctx<'_, '_, Xinput>, (enable,): (u32,)) -> Result<Reply, End> {
    ctx.dll_mut().v1_4 = Reports::of(enable);
    Ok(Reply::Return(0))
}

/// XInputGetBatteryInformation — コントローラ `user` の電池を尋ねる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: [`pads::battery`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_battery_information(ctx: &mut Ctx<'_, '_, Xinput>, (user, _device, out): (u32, u32, Va)) -> Result<Reply, End> {
    pads::battery(ctx, Version::V1_4, user, out)
}

/// XInputGetKeystroke — コントローラ `user` のキーの列から一つ取る。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: [`pads::keystroke`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_keystroke(ctx: &mut Ctx<'_, '_, Xinput>, (user, _reserved, out): (u32, u32, Va)) -> Result<Reply, End> {
    pads::keystroke(ctx, Version::V1_4, Strokes::Refused, user, out)
}

/// 序数 100 — 案内のボタンも含む状態を尋ねる (Windows の export に名前は無い)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`pads::ask`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, Va)) -> Result<Reply, End>)]
fn get_state_ex(ctx: &mut Ctx<'_, '_, Xinput>, (user, state): (u32, Va)) -> Result<Reply, End> {
    pads::ask(ctx, Version::V1_4, user, state.get() != 0)
}

/// XInputGetAudioDeviceIds — コントローラ `user` のヘッドセットの音の端点の名前を尋ねる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 二つの長さのどちらかが NULL なら ERROR_BAD_ARGUMENTS (名前の入れ物は NULL でもよい)。他は [`pads::headset`] の答え。入れ物にも長さにも書かない @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (u32, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_audio_device_ids(ctx: &mut Ctx<'_, '_, Xinput>, (user, _render, render_count, _capture, capture_count): (u32, Va, Va, Va, Va)) -> Result<Reply, End> {
    pads::headset(ctx, user, render_count.get() != 0 && capture_count.get() != 0)
}
