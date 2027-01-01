//! SW_SHOWNA: 活性にせず、持ち主の組ごと前へ出して見せる。

use super::{Desk, NO_CLIENT, NO_ORDER, NO_REDRAW, Plan, SHOW, STATE_CHANGED, STILL, between, raised, seen_others, told, told_all, under_ime};
use crate::fronting::owned_by;
use crate::restack::{self, Unmeasured};

/// `members` の `block` を先頭にした並び (他の順は替えない)。
fn led<W: Copy + PartialEq>(members: &[W], block: &[W]) -> Vec<W> {
    let mut led = block.to_vec();
    led.extend_from_slice(&restack::without(members, block));
    led
}

/// `target` を SW_SHOWNA で見せる (見えていれば組を前へ出す) ことを `plan` に書く。
///
/// # Errors
/// 測っていない組み合わせなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(super) fn into<W: Copy + PartialEq>(plan: &mut Plan<W>, desk: Desk<'_, W>, target: W, owner: &impl Fn(W) -> Option<W>) -> Result<(), Unmeasured> {
    let shown = desk.visible.contains(&target);
    let active = desk.active == Some(target);
    let mut members = restack::tree(desk.order, target, owner);
    // 見せる隠れた持たれるウィンドウは、同じ持ち主の他のウィンドウより前に出る (guest/showowned.golden の app.show_popup)。
    let holder = owner(target).filter(|holder| !shown && desk.visible.contains(holder));
    // 前に出るのは、自分を持つ全てと、その後ろの自分 (guest/showchain.golden の app.show_popup)。
    let mut block = owned_by(&members, target, owner);
    block.push(target);
    if holder.is_some() {
        members = led(&members, &block);
    }
    let order = raised(desk.order, &members);
    let moved = order != desk.order;
    plan.raise = moved;
    plan.changing = told_all(&order, &members, target, SHOW, STILL);
    // IME のウィンドウは、前へ出る持たれるウィンドウと元の先頭の間に残る。
    if let Some(host) = between(desk.ime_host, &members).filter(|_| holder.is_some()) {
        under_ime(&mut plan.changing, host);
    }
    let others_seen = seen_others(desk, &members, target);
    if active && moved {
        return Err(Unmeasured::GroupBehindWindow);
    }
    if shown {
        if moved {
            if others_seen.saturating_add(1) != members.len() {
                return Err(Unmeasured::GroupBehindWindow);
            }
            plan.paint.clone_from(&members);
            plan.changed = told_all(&order, &members, target, STILL | NO_CLIENT, STILL | NO_CLIENT);
        }
    } else {
        plan.paint.push(target);
        if moved && holder.is_some() {
            // 持ち主の見える組の中で前へ出るときは、前に出たものだけが知らされる。
            plan.changed = told_all(&order, &block, target, SHOW | NO_CLIENT | STATE_CHANGED, STILL | NO_CLIENT);
        } else if moved {
            if others_seen != 0 {
                return Err(Unmeasured::GroupBehindWindow);
            }
            plan.changed = told_all(&order, &members, target, SHOW | NO_CLIENT | STATE_CHANGED, STILL | NO_CLIENT | NO_REDRAW);
        } else {
            plan.changed.push(told(&order, target, SHOW | NO_CLIENT | STATE_CHANGED | NO_ORDER));
        }
    }
    Ok(())
}
