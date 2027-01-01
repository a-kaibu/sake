//! TCM_SETCURSEL: 見出しを選ぶ。見えるタブは選びが替われば描き直す。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;

use super::{API, NONE, state_of, Tab};
use crate::cases::User32Case;
use super::super::Holder;
use crate::User;
use crate::seq::{self, Done, Effect, Step};

/// 見出しの数。
pub(super) fn count(tab: &Tab) -> Result<u32, End> {
    u32::try_from(tab.items.len()).map_err(|_| sake::win::state("タブの見出しの数が 32 ビットを超えた"))
}

/// TCM_SETCURSEL: 見出しの数 `count`・今の選び `selected` のタブで `index` を選んだ、(答え, 新しい選び)。
///
/// # 契約
/// - 後: 範囲の中か -1 なら前の選びを答えて `index` を選び、他の範囲の外 (見出しが無いときも) なら -1 で選びはそのまま @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_tab_select)
#[must_use]
pub(crate) const fn select(count: u32, selected: u32, index: u32) -> (u32, u32) {
    if index < count || index == NONE { (selected, index) } else { (NONE, selected) }
}

/// TCM_SETCURSEL の `index`。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないタブなら `End`
/// - 後: [`select`] の答え。見えるタブの選びが替われば描き直しを求めてから答える @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn choose(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32) -> Result<Reply, End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    let (answer, selected) = select(count(tab)?, tab.selected, index);
    let changed = tab.selected != selected;
    tab.selected = selected;
    if !changed || !holder.visible {
        return Ok(Reply::Return(answer));
    }
    // 見えるタブは後の WM_PAINT で描き直す (guest/sheettabs.golden のシートの切り替え)。
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![Step::Effect(Effect::Invalidate(holder.hwnd))], Done::Value(answer))
}

/// TCM_DELETEITEM: `index` 番目の見出しを消して TRUE。見えるタブは描き直しを求める。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないタブと、無い見出し (Windows で測っていない) なら `End`
/// - 後: 見出しを消して、選びは後の見出しなら前へずれる @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn delete(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32) -> Result<Reply, End> {
    state_of(ctx.dll_mut(), holder)?.remove(index).ok_or(unsupported(API, User32Case::TabItemForm))?;
    changed(ctx, holder, TRUE)
}

/// 見出しが替わった後、見えるタブは後の WM_PAINT で描き直すように求めて `answer` を答える。
pub(super) fn changed(ctx: &mut Ctx<'_, '_, User>, holder: Holder, answer: u32) -> Result<Reply, End> {
    if !holder.visible {
        return Ok(Reply::Return(answer));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![Step::Effect(Effect::Invalidate(holder.hwnd))], Done::Value(answer))
}

/// TCM_DELETEITEM。
pub(super) const TCM_DELETEITEM: u32 = 0x1308;

/// TCM_SETCURSEL か TCM_DELETEITEM の `wparam`。
///
/// # 契約
/// - 拒む: [`choose`] と [`delete`] の拒むもの
/// - 後: 番号の選びか削除 @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, holder: Holder, message: u32, wparam: u32) -> Result<Reply, End> {
    if message == TCM_DELETEITEM { delete(ctx, holder, wparam) } else { choose(ctx, holder, wparam) }
}
