//! EndDialog: ダイアログを終える値を覚え、持ち主を動かし、隠して活性を返す列を作る。
//!
//! Windows 実機の順は guest/dialog.golden・dlgowner.golden・dlgfront.golden・dlgheld.golden・dlgownedless.golden・dlgsibling.golden。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::portable::MessageLparam;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::dialog::keyboard::Follow;
use crate::dialog::state::{Dialogs, Modal, Mode};
use crate::message::Msg;
use crate::fronting;
use crate::stray::{Handles, absent};
use crate::window::Family;
use crate::windows::Windows;

/// WM_ACTIVATE。
const WM_ACTIVATE: u32 = 0x0006;
/// WM_ENABLE。
const WM_ENABLE: u32 = 0x000A;
/// WM_NCACTIVATE。
const WM_NCACTIVATE: u32 = 0x0086;
/// SetWindowPos が隠すときの旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
pub const SWP_HIDE: u32 = 0x0097;
/// 隠した後の WM_WINDOWPOSCHANGED の旗。
pub const SWP_HIDDEN: u32 = 0x2000_1897;
/// 持ち主へ活性を返す前面のダイアログを隠した WM_WINDOWPOSCHANGED の旗 ([`SWP_HIDDEN`] の 0x20000000 が無い。guest/dlgfront.golden)。
const SWP_HIDDEN_FRONT: u32 = 0x1897;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const SWP_DIALOG_LOWERED: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE。
const SWP_OWNER_RAISED: u32 = 0x0003;
/// 他のアプリのウィンドウのハンドル (sake のウィンドウの番号は偶数なので重ならない)。
pub const OTHER_APP_WINDOW: u32 = 0x0001_0001;

/// 順に行う列の一段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// WS_DISABLED を外す。
    Undisable(Hwnd),
    /// 値の引数のメッセージを送る。
    Send {
        /// 送り先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// WPARAM。
        wparam: u32,
        /// LPARAM。
        lparam: u32,
    },
    /// フォーカスを移す。
    Focus(Hwnd),
    /// 中身が (hwnd, 後ろの窓, 旗) の WINDOWPOS の WM_WINDOWPOSCHANGING を送る。
    Changing {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
    },
    /// 送るときのウィンドウの位置の WINDOWPOS の WM_WINDOWPOSCHANGED を送る。
    Changed {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// SWP_* の組。
        flags: u32,
    },
    /// 隠す。
    Hide(Hwnd),
    /// 最後のエラーを 0 にする。
    Succeed,
    /// 最後のエラーを書く。
    Error(WinError),
    /// 活性にする。
    Activate(Hwnd),
    /// 重なりの順の先頭に置く。
    Raise(Hwnd),
    /// 活性もフォーカスも何も送らずに失わせる。
    Retire(Hwnd),
    /// 値の引数のメッセージを送り、答えを次の [`Act::Follow`] へ渡す。
    Ask {
        /// 送り先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// WPARAM。
        wparam: u32,
        /// LPARAM。
        lparam: u32,
    },
    /// 前の [`Act::Ask`] の答え (宛先が無ければ 0) を見て、続きの段を決める ([`crate::dialog::navigate::act`])。
    Follow(Follow),
    /// TranslateMessage をする。
    Translate(Msg),
    /// ウィンドウの持つキャレットの点滅を反転する。
    Blink(Hwnd),
    /// 背景を DC に消す WM_ERASEBKGND を送る。
    Erase(Hwnd),
    /// 面をホストへ見せる。
    Present(Hwnd),
    /// ウィンドウと見える子孫を見せる。
    ShowFamily(Hwnd),
    /// 子を更新の領域にする。
    Expose(Hwnd),
    /// フォーカスを外す。
    Unfocus,
    /// WS_DISABLED を付ける。
    Disable(Hwnd),
    /// 押しボタンの既定の印を替える。
    Default {
        /// ボタン。
        hwnd: Hwnd,
        /// 既定か。
        default: bool,
    },
    /// 描き直しの要るものにする。
    Invalidate(Hwnd),
    /// `from` の WM_NCACTIVATE (0) を送り、0 の答えは扱わない。
    Yield {
        /// 活性を手放すウィンドウ。
        from: Hwnd,
        /// 受け取るウィンドウ (lParam)。
        to: Hwnd,
    },
}

/// 列を順に行い、終われば `value` を返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    /// 段。
    pub acts: Vec<Act>,
    /// 関数の戻り値。
    pub value: u32,
}

impl Ask for Sequence {
    type Reply = ();
}

/// EndDialog の見るものと変えるもの。
pub trait Session: Handles + Dialogs {
    /// ウィンドウの表。
    fn windows(&self) -> &Windows;
    /// ダイアログの変えられる状態。
    fn modal_mut(&mut self, hwnd: Hwnd) -> Option<&mut Modal>;
    /// 活性のウィンドウ。
    fn active(&self) -> Option<Hwnd>;
    /// 他のアプリが前面か。
    fn behind(&self) -> bool;
    /// 重なりの順 (前から)。
    fn front_first(&self) -> &[Hwnd];
    /// ウィンドウ `hwnd` かその子孫がフォーカスを持つか。
    fn holds_focus(&self, hwnd: Hwnd) -> bool;
}

/// EndDialog の借りる状態。
pub struct Ending<'a> {
    /// ダイアログと画面の状態。
    pub session: &'a mut dyn Session,
    /// ANSI コードページ。
    pub code_page: CodePage,
}

/// EndDialog の続き (戻り値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ended(u32);

/// 持ち主へ活性を返す列の、二つの Windows の記録で違う値。
struct Returning {
    /// ダイアログの WM_WINDOWPOSCHANGING の後ろの窓。
    behind_dialog: u32,
    /// 持ち主の WM_WINDOWPOSCHANGING の後ろの窓。
    behind_owner: u32,
    /// 持ち主の WM_NCACTIVATE の wParam。
    front: u32,
    /// 持ち主の持つ他の見えるウィンドウと、それぞれのすぐ上に来るもの (前から)。
    trailing: Vec<(Hwnd, Hwnd)>,
}

/// 活性の持ち主のあるダイアログ `dialog` を終えるときに持ち主 `owner` を活性にする段: ダイアログを非活性にし、持ち主とその持つ他の
/// ウィンドウを並べて持ち主を活性にし、WM_NCACTIVATE と WM_ACTIVATE 1 を送る。持つウィンドウは持ち主の上に残る (guest/dlgsibling.golden)。
/// 持ち主の DefWindowProcA がフォーカスを持ち主へ移す (guest/dlgownedless.golden・dlgfront.golden)。
fn hand_back(dialog: Hwnd, owner: Hwnd, with: &Returning) -> Vec<Act> {
    let send = |hwnd, message, wparam, lparam| Act::Send { hwnd, message, wparam, lparam };
    let moved = |hwnd, after, flags| Act::Changing { hwnd, after, flags };
    let below = with.trailing.last().map(|(window, _)| *window);
    let mut acts = vec![send(dialog, WM_NCACTIVATE, 0, owner.0), send(dialog, WM_ACTIVATE, 0, owner.0), moved(dialog, with.behind_dialog, SWP_DIALOG_LOWERED)];
    acts.extend(with.trailing.iter().map(|&(window, above)| moved(window, above.0, SWP_DIALOG_LOWERED)));
    let after = match below {
        Some(window) => window.0,
        None => with.behind_owner,
    };
    acts.push(moved(owner, after, SWP_OWNER_RAISED));
    acts.push(Act::Activate(owner));
    acts.extend(with.trailing.iter().rev().map(|&(window, _)| Act::Raise(window)));
    acts.push(send(owner, WM_NCACTIVATE, with.front, dialog.0));
    acts.push(send(owner, WM_ACTIVATE, 1, dialog.0));
    acts
}

/// ダイアログ `hwnd` がモードレスで持ち主があれば、その持ち主。
fn modeless_owner(session: &dyn Session, hwnd: Hwnd) -> Option<Hwnd> {
    if session.modal(hwnd)?.mode != Mode::Modeless {
        return None;
    }
    match session.windows().get(&hwnd)?.family {
        Family::Owned { owner } => Some(owner),
        Family::Top | Family::Child { .. } => None,
    }
}

/// `EndDialog(hwnd, result)`。
pub struct EndDialog;

impl Operation for EndDialog {
    type Args = (Hwnd, MessageLparam);
    type State<'a> = Ending<'a>;
    type Ask = Sequence;
    type Next = Ended;

    /// # 契約
    /// - 拒む: ダイアログでないウィンドウ ([`User32Case::EndNonDialog`])。持ち主のある見えるダイアログがフォーカスを持ち、活性を返さない形
    ///   ([`User32Case::EndOwnedDialogHoldingFocus`])
    /// - 後: 値を覚え (二度目は上書き)、開くときに止めた持ち主を (一度だけ) 動かして WM_ENABLE を送り、フォーカスを中に持てばダイアログへ
    ///   戻してから SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING を送り、見えれば隠して WM_WINDOWPOSCHANGED を送り、活性なら返して TRUE。
    ///   無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(ending_keeps_the_value_and_frees_the_owner_once)
    ///   @test(sake::guests dialog::the_default_host_matches_windows)
    fn start(state: Ending<'_>, (hwnd, result): (Hwnd, MessageLparam)) -> Result<Step<Sequence, Ended>, Halt> {
        let Ending { session, code_page } = state;
        if !session.windows().contains_key(&hwnd) {
            return match absent(&*session, hwnd) {
                Ok(error) => Ok(Step::Done(Answer::fail(error, FALSE))),
                Err(case) => Err(Halt::Refused(case.into())),
            };
        }
        let refused = |case: User32Case| Halt::Refused(case.into());
        if session.modal(hwnd).is_none() {
            return Err(refused(User32Case::EndNonDialog));
        }
        let shown = session.windows().shown(hwnd);
        let owned = modeless_owner(session, hwnd);
        let held = shown || session.holds_focus(hwnd);
        let Some(modal) = session.modal_mut(hwnd) else { return Err(refused(User32Case::EndNonDialog)) };
        // INT_PTR の結果のうち、32 ビットのプログラムの DialogBoxParam の戻り値は下の 32 ビット。
        let [a, b, c, d, ..] = result.0.to_le_bytes();
        *modal = modal.ended_with(u32::from_le_bytes([a, b, c, d]));
        let owner = modal.owner.take();
        // 持ち主を止めて開いた、見えて活性のモーダルは、隠してから持ち主へ活性を返す (guest/dlgfront.golden・dlgsplash.golden)。
        let returned = owner.filter(|_| shown && session.active() == Some(hwnd));
        let owner_shown = owned.is_some_and(|owner| session.windows().get(&owner).is_some_and(crate::window::Window::visible));
        if held && returned.is_none() && (owner.is_some() || (owned.is_some() && (shown || owner_shown))) {
            return Err(refused(User32Case::EndOwnedDialogHoldingFocus));
        }
        let mut acts = Vec::new();
        if let Some(owner) = owner {
            acts.extend([Act::Undisable(owner), Act::Send { hwnd: owner, message: WM_ENABLE, wparam: TRUE, lparam: 0 }]);
        }
        // フォーカスを中に持つダイアログは、フォーカスをダイアログへ戻してから隠す (guest/dxmenu.golden の end・guest/dlgheld.golden)。
        if held {
            acts.push(Act::Focus(hwnd));
        }
        acts.push(Act::Changing { hwnd, after: 0, flags: SWP_HIDE });
        if shown {
            let flags = if returned.is_some() { SWP_HIDDEN_FRONT } else { SWP_HIDDEN };
            acts.extend([Act::Hide(hwnd), Act::Changed { hwnd, flags }]);
            // 持ち主の無いダイアログは、最後のエラーを変えない (guest/dlgplain.golden の end.error)。
            if owned.is_some() {
                acts.push(Act::Succeed);
            }
        }
        // 活性の持ち主のあるモードレスのダイアログは持ち主を活性にする。他の活性のダイアログは、活性もフォーカスも何も送らずに失う。
        // 壊すときの非活性の列は送らない。
        if session.active() == Some(hwnd) {
            match (returned, owned) {
                (Some(owner), _) => {
                    // 他のアプリが前面のままなら、持ち主の WM_NCACTIVATE は 0。
                    let front = u32::from(!session.behind());
                    let windows = session.windows();
                    let trailing = fronting::trailing(session.front_first(), hwnd, |window| {
                        window != hwnd && windows.get(&window).is_some_and(|one| one.visible() && one.family == (Family::Owned { owner }))
                    });
                    acts.extend(hand_back(hwnd, owner, &Returning { behind_dialog: OTHER_APP_WINDOW, behind_owner: hwnd.0, front, trailing }));
                }
                (None, Some(owner)) if held => {
                    acts.extend(hand_back(hwnd, owner, &Returning { behind_dialog: 0, behind_owner: 0, front: 0, trailing: Vec::new() }));
                    // 作るときの活性化と違い、日本語の Windows (808 の測定) は ERROR_FILE_NOT_FOUND、英語の Windows (CI) は ERROR_SUCCESS。
                    acts.push(Act::Error(match code_page {
                        CodePage::Japanese => WinError::FILE_NOT_FOUND,
                        CodePage::Western => WinError::SUCCESS,
                    }));
                }
                (None, Some(_) | None) => acts.push(Act::Retire(hwnd)),
            }
        }
        Ok(Step::Ask(Sequence { acts, value: TRUE }, Ended(TRUE)))
    }

    fn resume(_: Ending<'_>, Ended(value): Ended, (): ()) -> Result<Step<Sequence, Ended>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}
