//! 活性のウィンドウを隠したあとで、活性を受け継ぐウィンドウ (guest/showactive.golden)。

use super::{BRING, Desk, Handoff, NO_CLIENT, NO_REDRAW, STILL, raised, told_all};
use crate::restack::{self, Unmeasured};

/// 活性の `target` を隠したあと、順で次の見えるウィンドウを活性にすること。
///
/// # Errors
/// 移す先が無いか、持ち主の見える持たれるウィンドウを隠すか、移す先の組の順が変わらないなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(super) fn successor<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Handoff<W>, Unmeasured> {
    if owner(target).is_some_and(|owner| desk.visible.contains(&owner)) {
        return Err(Unmeasured::GroupBehindWindow);
    }
    // 順で `target` の後ろから、尽きれば先頭から探す。
    let mut ahead = None;
    let mut behind = None;
    let mut passed = false;
    for window in desk.order {
        if *window == target {
            passed = true;
        } else if desk.visible.contains(window) && owner(*window).is_none() {
            let slot = if passed { &mut behind } else { &mut ahead };
            if slot.is_none() {
                *slot = Some(*window);
            }
        }
    }
    if !passed {
        return Err(Unmeasured::Unlisted);
    }
    let next = match behind {
        Some(next) => next,
        None => ahead.ok_or(Unmeasured::Unlisted)?,
    };
    let members = restack::group(desk.order, next, owner)?;
    let order = raised(desk.order, &members);
    if order == desk.order {
        return Err(Unmeasured::GroupBehindWindow);
    }
    Ok(Handoff {
        from: target,
        to: next,
        changing: told_all(&order, &members, next, BRING, STILL),
        raise: true,
        paint: vec![next],
        changed: told_all(&order, &members, next, BRING | NO_CLIENT, STILL | NO_CLIENT | NO_REDRAW),
    })
}
