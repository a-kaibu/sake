//! 隠れた最上位のウィンドウの重なりの順を、SetWindowPos (位置と大きさを替えない形) で替える決まり。
//!
//! 全て Windows 実機 (guest/zorder.golden) で測った。前面にいるのは他のアプリで、見えるウィンドウは無い。
//! - 他のアプリのウィンドウより下へ沈めたウィンドウ (`sunk`) を覚える。HWND_BOTTOM は持ち主の組ごと並びの終わりへ沈め、
//!   あるウィンドウの後ろへ置くと、そのウィンドウと同じ側になる。動かなければ WM_WINDOWPOSCHANGED を送らない。
//! - HWND_TOP は他のアプリのウィンドウを越えない。組の持たれるウィンドウが持ち主のすぐ上に無ければ、そこへ下ろすだけ。
//! - 既定の IME のウィンドウは、活性にしたウィンドウ (持ち主を HWND_TOP で動かすと持ち主) のすぐ上にいる。それが組にあれば、
//!   組の一番前のウィンドウから見た後ろの窓は IME のウィンドウ (ゲストの窓ではない) になる。

#[cfg(test)]
mod tests;

/// 行き先。`W` はウィンドウの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<W> {
    /// HWND_TOP。
    Top,
    /// HWND_BOTTOM。
    Bottom,
    /// ウィンドウのすぐ下。
    Under(W),
}

/// WINDOWPOS の後ろの窓。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After<W> {
    /// 自分のウィンドウ。
    Window(W),
    /// HWND_BOTTOM。
    Bottom,
    /// ゲストの窓でないもの (他のアプリか IME のウィンドウ)。
    Foreign,
}

/// 重なりの今の様子。
#[derive(Clone, Copy, Debug)]
pub struct Desk<'a, W> {
    /// 最上位のウィンドウの順 (前から)。
    pub order: &'a [W],
    /// 他のアプリのウィンドウより下にいるもの。
    pub sunk: &'a [W],
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    pub ime_host: Option<W>,
    /// 既定の IME のウィンドウの持ち主 (スレッドで最初の最上位のウィンドウ)。
    pub ime_owner: Option<W>,
}

/// 一回の SetWindowPos がすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan<W> {
    /// 後の順。
    pub order: Vec<W>,
    /// 後の沈んだもの。
    pub sunk: Vec<W>,
    /// 後の IME のウィンドウの下のウィンドウ。
    pub ime_host: Option<W>,
    /// WM_WINDOWPOSCHANGING を送るウィンドウ (送る順) と後ろの窓。
    pub changing: Vec<(W, After<W>)>,
    /// WM_WINDOWPOSCHANGED を送るウィンドウ (送る順) と後ろの窓。
    pub changed: Vec<(W, After<W>)>,
}

/// 測っていない組み合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 持ち主の組のあるウィンドウを、あるウィンドウの後ろへ動かす。
    GroupBehindWindow,
    /// 持ち主の持ち主がある組。
    DeepGroup,
    /// 並びに無いウィンドウ。
    Unlisted,
}

/// `order` の `window` の前のウィンドウ。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
fn before<W: Copy + PartialEq>(order: &[W], window: W) -> Option<W> {
    let mut previous = None;
    for other in order {
        if *other == window {
            return previous;
        }
        previous = Some(*other);
    }
    None
}

/// `member` を抜いて `below` のすぐ上へ差した並び。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
fn moved_above<W: Copy + PartialEq>(order: &[W], member: W, below: W) -> Result<Vec<W>, Unmeasured> {
    let mut moved = Vec::new();
    for other in order {
        if *other == below {
            moved.push(member);
        }
        if *other != member {
            moved.push(*other);
        }
    }
    if moved.len() == order.len() { Ok(moved) } else { Err(Unmeasured::Unlisted) }
}

/// `target` と一緒に動く組 (前から。持たれるウィンドウが持ち主より前)。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
pub(crate) fn group<W: Copy + PartialEq>(order: &[W], target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Vec<W>, Unmeasured> {
    let eldest = match owner(target) {
        Some(first) if owner(first).is_some() => return Err(Unmeasured::DeepGroup),
        Some(first) => first,
        None => target,
    };
    let owned: Vec<W> = order.iter().copied().filter(|other| owner(*other) == Some(eldest)).collect();
    if owned.iter().any(|one| order.iter().any(|other| owner(*other) == Some(*one))) {
        return Err(Unmeasured::DeepGroup);
    }
    let mut members = owned;
    members.push(eldest);
    Ok(members)
}

/// `target` を `place` へ動かすことの全て。`owner` は持ち主を返す。
///
/// # Errors
/// 測っていない組み合わせなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
pub fn plan<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, place: Place<W>, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    if !desk.order.contains(&target) {
        return Err(Unmeasured::Unlisted);
    }
    let members = group(desk.order, target, &owner)?;
    let eldest = members.last().copied().ok_or(Unmeasured::Unlisted)?;
    let mut order = desk.order.to_vec();
    let mut sunk = desk.sunk.to_vec();
    let mut ime_host = desk.ime_host;
    // 変わって WM_WINDOWPOSCHANGED を受けるウィンドウ。
    let changed: Vec<W> = match place {
        Place::Top => {
            if desk.ime_owner == Some(target) {
                ime_host = Some(target);
            }
            let mut moved = Vec::new();
            let mut below = eldest;
            // 持ち主から組の前へ順に、すぐ下のもののすぐ上に無ければそこへ下ろす。
            let mut rest = members.len().saturating_sub(1);
            while rest > 0 {
                rest = rest.saturating_sub(1);
                let Some(member) = members.get(rest).copied() else { return Err(Unmeasured::Unlisted) };
                if before(&order, below) != Some(member) {
                    order = moved_above(&order, member, below)?;
                    moved.push(member);
                }
                below = member;
            }
            moved
        }
        Place::Bottom => {
            let already = order.last() == Some(&target) && sunk.contains(&target);
            order.retain(|other| !members.contains(other));
            order.extend_from_slice(&members);
            sunk.retain(|other| !members.contains(other));
            sunk.extend_from_slice(&members);
            if already { Vec::new() } else { members.clone() }
        }
        Place::Under(above) => {
            if members.len() != 1 {
                return Err(Unmeasured::GroupBehindWindow);
            }
            let still = before(&order, target) == Some(above) && sunk.contains(&target) == sunk.contains(&above);
            order.retain(|other| *other != target);
            let at = order.iter().position(|other| *other == above).ok_or(Unmeasured::Unlisted)?;
            order.insert(at.saturating_add(1), target);
            sunk.retain(|other| *other != target);
            if desk.sunk.contains(&above) {
                sunk.push(target);
            }
            if still { Vec::new() } else { vec![target] }
        }
    };
    // 組のものは新しい順の前から知らせる。
    let told: Vec<W> = order.iter().copied().filter(|window| members.contains(window)).collect();
    let hosted = ime_host.is_some_and(|host| members.contains(&host));
    let after = |window: W| {
        let front = told.first() == Some(&window);
        let previous = match before(&order, window) {
            Some(previous) => After::Window(previous),
            None => After::Foreign,
        };
        match place {
            _ if front && hosted => After::Foreign,
            Place::Bottom if front && window == target => After::Bottom,
            Place::Under(above) if front && window == target => After::Window(above),
            Place::Top | Place::Bottom | Place::Under(_) => previous,
        }
    };
    let changing = told.iter().map(|window| (*window, after(*window))).collect();
    let changed = told.iter().filter(|window| changed.contains(window)).map(|window| (*window, after(*window))).collect();
    Ok(Plan { order, sunk, ime_host, changing, changed })
}
