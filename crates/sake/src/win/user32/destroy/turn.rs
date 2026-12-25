//! ウィンドウの破棄の判断: 手続きが戻るたびに、user32 の状態だけを見て変え、次にすることを値で返す。
//!
//! ゲストのメモリ・他の DLL・ホストは知らない。返した [`Turn`] を実行するのは [`super`] だけなので、試験はゲストの手続きの代わりをして、
//! 送るメッセージの間に好きなことができる ([`tests`])。

use crate::win::gdi32::windowed::WindowSurfaces;
use kome::ThreadId;

use super::Life;
use crate::win::user32::clipboard::WM_RENDERALLFORMATS;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::state;
use crate::win::user32::api::{WM_DESTROY, WM_NCDESTROY, WM_UAHDESTROYWINDOW};
use crate::win::user32::atoms::Prop;
use crate::win::user32::clipboard::board::Notice;
use crate::win::user32::seq::{Effect, Step};
use crate::win::user32::{Family, Hwnd, Rect, User, child, family};

/// 一つの DestroyWindow の、手続きが戻るのを待つ間に覚えること。
///
/// 手続きは待つ間に何でもできるので、覚えたウィンドウが戻ったときにも在るとは限らない。
#[derive(Clone, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Destruction {
    /// 壊しているウィンドウ。
    #[save(1)]
    pub hwnd: Hwnd,
    /// `hwnd` を壊し終えるのを待つ、壊しかけの持ち主 (外側が先)。
    #[save(2)]
    pub owners: Vec<Hwnd>,
    /// 待っている段。
    #[save(3)]
    pub stage: Stage,
    /// 壊し終えたときの関数の結果 (DestroyWindow は TRUE、WM_CLOSE の既定の処理は 0)。
    #[save(4)]
    pub done: u32,
}

/// 待っている段。
#[derive(Clone, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Stage {
    /// 0x0090 (WM_UAHDESTROYWINDOW。Windows 実機は WM_DESTROY の前に送る)。
    #[save(1)]
    UahDestroy,
    /// 親への知らせと、隠す列。
    #[save(2)]
    Hidden,
    /// WM_DESTROY を親が先の順に送っている。
    #[save(3)]
    Telling {
        /// 今のウィンドウ。
        #[save(1)]
        at: Hwnd,
        /// `at` とその子孫に送り終えたら次に移る兄弟 (外側が先)。`at` に送る前に決まる。
        #[save(2)]
        after: Vec<Hwnd>,
        /// `at` に送る前か後か。
        #[save(3)]
        told: Told,
    },
    /// 子孫に WM_DESTROY を送り終えた子のフォーカスを、親へ移す列。
    #[save(4)]
    Unfocused,
    /// WM_NCDESTROY を子が先の順に送っている。木から外したウィンドウ (外側が先) で、最後のものの手続きを待っている。
    #[save(5)]
    Freeing(#[save(1)] Vec<Hwnd>),
}

/// WM_DESTROY を送るウィンドウについて、待っていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Told {
    /// フォーカスを親へ移す列。
    #[save(1)]
    Unfocused,
    /// クリップボードの持ち主への WM_RENDERALLFORMATS。
    #[save(2)]
    Rendered,
    /// クリップボードの持ち主でなくなった知らせ。
    #[save(3)]
    Disowned,
    /// WM_DESTROY。
    #[save(4)]
    Destroyed,
}

/// 一度の判断の結果。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Turn {
    /// 忘れたウィンドウのプロパティ (名前のアトムを放す)。
    pub(in crate::win::user32) props: Vec<Prop>,
    /// 続ける前に、最後のエラーを 0 にするか。
    pub(in crate::win::user32) clears_error: bool,
    /// 次にすること。
    pub(in crate::win::user32) next: Next,
}

/// 次にすること。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Next {
    /// `to` へ引数 0 の `message` を送り、戻ったら `then` を続ける。
    Send {
        /// 宛先。
        to: Hwnd,
        /// メッセージ。
        message: u32,
        /// 続き。
        then: Box<Destruction>,
    },
    /// 列を送り終えたら `then` を続ける。
    Sequence {
        /// 列。
        steps: Vec<Step>,
        /// 続き。
        then: Box<Destruction>,
    },
    /// クリップボードの変化を知らせたら `then` を続ける。
    Announce {
        /// 知らせ。
        notice: Notice,
        /// 続き。
        then: Box<Destruction>,
    },
    /// 壊し終えた。値は関数の結果。
    Finished(u32),
}

impl From<Next> for Turn {
    fn from(next: Next) -> Turn {
        Turn { props: Vec::new(), clears_error: false, next }
    }
}

/// `to` へ `message` を送り、戻ったら `stage` を続ける。
fn send(mut it: Box<Destruction>, to: Hwnd, message: u32, stage: Stage) -> Turn {
    it.stage = stage;
    Next::Send { to, message, then: it }.into()
}

/// 列を送り終えたら `stage` を続ける。
fn sequence(mut it: Box<Destruction>, steps: Vec<Step>, stage: Stage) -> Turn {
    it.stage = stage;
    Next::Sequence { steps, then: it }.into()
}

/// 生きたウィンドウ `hwnd` を壊し始める。壊し終えたら `done` を返す。
///
/// # 契約
/// - 後: 子でなければ最後のエラーを 0 にして、WM_UAHDESTROYWINDOW を送る (Windows 実機 guest/createerr.golden・menuicon.golden・showframed.golden: 壊し始めると、WM_UAHDESTROYWINDOW の前に 0 になる) @test(sake::guests createerr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(in crate::win::user32) fn start(user: &User, hwnd: Hwnd, done: u32) -> Turn {
    begin(user, Box::new(Destruction { hwnd, owners: Vec::new(), stage: Stage::UahDestroy, done }))
}

/// [`start`] の、続きの入れ物のある形。
fn begin(user: &User, it: Box<Destruction>) -> Turn {
    let hwnd = it.hwnd;
    Turn { clears_error: clears_error(user, hwnd), ..send(it, hwnd, WM_UAHDESTROYWINDOW, Stage::UahDestroy) }
}

/// 手続きが WM_NCCREATE で断った子 `hwnd` を、WM_NCDESTROY だけを送って壊す。壊し終えたら `done` を返す。
///
/// # 契約
/// - 後: [`free`] @test(sake::guests childwin::the_default_host_matches_windows)
/// - 変える: user
pub(in crate::win::user32) fn abandon(user: &mut User, hwnd: Hwnd, done: u32) -> Turn {
    free(user, Box::new(Destruction { hwnd, owners: Vec::new(), stage: Stage::Unfocused, done }), hwnd, Vec::new())
}

/// `it` の待っていた段が済んだ後の判断。`ours` は、スレッドが呼んだプロセスのものか。
///
/// 待つ間に手続きが壊したウィンドウには、もう何も送らない (Windows 実機 guest/destroynest.golden)。
///
/// # 契約
/// - 拒む: 隠す段の拒むものと、[`start_owned`] の拒むもの
/// - 後: WM_UAHDESTROYWINDOW の後、子は親へ知らせて隠し ([`child::leave_steps`])、他は見えるか活性なら隠す列を始める。隠した後は持ち主にしたウィンドウを壊してから、WM_DESTROY を親が先の順に、WM_NCDESTROY を子が先の順に送る @test(the_turns_follow_the_recursion)
/// - 変える: user
/// - 失敗: 変えうる user — 活性を外した後で止まる
/// - 順序: 隠す → 持ち主にしたウィンドウの破棄 → WM_DESTROY → WM_NCDESTROY → 忘れる @test(the_turns_follow_the_recursion)
pub(in crate::win::user32) fn advance((user, surfaces): (&mut User, &mut WindowSurfaces), mut it: Box<Destruction>, ours: impl Fn(ThreadId) -> bool) -> Result<Turn, End> {
    let hwnd = it.hwnd;
    let family = user.window(hwnd.0).map(|window| window.family);
    match (core::mem::replace(&mut it.stage, Stage::Hidden), family) {
        (Stage::Freeing(path), _) => freed(user, surfaces, it, path),
        (Stage::UahDestroy | Stage::Hidden | Stage::Telling { .. } | Stage::Unfocused, None) => ended(user, it),
        (Stage::UahDestroy, Some(Family::Child { parent, id })) => {
            let steps = child::leave_steps(user, hwnd, parent, id)?;
            Ok(sequence(it, steps, Stage::Hidden))
        }
        (Stage::UahDestroy, Some(Family::Top | Family::Owned { .. })) => {
            let steps = hide_steps(user, hwnd, ours)?;
            if steps.is_empty() { hidden(user, it) } else { Ok(sequence(it, steps, Stage::Hidden)) }
        }
        (Stage::Hidden, Some(_)) => hidden(user, it),
        (Stage::Telling { at, after, told }, Some(_)) => Ok(told_step(user, it, (at, after), told)),
        (Stage::Unfocused, Some(_)) => Ok(free(user, it, hwnd, Vec::new())),
    }
}

/// 隠したウィンドウの破棄を続ける: 持ち主にしたウィンドウがあれば先に壊し (壊し終えるとここへ戻る)、無ければ WM_DESTROY を送り始める。
///
/// # 契約
/// - 拒む: [`start_owned`] の拒むもの
/// - 後: 破棄の途中にし、持ち主にしたウィンドウがあれば [`start_owned`]、無ければ [`tell`] (Windows 実機 guest/ownedwin.golden の owner.first) @test(sake::guests ownedwin::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 破棄の途中にした後で止まる
fn hidden(user: &mut User, it: Box<Destruction>) -> Result<Turn, End> {
    let hwnd = it.hwnd;
    // 外側の破棄がもう木から外したウィンドウは、外したままにする。
    if let Some(window) = user.windows.get_mut(hwnd).filter(|window| window.life != Life::Freeing) {
        window.life = Life::Destroying;
    }
    match family::owned(user, hwnd) {
        Some((owned, more)) => start_owned(user, it, owned, more),
        None => Ok(tell(user, it, hwnd, Vec::new())),
    }
}

/// 壊す持ち主の、持ち主にしたウィンドウ `owned` を壊し始める (Windows 実機 guest/ownedpop.golden の destroy.owner・
/// guest/ownedtool.golden・ownedwin.golden の owner.first: 持ち主を隠した後、WM_DESTROY の前に、持ち主にしたウィンドウを DestroyWindow と
/// 同じ順に壊し終える)。壊し終えたら持ち主の破棄に戻る。
///
/// # 契約
/// - 拒む: 持ち主にしたウィンドウが他にもある (`more`。壊す順を測っていない) か、`owned` が作成か破棄の途中なら `End`
/// - 後: `it` の持ち主に今のウィンドウを積み、`owned` について [`begin`] @test(sake::guests ownedpop::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
fn start_owned(user: &User, mut it: Box<Destruction>, owned: Hwnd, more: bool) -> Result<Turn, End> {
    if more {
        return Err(unsupported(API, User32Case::DestroyManyOwned));
    }
    match user.windows.get(&owned).ok_or(state("持ち主にしたウィンドウが無い"))?.life {
        Life::Alive => {}
        Life::Creating | Life::Destroying | Life::Freeing => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    let owner = core::mem::replace(&mut it.hwnd, owned);
    it.owners.push(owner);
    Ok(begin(user, it))
}

/// 今のウィンドウを壊し終えた。待つ持ち主がいれば、まだ在る最も内側のものの破棄に戻る。
///
/// # 契約
/// - 拒む: [`hidden`] の拒むもの
/// - 後: 在る持ち主が無ければ壊し終える @test(sake::guests ownedwin::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 持ち主の破棄に戻った後で止まる
fn ended(user: &mut User, mut it: Box<Destruction>) -> Result<Turn, End> {
    while let Some(owner) = it.owners.pop() {
        if user.windows.contains_key(&owner) {
            it.hwnd = owner;
            return hidden(user, it);
        }
    }
    Ok(Next::Finished(it.done).into())
}

/// `at` へ WM_DESTROY を送る。フォーカスのある子孫なら先に親へ移し、クリップボードの持ち主なら先に WM_RENDERALLFORMATS を送る。
///
/// # 契約
/// - 後: 上の送るもの (フォーカスは Windows 実機 guest/childnest.golden の destroy.child.focused) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn tell(user: &User, it: Box<Destruction>, at: Hwnd, after: Vec<Hwnd>) -> Turn {
    if at != it.hwnd
        && let Some(parent) = focused_parent(user, at)
    {
        return sequence(it, vec![Step::Focus(parent)], Stage::Telling { at, after, told: Told::Unfocused });
    }
    tell_unfocused(user, it, at, after)
}

/// [`tell`] の、フォーカスを移した後。
fn tell_unfocused(user: &User, it: Box<Destruction>, at: Hwnd, after: Vec<Hwnd>) -> Turn {
    if user.clipboard.owner() == Some(at) {
        return send(it, at, WM_RENDERALLFORMATS, Stage::Telling { at, after, told: Told::Rendered });
    }
    send(it, at, WM_DESTROY, Stage::Telling { at, after, told: Told::Destroyed })
}

/// フォーカスのある子 `hwnd` の親。
fn focused_parent(user: &User, hwnd: Hwnd) -> Option<Hwnd> {
    match user.window(hwnd.0)?.family {
        Family::Child { parent, .. } if child::focused(user, hwnd) => Some(parent),
        Family::Child { .. } | Family::Owned { .. } | Family::Top => None,
    }
}

/// `at` について待っていた `told` が済んだ後。
///
/// # 契約
/// - 後: まだ在れば、WM_DESTROY を送るまで進め、送った後は最初の子、無ければ次の兄弟へ移る。壊れていれば次の兄弟へ移る @test(the_turns_follow_the_recursion)
/// - 変える: user
fn told_step(user: &mut User, mut it: Box<Destruction>, (at, mut after): (Hwnd, Vec<Hwnd>), told: Told) -> Turn {
    let Some(first) = user.windows.get(&at).map(|window| window.children.first().copied()) else { return tell_after(user, it, after) };
    match told {
        Told::Unfocused => tell_unfocused(user, it, at, after),
        Told::Rendered => {
            let notice = if user.clipboard.owner() == Some(at) { user.clipboard.disown() } else { None };
            match notice {
                Some(notice) => {
                    it.stage = Stage::Telling { at, after, told: Told::Disowned };
                    Next::Announce { notice, then: it }.into()
                }
                None => send(it, at, WM_DESTROY, Stage::Telling { at, after, told: Told::Destroyed }),
            }
        }
        Told::Disowned => send(it, at, WM_DESTROY, Stage::Telling { at, after, told: Told::Destroyed }),
        Told::Destroyed => match first {
            Some(child) => {
                after.extend(family::next_sibling(user, child));
                tell(user, it, child, after)
            }
            None => tell_after(user, it, after),
        },
    }
}

/// 今のウィンドウとその子孫に送り終えた。覚えた兄弟のうち、まだ在る最も内側のものへ送る。無ければ、壊すウィンドウのフォーカスを親へ移して
/// WM_NCDESTROY へ移る。
///
/// 兄弟は、前のウィンドウへ送る前に決めたものなので、手続きが並べ替えると、二度届くことも届かないこともある
/// (Windows 実機 guest/destroynest.golden の `t/ad/lower a`)。
///
/// # 契約
/// - 後: 上の順 @test(the_turns_follow_the_recursion) @test(sake::guests destroynest::the_default_host_matches_windows)
/// - 変える: user
fn tell_after(user: &mut User, it: Box<Destruction>, mut after: Vec<Hwnd>) -> Turn {
    while let Some(next) = after.pop() {
        if user.windows.contains_key(&next) {
            after.extend(family::next_sibling(user, next));
            return tell(user, it, next, after);
        }
    }
    let hwnd = it.hwnd;
    match focused_parent(user, hwnd) {
        Some(parent) => sequence(it, vec![Step::Focus(parent)], Stage::Unfocused),
        None => free(user, it, hwnd, Vec::new()),
    }
}

/// `at` を木から外し、子があれば子から先に同じようにして、子を持たないものへ WM_NCDESTROY を送る。`path` は、もう外した祖先。
///
/// # 契約
/// - 後: `at` から最初の子を辿った全てを木から外して `path` に積む @test(the_turns_follow_the_recursion)
/// - 変える: user
fn free(user: &mut User, it: Box<Destruction>, at: Hwnd, mut path: Vec<Hwnd>) -> Turn {
    let mut next = Some(at);
    while let Some(at) = next {
        family::unlink(user, at);
        path.push(at);
        next = user.windows.get_mut(at).and_then(|window| {
            window.life = Life::Freeing;
            window.children.first().copied()
        });
    }
    let leaf = path.last().copied().unwrap_or(at);
    nc_destroy(user, it, leaf, path)
}

/// 子の無い `leaf` へ WM_NCDESTROY を送る。壊すウィンドウ自身で、親へ知らせる子でなければ、最後のエラーを 0 にしてから送る (Windows 実機
/// guest/ovlstatic.golden: WM_DESTROY の手続きが最後のエラーを 1234 にしても、壊すウィンドウの WM_NCDESTROY には 0 で入る)。
///
/// # 契約
/// - 後: 上の送るもの @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests ovlstatic::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
fn nc_destroy(user: &User, it: Box<Destruction>, leaf: Hwnd, path: Vec<Hwnd>) -> Turn {
    let clears_error = leaf == it.hwnd && clears_error(user, leaf);
    Turn { clears_error, ..send(it, leaf, WM_NCDESTROY, Stage::Freeing(path)) }
}

/// `path` の最後のウィンドウの WM_NCDESTROY が戻った。忘れて、残りの兄弟か親へ移る。
///
/// # 契約
/// - 拒む: [`ended`] の拒むもの
/// - 後: 手続きが壊していなければ忘れる。まだ在る最も内側の祖先に子が残っていれば [`free`]、無ければその祖先の WM_NCDESTROY、祖先も無ければ [`ended`] @test(the_turns_follow_the_recursion)
/// - 変える: user
/// - 失敗: 変えうる user — 忘れた後で止まる
fn freed(user: &mut User, surfaces: &mut WindowSurfaces, it: Box<Destruction>, mut path: Vec<Hwnd>) -> Result<Turn, End> {
    let mut props = Vec::new();
    if let Some(gone) = path.pop()
        && let Some(window) = user.forget(surfaces, gone)
    {
        user.clipboard.forget(gone);
        props = window.props;
    }
    let turn = loop {
        let Some(&parent) = path.last() else { break ended(user, it)? };
        match user.windows.get(&parent).map(|window| window.children.first().copied()) {
            Some(Some(child)) => break free(user, it, child, path),
            Some(None) => break nc_destroy(user, it, parent, path),
            None => {
                path.pop();
            }
        }
    };
    Ok(Turn { props, ..turn })
}

/// 拒むときに言う関数。
const API: &str = "DestroyWindow";

/// ウィンドウ `hwnd` の破棄が最後のエラーを 0 にするか (子の破棄は変えない。Windows 実機 guest/childwin.golden の destroy.first)。
///
/// # 契約
/// - 後: 子のウィンドウなら偽、他は真 @test(sake::guests childwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn clears_error(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_none_or(|window| family::listed(window.family))
}

/// 見えるウィンドウ `hwnd` (長方形 `rect`、持ち主があるか `owned`) を隠す段: SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED
/// (Windows 実機の DestroyWindow と SetWindowPos の SWP_HIDEWINDOW、guest/showagain.golden・guest/swphide.golden)。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING (位置 0、旗 0x97)・隠す・WM_WINDOWPOSCHANGED (今の位置と大きさ、旗 0x20001897。持ち主つきのウィンドウ `owned` には 0x20000000 が立たない、guest/ownedform.golden の destroy.form) の 3 段 @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests swphide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも (写すだけ)
pub(in crate::win::user32) fn hiding_steps(hwnd: Hwnd, rect: Rect, owned: bool) -> [crate::win::user32::seq::Step; 3] {
    use crate::win::user32::seq::{Check, Effect, Param, Send, Step, WindowPos};
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd, after: 0, rect, flags });
    let send = |message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    [
        send(crate::win::user32::input::WM_WINDOWPOSCHANGING, pos([0; 4], SWP_HIDE)),
        Step::Effect(Effect::Hide(hwnd)),
        send(crate::win::user32::input::WM_WINDOWPOSCHANGED, pos(size, if owned { SWP_HIDDEN_OWNED } else { SWP_HIDDEN })),
    ]
}

/// SetWindowPos・DestroyWindow が隠すときの旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
pub(in crate::win::user32) const SWP_HIDE: u32 = 0x0097;
/// 隠した後の WM_WINDOWPOSCHANGED の旗 (Windows 実機。EndDialog も同じ、guest/dxmenu.golden)。
pub(in crate::win::user32) const SWP_HIDDEN: u32 = 0x2000_1897;
/// 持ち主つきのウィンドウを隠した後の WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/ownedform.golden の destroy.form)。
const SWP_HIDDEN_OWNED: u32 = 0x0000_1897;

/// ウィンドウを壊す前に隠す段 (Windows 実機: 見えれば隠してから、活性なら非活性にする。隠れた活性のウィンドウは
/// 非活性にするだけ、guest/swphide.golden の destroy)。何もしなければ空。
///
/// # 契約
/// - 拒む: [`deactivate`] の拒むもの。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えれば WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED の段。活性なら (隠れていても) 活性を外して、前面なら非活性化の段を、前面でなければフォーカスだけを外す段を足す。大きさ 0 の見える持ち主があれば、持ち主にも WM_ACTIVATEAPP を送る。見えれば最後に並べ直しの段 @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn hide_steps(user: &mut User, hwnd: Hwnd, ours: impl Fn(ThreadId) -> bool) -> Result<Vec<Step>, End> {
    let window = user.window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?;
    let visible = window.visible();
    let owned = family::owner(window.family).is_some();
    let mut steps = if visible { hiding_steps(hwnd, window.window, owned).to_vec() } else { Vec::new() };
    if user.desktop.activation.active() == Some(hwnd) {
        steps.extend(deactivate(user, hwnd, ours)?);
    }
    if visible {
        steps.push(Step::Effect(Effect::Arranged));
    }
    Ok(steps)
}

/// 壊す活性のウィンドウ `hwnd` の活性を外し、非活性にする段。
///
/// # 契約
/// - 拒む: 同じプロセスに大きさ 0 の持ち主の他に見えるウィンドウがあれば `End` (前面でなく、直の持ち主が隠れていて、見えるのが持ち主を辿った先だけのときは扱う)。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 活性を外して、前面なら非活性化の段、前面でなければフォーカスだけを外す段 @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn deactivate(user: &mut User, hwnd: Hwnd, ours: impl Fn(ThreadId) -> bool) -> Result<Vec<Step>, End> {
    let owner = family::owner(user.window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?.family);
    // 他のプロセスの見えるウィンドウは活性を受け継がず、無いときと同じ非活性化をする (Windows 実機 guest/fgchain.c)。
    let mut visible_tops = Vec::new();
    for (other, entry) in &user.windows {
        // 大きさ 0 の持ち主だけが見えて残るとき (Delphi の TApplication。guest/qlieform.golden)、活性は持ち主へ移らない。
        let empty_owner = Some(*other) == owner && entry.window.size() == (0, 0);
        if *other != hwnd && !empty_owner && family::listed(entry.family) && entry.visible() {
            visible_tops.push((*other, entry.thread));
        }
    }
    let behind = user.desktop.activation.behind();
    // 隠れた持ち主の上の、前面でない組の持ち主は、見えていても活性を受け継がない (Windows 実機 guest/wizshow.golden の destroy.form)。
    let heirless = behind && owner.is_some_and(|owner| user.window(owner.0).is_some_and(|window| !window.visible()));
    let mut others = false;
    for (other, thread) in visible_tops {
        others |= ours(thread) && !(heirless && crate::win::user32::group::above(user, hwnd, other));
    }
    if others {
        return Err(unsupported(API, User32Case::DestroyActiveWithOthers));
    }
    user.desktop.activation.deactivate();
    // 前面でない活性のウィンドウは、非活性化のメッセージを送らずにフォーカスだけを外す (Windows 実機 guest/showframed.golden)。
    if behind {
        return Ok(vec![Step::DropFocus]);
    }
    Ok(match owner {
        Some(owner) => crate::win::user32::form::deactivation_steps(hwnd, owner),
        None => crate::win::user32::input::deactivation_steps(hwnd, crate::win::user32::input::OTHER_APP_THREAD),
    })
}

#[cfg(test)]
mod tests;
