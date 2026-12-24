//! マウスのボタンの左右: SwapMouseButton。
//!
//! Windows 実機 (guest/swapbutton.golden、808): 入れ替えていない機械で SwapMouseButton(FALSE) は前の状態 0 (入れ替えて
//! いない) を返し、最後のエラーを変えず、プロセスで一度だけの GetSystemMetrics の準備も済ませない。sake のホストは左右を
//! 入れ替えない機械で、TRUE (左右を入れ替える) は測っていないので断る。断るので、入れ替えた状態は生じない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::Bool32;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;

/// マウスのボタンの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "SwapMouseButton", typed swap_mouse_button, crate::win::api::FirstUse::CALLED),
];

/// SwapMouseButton の引数 `swap` の答え (前に入れ替えていたか)。
///
/// # 契約
/// - 拒む: FALSE でなければ (左右を入れ替える。測っていない) `None`
/// - 後: FALSE なら前の状態の 0 (入れ替えていない) @kani(user_swap_mouse_button) @test(sake::guests swapbutton::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (0 と比べるだけ)
#[must_use]
pub const fn swapped_before(swap: u32) -> Option<u32> {
    if swap == 0 { Some(0) } else { None }
}

/// # 契約
/// - 拒む: FALSE でなければ `End`
/// - 後: 前に入れ替えていたか (0)。最後のエラーは変えない @test(sake::guests swapbutton::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Bool32,)) -> Result<Reply, End>)]
fn swap_mouse_button(_ctx: &mut Ctx<'_, '_, User>, (swap,): (Bool32,)) -> Result<Reply, End> {
    swapped_before(swap.0).map(Reply::Return).ok_or(unsupported("SwapMouseButton", User32Case::SwapButtons))
}
