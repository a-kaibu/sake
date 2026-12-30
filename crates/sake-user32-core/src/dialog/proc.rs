//! DefDlgProcA・W: ダイアログの手続きを呼び、その答えか既定の処理の答えを返す。
//!
//! ダイアログの欄 (DLGWINDOWEXTRA) を持つゲストのクラスのウィンドウの DefDlgProc (Windows 実機 guest/bootdlg.golden・
//! guest/ctlpaint.golden の default) にはダイアログの状態が無く、WM_GETFONT・WM_GETDLGCODE・WM_PARENTNOTIFY は 0。DM_GETDEFID も、
//! DM_SETDEFID を受けていなければ 0 (guest/ctlinput.golden)。WM_ERASEBKGND は自分へ WM_CTLCOLORDLG を送り、答えのブラシで塗って 1。
//! 初めて活性になる WM_ACTIVATE はフォーカスを動かさず 0。活性でなくなる WM_ACTIVATE は、フォーカスのある子から一周して既定の
//! 押しボタンを既定でなくし、0 (guest/dlgspy.golden)。WM_CTLCOLOR* は DC の色を置き、システムの色のブラシを返す。

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::dialog::default_id_answer;
use crate::dialog::defid;
use crate::dialog::end::{Act, Sequence};
use crate::dialog::keyboard::{DM_GETDEFID, Keyboard, WM_GETDLGCODE, refused, word};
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

/// DefDlgProc の見るものと変えるもの。
pub trait Procedures: Keyboard {
    /// DWLP_DLGPROC の手続き (無ければ 0)。
    fn dlgproc(&self, hwnd: Hwnd) -> u32;
    /// DWLP_MSGRESULT。
    fn result(&self, hwnd: Hwnd) -> u32;
    /// DWLP_MSGRESULT を 0 にする。
    fn clear_result(&mut self, hwnd: Hwnd);
    /// MessageBox の箱か。
    fn message_box(&self, hwnd: Hwnd) -> bool;
    /// ゲストのクラスの、ダイアログの欄を持つウィンドウか。
    fn holds_dialog_words(&self, hwnd: Hwnd) -> bool;
    /// 活性でなくなったことがあるか。
    fn deactivated(&self, hwnd: Hwnd) -> bool;
    /// スレッドのカーソルを矢印にする。
    fn point_arrow(&mut self, thread: ThreadId);
}

/// 一つのメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Letter {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// 一つ目の引数。
    pub wparam: u32,
    /// 二つ目の引数。
    pub lparam: u32,
}

/// DefDlgProc の外への頼み。答えは手続きか箱の答えで、扱わなければ `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefAsk {
    /// ダイアログの手続き `target` を呼ぶ。
    Call {
        /// 手続き。
        target: u32,
        /// 渡すもの。
        letter: Letter,
    },
    /// MessageBox の箱の手続き。
    MessageBox(Letter),
    /// DefWindowProc (`wide` なら W 版)。
    Window {
        /// W 版か。
        wide: bool,
        /// 渡すもの。
        letter: Letter,
        /// 先に消すフォント (WM_NCDESTROY のテンプレートのフォント)。
        font: Option<u32>,
    },
    /// 送りの列を行う。
    Run(Sequence),
    /// 自分へ WM_CTLCOLORDLG を送り、答えのブラシで DC のクライアントを塗る。
    Erase {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC。
        dc: u32,
    },
    /// WM_CTLCOLOR* の既定の処理。
    Color {
        /// 番号。
        message: u32,
        /// DC。
        dc: u32,
    },
}

impl Ask for DefAsk {
    type Reply = Option<u32>;
}

/// DefDlgProc の借りる状態。
pub struct Proceeding<'a> {
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ダイアログと画面の状態。
    pub state: &'a mut dyn Procedures,
}

/// 続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// ダイアログの手続きが戻った。
    Called {
        /// W 版か。
        wide: bool,
        /// 渡したもの。
        letter: Letter,
    },
    /// MessageBox の箱が扱わなかった。
    Boxed {
        /// W 版か。
        wide: bool,
        /// 渡したもの。
        letter: Letter,
    },
    /// 頼みの答えをそのまま返す。
    Answered,
}

/// 一手の結果。
pub type Turn = Result<Step<DefAsk, After>, Halt>;

const fn done(value: u32) -> Turn {
    Ok(Step::Done(Answer::new(value)))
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

/// DefWindowProcA と同じと測ったメッセージか (guest/bootdlg.golden・guest/ctlpaint.golden の手続きが受けたもの)。
const fn same_as_window(message: u32) -> bool {
    matches!(message, 0x0001 | 0x0002 | 0x0003 | 0x0005 | 0x000F | 0x0018 | 0x001C | 0x0020 | 0x0021 | 0x0024 | 0x0046 | 0x0047 | 0x007F | 0x0081 | 0x0082 | 0x0083 | 0x0084 | 0x0085 | 0x0086 | 0x0090 | 0x0111 | 0x0200 | 0x0201 | 0x0202 | 0x031F)
}

/// ゲストのクラスのウィンドウの DefDlgProcA。
fn own_class(Proceeding { thread, state }: Proceeding<'_>, letter: Letter) -> Turn {
    let Letter { hwnd, message, wparam, .. } = letter;
    if !state.windows().contains_key(&hwnd) || !state.holds_dialog_words(hwnd) {
        return Err(refused(User32Case::DefDlgNonDialog));
    }
    if state.dlgproc(hwnd) != 0 {
        return Err(refused(User32Case::OwnClassDialogProc));
    }
    state.clear_result(hwnd);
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
        _ if same_as_window(message) => ask(DefAsk::Window { wide: false, letter, font: None }, After::Answered),
        _ => Err(refused(User32Case::OwnClassDialogMessage)),
    }
}

/// ダイアログの既定の処理。
fn default(Proceeding { thread, state }: Proceeding<'_>, wide: bool, letter: Letter) -> Turn {
    let Letter { hwnd, message, wparam, .. } = letter;
    let modal = *state.modal(hwnd).ok_or(refused(User32Case::DefDlgNonDialog))?;
    let activates = wparam & 0xFFFF != 0;
    let window = |font| ask(DefAsk::Window { wide, letter, font }, After::Answered);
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
        WM_ACTIVATE if activates && modal.ended.is_none() && modal.focus.is_some_and(|saved| state.windows().descendants(hwnd).contains(&saved)) => {
            run(modal.focus.into_iter().map(Act::Focus).collect(), 0)
        }
        // フォーカスを得たら最初の WS_TABSTOP の子へ渡す。終わったダイアログは持ったまま (Windows 実機 guest/dxmenu.golden)。
        WM_SETFOCUS if modal.ended.is_none() => {
            let windows = state.windows();
            let from = Hwnd(wparam);
            // 見えるダイアログは、隠した子からフォーカスが来たときだけ扱う (Windows 実機 guest/hidefocus.golden の dialog.hide)。
            if windows.shown(hwnd) && !windows.get(&from).is_some_and(|from_window| !from_window.visible() && windows.descendants(hwnd).contains(&from)) {
                return Err(refused(User32Case::DialogFocusElsewhere));
            }
            let first = first_tab_stop(windows, hwnd).ok_or(refused(User32Case::DialogWithoutTabStop))?;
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
fn defaulted(state: Proceeding<'_>, wide: bool, letter: Letter) -> Turn {
    if state.state.message_box(letter.hwnd) {
        return ask(DefAsk::MessageBox(letter), After::Boxed { wide, letter });
    }
    default(state, wide, letter)
}

/// 引数を受けてダイアログの手続きを呼ぶか、既定の処理をする。
fn start(state: Proceeding<'_>, wide: bool, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Turn {
    let letter = Letter { hwnd, message: message.0, wparam: word(wparam.0)?, lparam: word(lparam.value)? };
    if state.state.modal(hwnd).is_none() {
        return own_class(state, letter);
    }
    state.state.clear_result(hwnd);
    let target = state.state.dlgproc(hwnd);
    if target == 0 {
        return defaulted(state, wide, letter);
    }
    ask(DefAsk::Call { target, letter }, After::Called { wide, letter })
}

/// 頼みの答え `reply` を受ける。
fn resumed(state: Proceeding<'_>, after: After, reply: Option<u32>) -> Turn {
    match after {
        After::Answered => done(reply.ok_or(refused(User32Case::DefDlgNonDialog))?),
        After::Boxed { wide, letter } => default(state, wide, letter),
        After::Called { wide, letter } => {
            let result = reply.ok_or(refused(User32Case::DefDlgNonDialog))?;
            if !state.state.windows().contains_key(&letter.hwnd) {
                return done(result);
            }
            if result == 0 {
                return defaulted(state, wide, letter);
            }
            if direct_result(letter.message) {
                return done(result);
            }
            done(state.state.result(letter.hwnd))
        }
    }
}

macro_rules! procedure {
    ($($(#[$doc:meta])* $name:ident = $wide:literal;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
            type State<'a> = Proceeding<'a>;
            type Ask = DefAsk;
            type Next = After;

            fn start(state: Proceeding<'_>, args: Self::Args) -> Turn {
                start(state, $wide, args)
            }

            fn resume(state: Proceeding<'_>, after: After, reply: Option<u32>) -> Turn {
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
    DefDlgProcA = false;
    /// `DefDlgProcW(hwnd, message, wparam, lparam)`。
    ///
    /// # 契約
    /// - 後: [`DefDlgProcA`] の、既定の処理が DefWindowProcW のもの @test(sake::guests dlgwide::the_default_host_matches_windows)
    DefDlgProcW = true;
}
