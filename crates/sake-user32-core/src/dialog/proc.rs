//! DefDlgProcA・W: ダイアログの手続きを呼び、その答えか既定の処理の答えを返す。
//!
//! ダイアログの欄 (DLGWINDOWEXTRA) を持つゲストのクラスのウィンドウの DefDlgProc (Windows 実機 guest/bootdlg.golden・
//! guest/ctlpaint.golden の default) にはダイアログの状態が無く、WM_GETFONT・WM_GETDLGCODE・WM_PARENTNOTIFY は 0。DM_GETDEFID も、
//! DM_SETDEFID を受けていなければ 0 (guest/ctlinput.golden)。WM_ERASEBKGND は自分へ WM_CTLCOLORDLG を送り、答えのブラシで塗って 1。
//! 初めて活性になる WM_ACTIVATE はフォーカスを動かさず 0。活性でなくなる WM_ACTIVATE は、フォーカスのある子から一周して既定の
//! 押しボタンを既定でなくし、0 (guest/dlgspy.golden)。WM_CTLCOLOR* は DC の色を置き、システムの色のブラシを返す。

#[cfg(test)]
mod tests;

mod asks;
#[cfg(kani)]
mod proofs;

use sake_winapi::encoding::Encoding;
pub use asks::{After, DefAsk, Letter, Proceeding, Procedures};

use kome::ThreadId;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{MessageAnswer, Answer, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::dialog::default_id_answer;
use crate::dialog::defid;
use crate::dialog::tab::{self, Hidden};
use crate::dialog::end::{Act, Sequence};
use crate::dialog::keyboard::{DM_GETDEFID, WM_GETDLGCODE, refused, word};
use crate::dialog::navigate::left_acts;
use crate::styles::{WS_DISABLED, WS_VISIBLE};
use crate::windows::Windows;

/// DM_SETDEFID。
const DM_SETDEFID: u32 = 0x0401;
/// WM_ACTIVATE。
const WM_ACTIVATE: u32 = 0x0006;
/// WM_SETFOCUS。
const WM_SETFOCUS: u32 = 0x0007;
/// WM_ERASEBKGND。
const WM_ERASEBKGND: u32 = 0x0014;
/// WM_SETCURSOR。
const WM_SETCURSOR: u32 = 0x0020;
/// WM_SETFONT。
const WM_SETFONT: u32 = 0x0030;
/// WM_GETFONT。
const WM_GETFONT: u32 = 0x0031;
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;
/// WM_INITDIALOG。
const WM_INITDIALOG: u32 = 0x0110;
/// WM_PARENTNOTIFY。
const WM_PARENTNOTIFY: u32 = 0x0210;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;

/// 一手の結果。
pub type Turn = Result<Step<DefAsk, After>, Halt>;

const fn done(value: u32) -> Turn {
    Ok(Step::Done(Answer::new(value)))
}

const fn answered(answer: MessageAnswer) -> Turn {
    Ok(Step::Done(answer.answer()))
}

const fn ask(ask: DefAsk, after: After) -> Turn {
    Ok(Step::Ask(ask, after))
}

const fn run(acts: Vec<Act>, value: u32) -> Turn {
    ask(DefAsk::Run(Sequence { acts, value }), After::Answered)
}

/// ダイアログの手続きの答えをそのまま返すメッセージ (WM_CTLCOLOR*・WM_COMPAREITEM・WM_VKEYTOITEM・WM_CHARTOITEM・
/// WM_QUERYDRAGICON・WM_INITDIALOG)。
///
/// # 契約
/// - 後: その六種なら真 @kani(user_dialog_direct_results)
#[must_use]
pub const fn direct_result(message: u32) -> bool {
    matches!(message, 0x0132..=0x0138 | 0x0039 | 0x002E | 0x002F | 0x0037 | WM_INITDIALOG)
}

/// 見えて使える最初の WS_TABSTOP の直の子。
///
/// # 契約
/// - 後: 並びの順で最初の、WS_TABSTOP と WS_VISIBLE があって WS_DISABLED の無い子。無ければ `None` @test(the_first_tab_stop_is_the_first_visible_one)
#[must_use]
pub fn first_tab_stop(windows: &Windows, hwnd: Hwnd) -> Option<Hwnd> {
    let window = windows.get(&hwnd)?;
    window.children.iter().copied().find(|child| windows.get(child).is_some_and(|entry| entry.style & (WS_TABSTOP | WS_VISIBLE | WS_DISABLED) == WS_TABSTOP | WS_VISIBLE))
}

/// 作ったダイアログの初めのフォーカスの行き先: [`first_tab_stop`]。WS_TABSTOP の子が一つも無ければ最初の直の子で、隠れていても
/// 見える静的な欄でも同じ (Windows 実機 guest/toolframe.golden の dialog・dialog static first)。
///
/// # 契約
/// - 拒む: 上の二つに当たらない (WS_TABSTOP の子があるのに使えないか、最初の子が使えないか、子が無い) なら `None` (測っていない)
/// - 後: 上の通り @test(without_a_tab_stop_the_first_child_takes_the_focus) @test(sake::guests toolframe::the_default_host_matches_windows)
#[must_use]
pub fn initial_focus(windows: &Windows, hwnd: Hwnd) -> Option<Hwnd> {
    let children = &windows.get(&hwnd)?.children;
    let stops = children.iter().any(|child| windows.get(child).is_some_and(|entry| entry.style & WS_TABSTOP != 0));
    let first = || children.first().copied().filter(|child| !stops && windows.get(child).is_some_and(|entry| entry.style & WS_DISABLED == 0));
    first_tab_stop(windows, hwnd).or_else(first)
}

/// DefWindowProcA と同じと測ったメッセージか (guest/bootdlg.golden・guest/ctlpaint.golden の手続きが受けたもの)。
const fn same_as_window(message: u32) -> bool {
    matches!(message, 0x0001 | 0x0002 | 0x0003 | 0x0005 | 0x000F | 0x0018 | 0x001C | 0x0020 | 0x0021 | 0x0024 | 0x0046 | 0x0047 | 0x007F | 0x0081 | 0x0082 | 0x0083 | 0x0084 | 0x0085 | 0x0086 | 0x0090 | 0x0111 | 0x0200 | 0x0201 | 0x0202 | 0x031F)
}

/// ゲストのクラスのウィンドウの DefDlgProcA。
fn own_class(Proceeding { thread, state }: Proceeding<'_>, letter: Letter) -> Turn {
    let Letter { hwnd, message, .. } = letter;
    let width = letter.lparam.width;
    let wparam = word(letter.wparam)?;
    if !state.windows().contains_key(&hwnd) || !state.holds_dialog_words(hwnd) {
        return Err(refused(User32Case::DefDlgNonDialog));
    }
    if state.dlgproc(hwnd, width) != 0 {
        return Err(refused(User32Case::OwnClassDialogProc));
    }
    state.clear_result(hwnd, width);
    let left = state.deactivated(hwnd);
    if (0x0132..=0x0138).contains(&message) {
        return ask(DefAsk::Color { message, dc: wparam }, After::Answered);
    }
    match message {
        WM_ACTIVATE if wparam.trailing_zeros() >= 16 => run(left_acts(state, thread, hwnd), 0),
        // 活性でなくなったときに覚えたフォーカスを戻す振る舞いは測っていない。
        WM_ACTIVATE if left => Err(refused(User32Case::DialogReactivated)),
        WM_ACTIVATE | WM_GETFONT | WM_GETDLGCODE | WM_PARENTNOTIFY | DM_GETDEFID => done(0),
        WM_ERASEBKGND => ask(DefAsk::Erase { hwnd, dc: wparam }, After::Answered),
        _ if same_as_window(message) => ask(DefAsk::Window { encoding: Encoding::Ansi, letter, font: None }, After::Answered),
        _ => Err(refused(User32Case::OwnClassDialogMessage)),
    }
}

/// 覚えた子 `saved` へフォーカスを戻す段。フォーカスが終わったダイアログにあれば、先にそのダイアログへ符号を尋ね、押しボタンへ
/// 戻すときは後の WM_PAINT で描き直す (持ち主のダイアログへ活性が返る形。Windows 実機 guest/dlgdeep.golden)。
fn refocus(state: &dyn Procedures, thread: ThreadId, saved: Hwnd) -> Vec<Act> {
    let ended = state.focus(thread).filter(|held| state.modal(*held).is_some_and(|modal| modal.ended.is_some()));
    let mut acts: Vec<Act> = ended.map(|held| Act::Send { hwnd: held, message: WM_GETDLGCODE, wparam: 0, lparam: 0 }).into_iter().collect();
    acts.push(Act::Focus(saved));
    acts.extend(ended.and(state.push_default(saved)).map(|_| Act::Invalidate(saved)));
    acts
}

/// ダイアログの既定の処理。
fn default(Proceeding { thread, state }: Proceeding<'_>, encoding: Encoding, letter: Letter) -> Turn {
    let Letter { hwnd, message, .. } = letter;
    let wparam = word(letter.wparam)?;
    let modal = *state.modal(hwnd).ok_or(refused(User32Case::DefDlgNonDialog))?;
    let activates = wparam & 0xFFFF != 0;
    let window = |font| ask(DefAsk::Window { encoding, letter, font }, After::Answered);
    match message {
        WM_SETFONT | WM_INITDIALOG | WM_PARENTNOTIFY => done(0),
        WM_GETFONT => done(modal.font),
        DM_GETDEFID => {
            let outer = defid::root(state.windows(), state, hwnd);
            done(default_id_answer(state.modal(outer).and_then(|outer| outer.def_chosen.then_some(outer.def_id))))
        }
        DM_SETDEFID => run(defid::set(state, hwnd, wparam)?, TRUE),
        // 覚えたフォーカスの無いダイアログは、活性になってもフォーカスを動かさない (Windows 実機 guest/dlgheld.golden)。
        WM_ACTIVATE if activates && modal.focus.is_none() => done(0),
        // 覚えた子のあるダイアログは、活性になるとその子へ戻し、自分へは移さない (Windows 実機 guest/dlgfront.golden)。
        // 覚えた子のあるダイアログは、活性になるとその子へ戻し、自分へは移さない (Windows 実機 guest/dlgfront.golden)。
        WM_ACTIVATE if activates && modal.ended.is_none() && modal.focus.is_some_and(|saved| state.windows().descendants(hwnd).contains(&saved)) => {
            let saved = modal.focus.ok_or(refused(User32Case::DialogFocusElsewhere))?;
            run(refocus(state, thread, saved), 0)
        }
        // フォーカスを得たら最初の WS_TABSTOP の子へ渡す。終わったダイアログは持ったまま (Windows 実機 guest/dxmenu.golden)。
        WM_SETFOCUS if modal.ended.is_none() => {
            let windows = state.windows();
            let from = Hwnd(wparam);
            // 見えるダイアログは、隠した子からフォーカスが来たときだけ扱う (Windows 実機 guest/hidefocus.golden の dialog.hide)。
            if windows.shown(hwnd) && !windows.get(&from).is_some_and(|from_window| !from_window.visible() && windows.descendants(hwnd).contains(&from)) {
                return Err(refused(User32Case::DialogFocusElsewhere));
            }
            // プロパティシートのページのような WS_EX_CONTROLPARENT の子は、中の子へ渡す (guest/sheetwizard.golden)。
            let (all, stops) = tab::collected(windows, hwnd, Hidden::Leaf).map_err(refused)?;
            let first = all.into_iter().zip(stops).find_map(|(child, stop)| stop.then_some(child)).ok_or(refused(User32Case::DialogWithoutTabStop))?;
            run(vec![Act::Send { hwnd: first, message: WM_GETDLGCODE, wparam: 0, lparam: 0 }, Act::Focus(first)], 0)
        }
        // ダイアログとコントロールのクラスのカーソルは矢印 (子の上でも、親のダイアログが決める)。
        WM_SETCURSOR => {
            state.point_arrow(thread);
            done(0)
        }
        // 背景はダイアログ自身に色を問うて塗る。
        WM_ERASEBKGND => ask(DefAsk::Erase { hwnd, dc: wparam }, After::Answered),
        WM_NCDESTROY => window(Some(modal.font)),
        _ => window(None),
    }
}

/// MessageBox の箱でなければ既定の処理、箱なら箱の手続きに先に渡す。
fn defaulted(state: Proceeding<'_>, encoding: Encoding, letter: Letter) -> Turn {
    if state.state.message_box(letter.hwnd) {
        return ask(DefAsk::MessageBox(letter), After::Boxed { encoding, letter });
    }
    default(state, encoding, letter)
}

/// 引数を受けてダイアログの手続きを呼ぶか、既定の処理をする。
fn start(state: Proceeding<'_>, encoding: Encoding, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Turn {
    let letter = Letter { hwnd, message: message.0, wparam: wparam.0, lparam };
    if state.state.modal(hwnd).is_none() {
        return own_class(state, letter);
    }
    state.state.clear_result(hwnd, lparam.width);
    let target = state.state.dlgproc(hwnd, lparam.width);
    if target == 0 {
        return defaulted(state, encoding, letter);
    }
    ask(DefAsk::Call { target, letter }, After::Called { encoding, letter })
}

/// 頼みの答え `reply` を受ける。
fn resumed(state: Proceeding<'_>, after: After, reply: Option<MessageAnswer>) -> Turn {
    match after {
        After::Answered => answered(reply.ok_or(refused(User32Case::DefDlgNonDialog))?),
        After::Boxed { encoding, letter } => default(state, encoding, letter),
        After::Called { encoding, letter } => {
            let result = reply.ok_or(refused(User32Case::DefDlgNonDialog))?;
            if !state.state.windows().contains_key(&letter.hwnd) {
                return answered(result);
            }
            if result.0 == 0 {
                return defaulted(state, encoding, letter);
            }
            if direct_result(letter.message) {
                return answered(result);
            }
            answered(state.state.result(letter.hwnd, letter.lparam.width))
        }
    }
}

macro_rules! procedure {
    ($($(#[$doc:meta])* $name:ident = $encoding:path;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
            type State<'a> = Proceeding<'a>;
            type Ask = DefAsk;
            type Next = After;

            fn start(state: Proceeding<'_>, args: Self::Args) -> Turn {
                start(state, $encoding, args)
            }

            fn resume(state: Proceeding<'_>, after: After, reply: Option<MessageAnswer>) -> Turn {
                resumed(state, after, reply)
            }
        }
    )+};
}

procedure! {
    /// `DefDlgProcA(hwnd, message, wparam, lparam)`。
    ///
    /// # 契約
    /// - 拒む: ダイアログの欄の無いウィンドウ、ダイアログの欄だけのウィンドウで測っていないメッセージ、TAB の行き先の無い WM_SETFOCUS
    /// - 後: ダイアログは DWLP_MSGRESULT を 0 にして DWLP_DLGPROC の手続きを呼び、0 なら既定の処理、0 でなければ [`direct_result`] の
    ///   メッセージは手続きの答え、他は DWLP_MSGRESULT @test(sake::guests dialog::the_default_host_matches_windows)
    DefDlgProcA = Encoding::Ansi;
    /// `DefDlgProcW(hwnd, message, wparam, lparam)`。
    ///
    /// # 契約
    /// - 後: [`DefDlgProcA`] の、既定の処理が DefWindowProcW のもの @test(sake::guests dlgwide::the_default_host_matches_windows)
    DefDlgProcW = Encoding::Wide;
}
