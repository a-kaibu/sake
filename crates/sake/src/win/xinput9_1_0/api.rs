//! xinput9_1_0 の関数の表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Flags, Index};
use crate::win::ctx::Ctx;
use crate::win::xinput1_4::Xinput;
use crate::win::xinput1_4::pads::{self, Version};

/// 実装している xinput9_1_0 の関数。
pub static APIS: [Api; 4] = [
    api!(Xinput9_1_0, "XInputGetState", typed about_pad),
    api!(Xinput9_1_0, "XInputSetState", typed about_pad),
    api!(Xinput9_1_0, "XInputGetCapabilities", typed get_capabilities),
    api!(Xinput9_1_0, "XInputGetDSoundAudioDeviceGuids", typed get_dsound_audio_device_guids),
];

/// XInputGetState・XInputSetState — コントローラ `user` の状態を尋ねるか振動させる。`given` は状態か振動の強さの番地。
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
    pads::ask(ctx, Version::V9_1_0, user.0, given.get() != 0)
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
    pads::capabilities(ctx, Version::V9_1_0, user.0, flags.0, out)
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
    pads::sound_devices(ctx, Version::V9_1_0, user.0, render, capture)
}
