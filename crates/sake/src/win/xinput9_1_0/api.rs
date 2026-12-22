//! xinput9_1_0 の関数の表。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::xinput1_4::Xinput;
use crate::win::xinput1_4::pads::{self, Version};

/// 実装している xinput9_1_0 の関数。
pub static APIS: [Api; 3] = [
    api!(Xinput9_1_0, "XInputGetState", get_state),
    api!(Xinput9_1_0, "XInputSetState", set_state),
    api!(Xinput9_1_0, "XInputGetCapabilities", get_capabilities),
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
    pads::ask(ctx, Version::V9_1_0, user, state.get() != 0)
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
    pads::ask(ctx, Version::V9_1_0, user, vibration.get() != 0)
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
    pads::capabilities(ctx, Version::V9_1_0, user, flags, out)
}
