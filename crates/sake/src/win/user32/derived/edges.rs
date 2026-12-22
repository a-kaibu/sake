//! 元の手続きが自分で棒を外すときの、枠を変える SetWindowPos の列。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::super::Hwnd;
use super::super::menu::set::{Reframe, frame_steps};
use super::super::seq::{Effect, Step};

/// 様式を `style` に替えてから枠を変える段 (WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 様式を替える段と、三つのメッセージの段 @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Vec<Step>, End>)]
pub(super) fn restyle_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, style: u32) -> Result<Vec<Step>, End> {
    let mut steps = vec![Step::Effect(Effect::Style { hwnd, value: style })];
    steps.extend(frame_steps(ctx, hwnd, Reframe::unordered(0))?);
    Ok(steps)
}
