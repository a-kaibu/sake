//! xinput1_3 の関数の表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Bool32, Flags, Index, Reserved, ValueType};
use crate::win::ctx::Ctx;
use crate::win::xinput1_4::Xinput;
use crate::win::xinput1_4::pads::{self, Reports, Strokes, Version};

/// 実装している xinput1_3 の関数。
pub static APIS: [Api; 8] = [
    api!(Xinput1_3, "XInputGetState", typed about_pad),
    api!(Xinput1_3, "XInputSetState", typed about_pad),
    api!(Xinput1_3, "XInputGetCapabilities", typed get_capabilities),
    api!(Xinput1_3, "XInputEnable", typed enable),
    api!(Xinput1_3, "XInputGetBatteryInformation", typed get_battery_information),
    api!(Xinput1_3, "XInputGetKeystroke", typed get_keystroke),
    api!(Xinput1_3, "XInputGetStateEx", typed about_pad),
    api!(Xinput1_3, "XInputGetDSoundAudioDeviceGuids", typed get_dsound_audio_device_guids),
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
    pads::ask(ctx, Version::V1_3, user.0, given.get() != 0)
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
    pads::capabilities(ctx, Version::V1_3, user.0, flags.0, out)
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
    ctx.dll_mut().v1_3 = Reports::of(enable.0);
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
    pads::battery(ctx, Version::V1_3, user.0, out)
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
    pads::keystroke(ctx, Version::V1_3, Strokes::Numbered, user.0, out)
}

/// XInputGetDSoundAudioDeviceGuids — コントローラ `user` のヘッドセットの DirectSound の装置を尋ねる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`。入れ物に書けなければ access violation
/// - 後: [`pads::sound_devices`] の答え @test(sake::guests xinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Xinput>, (Index, Va, Va)) -> Result<Reply, End>)]
fn get_dsound_audio_device_guids(ctx: &mut Ctx<'_, '_, Xinput>, (user, render, capture): (Index, Va, Va)) -> Result<Reply, End> {
    pads::sound_devices(ctx, Version::V1_3, user.0, render, capture)
}
