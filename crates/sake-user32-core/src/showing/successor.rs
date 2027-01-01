//! 活性のウィンドウを隠したあとで、活性を受け継ぐウィンドウ (guest/showactive.golden)。

use super::{BRING, Desk, Handoff, NO_CLIENT, NO_REDRAW, STILL, raised, told_all};
use crate::restack::{self, Unmeasured};

/// 活性の `target` を隠したあと、順で次の見えるウィンドウを活性にすること。
///
/// # Errors
/// 移す先が無いか、持ち主の無いウィンドウを隠すのに移す先の組の順が変わらないなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(super) fn successor<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Handoff<W>, Unmeasured> {
    if let Some(holder) = owner(target).filter(|holder| desk.visible.contains(holder)) {
        return owned(desk, target, holder, owner);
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

/// 見える持ち主 `holder` を持つ活性の `target` を隠したあと、持ち主を活性にすること: 組は並びを変えずに知らされる (Windows 実機
/// guest/showowned.golden の hide)。
///
/// # Errors
/// 組の順が変わるなら [`Unmeasured`]。
fn owned<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, holder: W, owner: &impl Fn(W) -> Option<W>) -> Result<Handoff<W>, Unmeasured> {
    let members = restack::group(desk.order, holder, owner)?;
    if raised(desk.order, &members) != desk.order {
        return Err(Unmeasured::GroupBehindWindow);
    }
    Ok(Handoff { from: target, to: holder, changing: told_all(desk.order, &members, holder, BRING, STILL), raise: false, paint: Vec::new(), changed: Vec::new() })
}
