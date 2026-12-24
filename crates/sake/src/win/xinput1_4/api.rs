//! xinput1_4 の関数の表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Bool32, Flags, Index, Reserved, ValueType};
use crate::win::ctx::Ctx;
use super::Xinput;
use super::pads::{self, Reports, Strokes, Version};

/// 実装している xinput1_4 の関数。
pub static APIS: [Api; 8] = [
    api!(Xinput1_4, "XInputGetState", typed about_pad),
    api!(Xinput1_4, "XInputSetState", typed about_pad),
    api!(Xinput1_4, "XInputGetCapabilities", typed get_capabilities),
    api!(Xinput1_4, "XInputEnable", typed enable),
    api!(Xinput1_4, "XInputGetBatteryInformation", typed get_battery_information),
    api!(Xinput1_4, "XInputGetKeystroke", typed get_keystroke),
    api!(Xinput1_4, "XInputGetStateEx", typed about_pad),
    api!(Xinput1_4, "XInputGetAudioDeviceIds", typed get_audio_device_ids),
];

/// XInputGetState・XInputSetState、序数 100 (案内のボタンも含む状態。Windows の export に名前は無い) — コントローラ `user` の状態を尋ねるか振動させる。`given` は状態か振動の強さの番地。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`pads::ask`] の答え。`given` の中身は読みも書きもしない @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, Va)) -> Result<Reply, End>)]
fn about_pad(ctx: &mut Ctx<'_, '_, Xinput>, (user, given): (Index, Va)) -> Result<Reply, End> {
    pads::ask(ctx, Version::V1_4, user.0, given.get() != 0)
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
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, Flags, Va)) -> Result<Reply, End>)]
fn get_capabilities(ctx: &mut Ctx<'_, '_, Xinput>, (user, flags, out): (Index, Flags, Va)) -> Result<Reply, End> {
    pads::capabilities(ctx, Version::V1_4, user.0, flags.0, out)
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
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Bool32,)) -> Result<Reply, End>)]
fn enable(ctx: &mut Ctx<'_, '_, Xinput>, (enable,): (Bool32,)) -> Result<Reply, End> {
    ctx.dll_mut().v1_4 = Reports::of(enable.0);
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
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, ValueType, Va)) -> Result<Reply, End>)]
fn get_battery_information(ctx: &mut Ctx<'_, '_, Xinput>, (user, _device, out): (Index, ValueType, Va)) -> Result<Reply, End> {
    pads::battery(ctx, Version::V1_4, user.0, out)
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
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, Reserved, Va)) -> Result<Reply, End>)]
fn get_keystroke(ctx: &mut Ctx<'_, '_, Xinput>, (user, _reserved, out): (Index, Reserved, Va)) -> Result<Reply, End> {
    pads::keystroke(ctx, Version::V1_4, Strokes::Refused, user.0, out)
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
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_audio_device_ids(ctx: &mut Ctx<'_, '_, Xinput>, (user, _render, render_count, _capture, capture_count): (Index, Va, Va, Va, Va)) -> Result<Reply, End> {
    pads::headset(ctx, user.0, render_count.get() != 0 && capture_count.get() != 0)
}
