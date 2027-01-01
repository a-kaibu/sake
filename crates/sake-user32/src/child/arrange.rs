//! ゲストのクラスの子の SetWindowPos: 兄弟の並びの替え、見せること、隠すこと、同じ置き場所への移動。
//!
//! Windows 実機: guest/ownedtool.golden (並びの端)、guest/stdctl.golden (兄弟の後ろ、SWP_SHOWWINDOW、同じ置き場所)、
//! guest/wiznext.ja-golden (SWP_NOACTIVATE の無い並べ替えの WM_CHILDACTIVATE、見えるフォームの中で見せること、他の子に覆われた子を隠すこと)。

use sake_user32_core::template::Styles;
use sake_user32_core::offscreen::resized;
use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::super::{Family, Hwnd, Role};
pub(crate) use sake_user32_core::order::Arrangement;
use sake_user32_core::order::{self, apart, covers, move_to, there};
use super::shift::WM_CHILDACTIVATE;
use crate::menu::set::Reframe;
use super::{Spot, spot};

/// WS_CLIPCHILDREN。
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// 隠れた親の中の、位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗 (SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE)。
const UNMOVED: u32 = 0x0008 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 隠れた親の中の子の、枠だけを変え直す SetWindowPos (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) の
/// 列の形 (guest/exedge.golden)。
const REFRAME: Reframe = Reframe { requested: 0x37, after: 0, calc: 0x183F, placed: 0x3F, cleared: false };
/// [`REFRAME`] の SWP_NOACTIVATE の無い形。WM_NCCALCSIZE の後に WM_CHILDACTIVATE が来る。
const REFRAME_ACTIVATING: Reframe = Reframe { requested: 0x27, after: 0, calc: 0x182F, placed: 0x2F, cleared: false };

/// SWP_NOZORDER。
const SWP_NOZORDER: u32 = 0x0004;

/// 兄弟の並びの中の行き先。
pub type Slot = order::Slot<Hwnd>;

/// 子 `hwnd` の枠だけを `flags` の形で変え直す段。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: [`REFRAME`] か [`REFRAME_ACTIVATING`] の列。後者は WM_WINDOWPOSCHANGED の前に WM_CHILDACTIVATE を送る @test(sake::guests exedge::the_default_host_matches_windows)
fn reframed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, flags: u32) -> Result<Vec<Step>, End> {
    let activating = flags == REFRAME_ACTIVATING.requested;
    let mut steps = crate::menu::set::frame_steps(ctx, hwnd, if activating { REFRAME_ACTIVATING } else { REFRAME })?;
    if activating {
        let placed = steps.pop();
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_CHILDACTIVATE, wparam: 0, lparam: 0 })));
        steps.extend(placed);
    }
    Ok(steps)
}

/// SetWindowPos の引数 `asked` の形 ([`order::arrangement`])。
///
/// # 契約
/// - 拒む: [`order::arrangement`] の拒む形は `None`
/// - 後: 後ろの窓の語はウィンドウのハンドル @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows)
pub(crate) fn arrangement(asked: order::Asked) -> Option<Arrangement<Hwnd>> {
    order::arrangement(asked, Hwnd)
}

/// 並び `siblings` の中の `hwnd` を行き先 `slot` へ動かす段。
///
/// # 契約
/// - 拒む: 並びに無い兄弟か自身の後ろなら `ChildWindowPos`
/// - 後: もう行き先にいれば無し @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests japan::wiznext::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&[Hwnd], Hwnd, Slot) -> Result<Option<Effect>, User32Case>)]
fn reordering(siblings: &[Hwnd], hwnd: Hwnd, slot: Slot) -> Result<Option<Effect>, User32Case> {
    match there(siblings, &hwnd, &slot) {
        None => Err(User32Case::ChildWindowPos),
        Some(true) => Ok(None),
        Some(false) => Ok(Some(Effect::Reorder { hwnd, slot })),
    }
}

/// 見える親 `parent` の子 `hwnd` を出し入れすると、親が描き直すか: 見せるのは、子の所を描かない (WS_CLIPCHILDREN の) 親の中なら描かない。
/// 隠すのは、並びの上の見える兄弟が全て覆っていれば描かず、見える兄弟のどれとも重ならなければ、子のあった所を描く。
///
/// # 契約
/// - 拒む: 子の所も描く親、出し入れの済んだ子、フォーカスを含む子、一部だけ重なる兄弟のある子 (Windows で測っていない) は `None`
/// - 後: 描き直すなら真 @test(sake::guests japan::wiznext::the_japanese_host_matches_windows) @test(sake::guests japan::wizedit::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, bool) -> Option<bool>)]
fn bares(user: &User, hwnd: Hwnd, parent: Hwnd, showing: bool) -> Option<bool> {
    let (window, above) = user.window(hwnd.0).zip(user.window(parent.0))?;
    if above.style & WS_CLIPCHILDREN == 0 || window.visible() == showing {
        return None;
    }
    if showing {
        return Some(false);
    }
    let focus = user.queues.get(&window.thread).and_then(|queue| queue.focus.hwnd());
    if focus == Some(hwnd) || user.windows.descendants(hwnd).into_iter().any(|child| focus == Some(child)) {
        return None;
    }
    let mut before = true;
    let mut bare = true;
    for sibling in &above.children {
        if *sibling == hwnd {
            before = false;
            continue;
        }
        let Some(other) = user.window(sibling.0).filter(|other| other.visible()) else { continue };
        if before && covers(other.window, window.window) {
            return Some(false);
        }
        bare = bare && apart(other.window, window.window);
    }
    bare.then_some(true)
}

/// 兄弟の並び `siblings` (上から) で `hwnd` より上に見える兄弟があるか。
fn under_visible(user: &User, siblings: &[Hwnd], hwnd: Hwnd) -> bool {
    for sibling in siblings {
        if *sibling == hwnd {
            return false;
        }
        if let Some(other) = user.window(sibling.0)
            && other.visible()
        {
            return true;
        }
    }
    false
}

/// 親 `parent` の子 `hwnd` の SetWindowPos。`request` は後ろの窓・x・y・cx・cy・旗。
///
/// # 契約
/// - 拒む: コントロール、子のダイアログの HWND_TOP の他の形、[`arrangement`] の拒む形、並びの変わる見える子の並べ替え、並びの変わる活性化つきの HWND_BOTTOM、並びに無い兄弟の後ろ、見えると印のある子を見せること、見える親の中の [`bares`] の拒む出し入れ、隠れた親の中で隠すこと、負の大きさ (Windows で測っていない) なら `End`。親か並びの中の子が無ければ内部の不変条件の違反
/// - 後: 渡した値の WM_WINDOWPOSCHANGING を送り、SWP_NOACTIVATE の無い並べ替えなら WM_CHILDACTIVATE も送る。もう並びの行き先にいるか同じ置き場所ならそれで終え、他は並びか WS_VISIBLE を替えて (見える親の中で見せるなら、自身と見える子孫の枠と背景も描いて。隠して親が見えるなら、親の更新の領域に足して親へ WM_ERASEBKGND を送って)、親のクライアントの左上からの位置の WM_WINDOWPOSCHANGED を送るか、違う置き場所なら [`super::shift::moving`] を送って TRUE を返す列を始める。最後のエラーは、SWP_NOACTIVATE と SWP_SHOWWINDOW で一番上に見せる形 (隠れた親の中の題名の欄のある子) で題名の欄を測り直すと 0、他は変えない @test(sake::guests childraise::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests ctltwo::the_default_host_matches_windows) @test(sake::guests japan::wiznext::the_japanese_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
/// - 順序: 並びか様式を替えてから WM_WINDOWPOSCHANGED を送る
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
pub(crate) fn arrange(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    let steps = arranged(ctx, hwnd, parent, request)?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// [`arrange`] の送る段。移す形は、移す先を覚えてから WM_WINDOWPOSCHANGING で尋ねる段になる。
///
/// # 契約
/// - 拒む: [`arrangement`] に無い形、ゲストのクラスでないウィンドウ、見える親の中の測っていない形なら `End`
/// - 後: 送る段。隠れた親の中のゲストのクラスの子の、枠だけを変え直す形は [`REFRAME`] の列 @test(sake::guests exedge::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests defer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Vec<Step>, End>)]
pub(crate) fn arranged(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Vec<Step>, End> {
    const API: &str = "SetWindowPos";
    let refuse = |case| unsupported(API, case);
    let [after, x, y, cx, cy, flags] = request;
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("並べ替える子が無い"))?;
    if after == 0 && (flags == REFRAME.requested || flags == REFRAME_ACTIVATING.requested) && user.roles.of(hwnd).guest_class() && !user.windows.shown(parent) {
        return reframed(ctx, hwnd, flags);
    }
    // 子のダイアログは、HWND_TOP への置き直し (プロパティシートのページ、guest/sheetpage.golden) と並べ替え (guest/sheetapply.golden) だけを受ける。
    let Some(asked) = arrangement(order::Asked { after, flags }).filter(|asked| user.roles.of(hwnd).guest_class() || matches!(user.roles.of(hwnd), Role::Dialog(_)) && matches!(asked, Arrangement::PlaceRaised | Arrangement::Raise)) else { return Err(refuse(User32Case::ChildWindowPos)) };
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?;
    let (siblings, client) = (&above.children, above.client());
    let inside = user.windows.shown(parent);
    let given = [x, y, cx, cy].map(u32::cast_signed);
    let Spot { rect, place } = spot(user, hwnd)?;
    let pos = |message, rect, flags| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect, flags }), check: Check::Nothing });
    let mut steps = vec![pos(WM_WINDOWPOSCHANGING, given, flags)];
    let mut done = flags | UNMOVED;
    let mut bare = false;
    let effect = match asked {
        // 見える親の中でも、隠れた子の並びは親が隠れているときと同じに替わる (Windows 実機 guest/childlate.golden)。
        Arrangement::Reorder(_) | Arrangement::Sink if inside && window.visible() => return Err(refuse(User32Case::ChildInShownParent)),
        // 見える親の中でも、上に見える兄弟の無い子を上げる形は画面が替わらない (プロパティシートの適用 guest/sheetapply.golden と、
        // 隠れたページを飛ばして前のページへ戻る形 guest/sheetactive.golden)。
        Arrangement::Raise if inside && window.visible() && under_visible(user, siblings, hwnd) => return Err(refuse(User32Case::ChildInShownParent)),
        Arrangement::Reorder(slot) => reordering(siblings, hwnd, slot).map_err(refuse)?,
        Arrangement::Raise => {
            steps.push(Step::Send(Send::values(hwnd, Words { message: WM_CHILDACTIVATE, wparam: 0, lparam: 0 })));
            reordering(siblings, hwnd, Slot::Top).map_err(refuse)?
        }
        Arrangement::Sink => {
            if !there(siblings, &hwnd, &Slot::Bottom).absent(Absent::NotFound, false) {
                return Err(refuse(User32Case::ChildWindowPos));
            }
            steps.push(Step::Send(Send::values(hwnd, Words { message: WM_CHILDACTIVATE, wparam: 0, lparam: 0 })));
            None
        }
        Arrangement::Reveal if window.visible() && !inside => None,
        Arrangement::Reveal if window.visible() => return Err(refuse(User32Case::ChildWindowPos)),
        Arrangement::Reveal | Arrangement::Conceal if inside => {
            bare = bares(user, hwnd, parent, asked == Arrangement::Reveal).ok_or(refuse(User32Case::ChildInShownParent))?;
            done = flags | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
            Some(if asked == Arrangement::Reveal { Effect::ShowChild(hwnd) } else { Effect::HideChild(hwnd) })
        }
        Arrangement::Reveal => Some(Effect::ShowChild(hwnd)),
        // 活性にせず一番上に見せる: 隠れた親の中の題名の欄のある子と、見える親の中の題名の欄の無い子 (guest/childraise.golden)。
        Arrangement::RaiseReveal => {
            let captioned = super::nonclient::captioned_child(Styles { style: window.style, ex_style: window.ex_style });
            match (reordering(siblings, hwnd, Slot::Top).map_err(refuse)?, window.visible()) {
                // もう一番上で見える印のある子は、尋ねるだけで終わる。
                (None, true) => None,
                (reorder, false) if !inside && captioned => {
                    // 並びの変わらない形は SWP_NOZORDER が足される。
                    if reorder.is_none() {
                        done |= SWP_NOZORDER;
                    }
                    steps.extend(reorder.map(Step::Effect));
                    Some(Effect::ShowChild(hwnd))
                }
                (Some(reorder), false) if inside && !captioned && above.style & WS_CLIPCHILDREN == 0 => {
                    steps.push(Step::Effect(reorder));
                    done = flags | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
                    bare = true;
                    Some(Effect::ShowChild(hwnd))
                }
                _ => return Err(refuse(User32Case::ChildInShownParent)),
            }
        }
        Arrangement::Conceal => return Err(refuse(User32Case::ChildWindowPos)),
        // 見える親の中で、見える子を活性にして置く形は測っていない。隠れた子ダイアログはプロパティシートのページの切り替えで置く (guest/sheettabs.golden)。
        Arrangement::PlaceRaised if inside && window.visible() || !matches!(user.roles.of(hwnd), Role::Dialog(_)) => return Err(refuse(User32Case::ChildInShownParent)),
        Arrangement::PlaceRaised => {
            let target = super::placed((client.left, client.top), [x, y, cx, cy]).map_err(refuse)?;
            steps = super::shift::moving(ctx, hwnd, given, flags, target);
            None
        }
        Arrangement::Place | Arrangement::Size => {
            let target = if asked == Arrangement::Size {
                resized(rect, sake_geom::Size { width: cx.cast_signed(), height: cy.cast_signed() })
            } else {
                super::placed((client.left, client.top), [x, y, cx, cy]).map_err(refuse)?
            };
            steps = super::shift::moving(ctx, hwnd, given, flags, target);
            None
        }
    };
    if let Some(effect) = effect {
        steps.push(Step::Effect(effect));
        if inside && asked == Arrangement::Reveal {
            steps.extend(super::super::group::paint_steps(ctx.dll(), hwnd));
        }
        if bare {
            steps.extend([Step::Effect(Effect::Uncover { hwnd: parent, rect }), super::erase(parent)]);
        }
        steps.push(pos(WM_WINDOWPOSCHANGED, place, done));
        if asked == Arrangement::RaiseReveal && !inside {
            steps.extend(super::nonclient::remeasure_steps(ctx.dll(), hwnd, done));
            steps.push(Step::Succeed);
        }
    }
    Ok(steps)
}

/// 子 `hwnd` を兄弟の並びの行き先 `slot` へ動かす。
///
/// # 契約
/// - 拒む: 子でないか、親が無ければ内部の不変条件の違反
/// - 後: 他の兄弟の順はそのままで、`hwnd` だけが行き先に移る @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, Hwnd, Slot) -> Result<(), End>)]
pub(crate) fn place(user: &mut User, hwnd: Hwnd, slot: Slot) -> Result<(), End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("並べ替える子が無い"));
    };
    move_to(&mut user.windows.get_mut(parent).ok_or(state("子の親が無い"))?.children, hwnd, &slot);
    Ok(())
}
