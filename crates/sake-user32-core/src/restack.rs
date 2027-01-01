//! 隠れた最上位のウィンドウの重なりの順を、SetWindowPos (位置と大きさを替えない形) で替える決まり。
//!
//! 全て Windows 実機 (guest/zorder.golden) で測った。前面にいるのは他のアプリで、見えるウィンドウは無い。
//! - 他のアプリのウィンドウより下へ沈めたウィンドウ (`sunk`) を覚える。HWND_BOTTOM は持ち主の組ごと並びの終わりへ沈め、
//!   あるウィンドウの後ろへ置くと、そのウィンドウと同じ側になる。動かなければ WM_WINDOWPOSCHANGED を送らない。
//! - HWND_TOP は他のアプリのウィンドウを越えない。組の持たれるウィンドウが持ち主のすぐ上に無ければ、そこへ下ろすだけ。
//! - 既定の IME のウィンドウは、活性にしたウィンドウ (持ち主を HWND_TOP で動かすと持ち主) のすぐ上にいる。それが組にあれば、
//!   組の一番前のウィンドウから見た後ろの窓は IME のウィンドウ (ゲストの窓ではない) になる。

mod lineage;
#[cfg(test)]
mod tests;

pub(crate) use lineage::lineage;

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

/// `order` のうち `members` に無いもの (順は替えない)。
pub(crate) fn without<W: Copy + PartialEq>(order: &[W], members: &[W]) -> Vec<W> {
    let mut rest = Vec::new();
    for window in order {
        if !members.contains(window) {
            rest.push(*window);
        }
    }
    rest
}

/// `order` のうち `members` にあるもの (順は替えない)。
fn within<W: Copy + PartialEq>(order: &[W], members: &[W]) -> Vec<W> {
    let mut found = Vec::new();
    for window in order {
        if members.contains(window) {
            found.push(*window);
        }
    }
    found
}

/// `member` を抜いて `below` のすぐ上へ差した並び。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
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

/// `order` の `above` のすぐ下へ `member` を差した並び。
pub(crate) fn under<W: Copy + PartialEq>(order: &[W], member: W, above: W) -> Result<Vec<W>, Unmeasured> {
    let mut moved = Vec::new();
    for other in order {
        moved.push(*other);
        if *other == above {
            moved.push(member);
        }
    }
    if moved.len() == order.len() { Err(Unmeasured::Unlisted) } else { Ok(moved) }
}

/// `target` と一緒に動く組 (前から。持たれるウィンドウが持ち主より前)。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(crate) fn group<W: Copy + PartialEq>(order: &[W], target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Vec<W>, Unmeasured> {
    let eldest = match owner(target) {
        Some(first) if owner(first).is_some() => return Err(Unmeasured::DeepGroup),
        Some(first) => first,
        None => target,
    };
    let mut members = Vec::new();
    for other in order {
        if owner(*other) == Some(eldest) {
            members.push(*other);
        }
    }
    // 持たれるウィンドウを持つものがあれば、持ち主の持ち主がある組。
    for other in order {
        if let Some(holder) = owner(*other)
            && members.contains(&holder)
        {
            return Err(Unmeasured::DeepGroup);
        }
    }
    members.push(eldest);
    Ok(members)
}

/// 見せる・隠すで `target` と一緒に知らせる組: 持ち主を辿った一番上のウィンドウと、それを辿る全て (持ち主の持ち主があるものも含む)。
/// `order` の順のままで、一番上の持ち主が終わり (Windows 実機 guest/showchain.golden)。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(crate) fn tree<W: Copy + PartialEq>(order: &[W], target: W, owner: &impl Fn(W) -> Option<W>) -> Vec<W> {
    // 持ち主の鎖は並びより長くならない。
    let root = |from: W| {
        let mut at = from;
        for _ in order {
            if let Some(holder) = owner(at) {
                at = holder;
            }
        }
        at
    };
    let eldest = root(target);
    let mut members = Vec::new();
    for other in order {
        if *other != eldest && root(*other) == eldest {
            members.push(*other);
        }
    }
    members.push(eldest);
    members
}

/// 組 `members` を持ち主 `eldest` の上へ集める。持ち主から組の前へ順に、すぐ下のもののすぐ上に無ければそこへ下ろし、下ろしたものを返す。
fn lift<W: Copy + PartialEq>(order: &mut Vec<W>, members: &[W], eldest: W) -> Result<Vec<W>, Unmeasured> {
    let mut moved = Vec::new();
    let mut below = eldest;
    let mut rest = members.len().saturating_sub(1);
    while rest > 0 {
        rest = rest.saturating_sub(1);
        let Some(member) = members.get(rest).copied() else { return Err(Unmeasured::Unlisted) };
        if before(order, below) != Some(member) {
            *order = moved_above(order, member, below)?;
            moved.push(member);
        }
        below = member;
    }
    Ok(moved)
}

/// 組 `members` を並びの終わりへ沈め、動いたものを返す。
fn sink<W: Copy + PartialEq>(order: &mut Vec<W>, sunk: &mut Vec<W>, members: &[W], target: W) -> Vec<W> {
    let already = order.last() == Some(&target) && sunk.contains(&target);
    *order = without(order, members);
    order.extend_from_slice(members);
    *sunk = without(sunk, members);
    sunk.extend_from_slice(members);
    if already { Vec::new() } else { members.to_vec() }
}

/// 並びの前に出た呼び出しのウィンドウの後ろの窓。行き先があればそのもので、HWND_TOP は並びの前のウィンドウ `previous`。
const fn own_behind<W: Copy>(place: Place<W>, previous: After<W>) -> After<W> {
    match place {
        Place::Top => previous,
        Place::Bottom => After::Bottom,
        Place::Under(above) => After::Window(above),
    }
}

/// 知らせる内容を決める、後の様子。
#[derive(Clone, Copy)]
struct Telling<'a, W> {
    order: &'a [W],
    members: &'a [W],
    changed: &'a [W],
    ime_host: Option<W>,
    target: W,
    place: Place<W>,
}

/// 知らせるウィンドウと後ろの窓の並び。
type Tellings<W> = Vec<(W, After<W>)>;

/// WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED を送るウィンドウと後ろの窓。組のものは新しい順の前から知らせる。
fn tell<W: Copy + PartialEq>(told: Telling<'_, W>) -> (Tellings<W>, Tellings<W>) {
    let listed = within(told.order, told.members);
    let hosted = match told.ime_host {
        Some(host) => told.members.contains(&host),
        None => false,
    };
    let mut changing = Vec::new();
    let mut changed = Vec::new();
    for window in &listed {
        let front = listed.first() == Some(window);
        let previous = match before(told.order, *window) {
            Some(previous) => After::Window(previous),
            None => After::Foreign,
        };
        let after = if front && hosted {
            After::Foreign
        } else if front && *window == told.target {
            own_behind(told.place, previous)
        } else {
            previous
        };
        changing.push((*window, after));
        if told.changed.contains(window) {
            changed.push((*window, after));
        }
    }
    (changing, changed)
}

/// `target` を `place` へ動かすことの全て。`owner` は持ち主を返す。
///
/// # Errors
/// 測っていない組み合わせなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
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
    let changed = match place {
        Place::Top => {
            if desk.ime_owner == Some(target) {
                ime_host = Some(target);
            }
            lift(&mut order, &members, eldest)?
        }
        Place::Bottom => sink(&mut order, &mut sunk, &members, target),
        Place::Under(above) => {
            if members.len() != 1 {
                return Err(Unmeasured::GroupBehindWindow);
            }
            let still = before(&order, target) == Some(above) && sunk.contains(&target) == sunk.contains(&above);
            order = under(&without(&order, &[target]), target, above)?;
            sunk = without(&sunk, &[target]);
            if desk.sunk.contains(&above) {
                sunk.push(target);
            }
            if still { Vec::new() } else { vec![target] }
        }
    };
    let (changing, changed) = tell(Telling { order: &order, members: &members, changed: &changed, ime_host, target, place });
    Ok(Plan { order, sunk, ime_host, changing, changed })
}
