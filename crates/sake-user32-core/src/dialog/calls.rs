//! ダイアログの項目の数とチェックの関数 (SetDlgItemInt・GetDlgItemInt・CheckDlgButton・CheckRadioButton・IsDlgButtonChecked)。どれも番号の子へ
//! メッセージを送る。Windows 実機の答えと送るメッセージは guest/dlgitem.golden。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::{Hwnd, Lparam, Lresult, MessageNumber, Number, Wparam};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::dialog::number::{number, spelled};
use crate::send::{Lend, Lent, Send};
use crate::stray::{self, Handles};
use crate::window::Family;
use crate::windows::Windows;

/// WM_SETTEXT。
const WM_SETTEXT: MessageNumber = MessageNumber(0x000C);
/// WM_GETTEXT。
const WM_GETTEXT: MessageNumber = MessageNumber(0x000D);
/// BM_GETCHECK。
const BM_GETCHECK: MessageNumber = MessageNumber(0x00F0);
/// BM_SETCHECK。
const BM_SETCHECK: MessageNumber = MessageNumber(0x00F1);
/// GetDlgItemInt が項目の文字を受ける入れ物の大きさ。
const NUMBER_TEXT: u8 = 94;

/// 項目の関数の借りる状態。
pub struct Items<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドルを知る状態。
    pub handles: &'a dyn Handles,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 子の並び `children` (番号と家族の位置) のうち、親 `parent` の番号 `id` の最初の子。
///
/// # 契約
/// - 拒む: 当てはまる子が無ければ `None`
/// - 後: 並びの順で最初の、家族の位置が (`parent` の子、番号 `id`) の子 (Windows 実機 guest/dialog.golden の item.ok・item.missing) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_item_lookup) @test(the_first_child_with_the_number_is_found)
#[must_use]
pub fn first_item(children: &[(Hwnd, Family)], parent: Hwnd, id: u32) -> Option<Hwnd> {
    children.iter().find(|(_, family)| *family == Family::Child { parent, id }).map(|(child, _)| *child)
}

/// ウィンドウの表の、親 `parent` の番号 `id` の最初の子。
///
/// # 契約
/// - 拒む: 当てはまる子が無ければ `None`
/// - 後: [`first_item`] @test(sake::guests dialog::the_default_host_matches_windows) @test(the_first_child_with_the_number_is_found)
#[must_use]
pub fn child_by_id(windows: &Windows, parent: Hwnd, id: u32) -> Option<Hwnd> {
    let window = windows.get(&parent)?;
    let children: Vec<(Hwnd, Family)> = window.children.iter().filter_map(|child| windows.get(child).map(|entry| (*child, entry.family))).collect();
    first_item(&children, parent, id)
}

impl Items<'_> {
    /// 表に無いウィンドウの答え。
    pub(crate) fn missing(&self, hwnd: Hwnd, value: u32) -> Result<Answer, Halt> {
        let error = stray::absent(self.handles, hwnd).map_err(|case| Halt::Refused(case.into()))?;
        Ok(Answer::fail(error, value))
    }

    /// 呼んだスレッドのウィンドウか確かめる。
    fn own(&self, hwnd: Hwnd) -> Result<(), Halt> {
        match self.windows.get(&hwnd) {
            Some(window) if window.thread != self.thread => Err(Halt::Refused(User32Case::OtherThreadsWindow.into())),
            Some(_) | None => Ok(()),
        }
    }

    /// 親 `hwnd` の番号 `id` の子。無ければ `value` を返す答え。
    pub(crate) fn item_of_any_thread(&self, hwnd: Hwnd, id: Number, value: u32) -> Result<Result<Hwnd, Answer>, Halt> {
        if !self.windows.contains_key(&hwnd) {
            return self.missing(hwnd, value).map(Err);
        }
        Ok(match child_by_id(self.windows, hwnd, id.0) {
            Some(child) => Ok(child),
            None => Err(Answer::fail(WinError::CONTROL_ID_NOT_FOUND, value)),
        })
    }

    /// 親 `hwnd` の番号 `id` の、呼んだスレッドの子。無ければ `value` を返す答え。
    fn item(&self, hwnd: Hwnd, id: Number, value: u32) -> Result<Result<Hwnd, Answer>, Halt> {
        let found = self.item_of_any_thread(hwnd, id, value)?;
        if let Ok(child) = found {
            self.own(child)?;
        }
        Ok(found)
    }
}

/// SetDlgItemInt が項目へ書く、0 で終わる 10 進の文字列。
///
/// # 契約
/// - 後: [`spelled`] の符号と数字に 0 を続けたもの @test(a_written_number_is_decimal_text)
#[must_use]
pub fn number_text(value: u32, signed: Number) -> Vec<u8> {
    let (negative, digits) = spelled(value, signed.0 != 0);
    let mut bytes = if negative { b"-".to_vec() } else { Vec::new() };
    bytes.extend_from_slice(digits.to_string().as_bytes());
    bytes.push(0);
    bytes
}

/// `SetDlgItemInt(hwnd, id, value, signed)`。
pub struct SetDlgItemInt;

impl Operation for SetDlgItemInt {
    type Args = (Hwnd, Number, Number, Number);
    type State<'a> = Items<'a>;
    type Ask = Lend;
    type Next = Answer;

    /// # 契約
    /// - 後: [`number_text`] を子へ WM_SETTEXT で送り TRUE。無い子は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn start(state: Items<'_>, (hwnd, id, value, signed): Self::Args) -> Result<Step<Lend, Answer>, Halt> {
        Ok(match state.item(hwnd, id, FALSE)? {
            Ok(child) => Step::Ask(Lend { hwnd: child, message: WM_SETTEXT, wparam: Wparam(0), block: number_text(value.0, signed), clears_error: false }, Answer::new(TRUE)),
            Err(answer) => Step::Done(answer),
        })
    }

    fn resume(_: Items<'_>, next: Answer, _: Lent) -> Result<Step<Lend, Answer>, Halt> {
        Ok(Step::Done(next))
    }
}

/// GetDlgItemInt の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 読み切れた印を書く番地 (NULL なら書かない)。
    translated: Va,
    /// 符号付きで読むか。
    signed: bool,
}

/// `GetDlgItemInt(hwnd, id, translated, signed)`。
pub struct GetDlgItemInt;

impl Operation for GetDlgItemInt {
    type Args = (Hwnd, Number, Va, Number);
    type State<'a> = Items<'a>;
    type Ask = Lend;
    type Next = Reading;

    /// # 契約
    /// - 後: 子があれば最後のエラーを 0 にして WM_GETTEXT (大きさ 94) を送る。無い子は翻訳できた印を FALSE にして 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn start(mut state: Items<'_>, (hwnd, id, translated, signed): Self::Args) -> Result<Step<Lend, Reading>, Halt> {
        let next = Reading { translated, signed: signed.0 != 0 };
        Ok(match state.item(hwnd, id, 0)? {
            Ok(child) => Step::Ask(Lend { hwnd: child, message: WM_GETTEXT, wparam: Wparam(NUMBER_TEXT.into()), block: vec![0; NUMBER_TEXT.into()], clears_error: true }, next),
            Err(answer) => {
                if translated.get() != 0 {
                    state.guest.write(translated, &FALSE.to_le_bytes())?;
                }
                Step::Done(answer)
            }
        })
    }

    /// # 契約
    /// - 後: [`number`] の値を返し、読み切れた印を書く。印の番地が NULL なら書かない @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn resume(mut state: Items<'_>, Reading { translated, signed }: Reading, reply: Lent) -> Result<Step<Lend, Reading>, Halt> {
        let (value, whole) = number(&reply.block, signed);
        if translated.get() != 0 {
            state.guest.write(translated, &u32::from(whole).to_le_bytes())?;
        }
        Ok(Step::Done(Answer::new(value)))
    }
}

/// `CheckDlgButton(hwnd, id, check)`。
pub struct CheckDlgButton;

impl Operation for CheckDlgButton {
    type Args = (Hwnd, Number, Number);
    type State<'a> = Items<'a>;
    type Ask = Send;
    type Next = Answer;

    /// # 契約
    /// - 後: 子へ BM_SETCHECK を送り TRUE。無い子は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn start(state: Items<'_>, (hwnd, id, check): Self::Args) -> Result<Step<Send, Answer>, Halt> {
        Ok(match state.item(hwnd, id, FALSE)? {
            Ok(child) => Step::Ask(Send { hwnd: child, message: BM_SETCHECK, wparam: Wparam(check.0), lparam: Lparam(0) }, Answer::new(TRUE)),
            Err(answer) => Step::Done(answer),
        })
    }

    fn resume(_: Items<'_>, next: Answer, _: Lresult) -> Result<Step<Send, Answer>, Halt> {
        Ok(Step::Done(next))
    }
}

/// CheckRadioButton の、まだ送っていない子。終わりが次に送る子。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Radios(Vec<(Hwnd, bool)>);

impl Radios {
    /// 次の子へ送る一手。壊された子は飛ばし、送り終えたら TRUE。
    fn next(mut self, windows: &Windows) -> Step<Send, Radios> {
        while let Some((child, checked)) = self.0.pop() {
            if windows.contains_key(&child) {
                return Step::Ask(Send { hwnd: child, message: BM_SETCHECK, wparam: Wparam(u32::from(checked)), lparam: Lparam(0) }, self);
            }
        }
        Step::Done(Answer::new(TRUE))
    }
}

/// `CheckRadioButton(hwnd, first, last, check)`。
pub struct CheckRadioButton;

impl Operation for CheckRadioButton {
    type Args = (Hwnd, Number, Number, Number);
    type State<'a> = Items<'a>;
    type Ask = Send;
    type Next = Radios;

    /// # 契約
    /// - 後: 番号が `first` 以上 `last` 以下の子へ、子の並びの順に BM_SETCHECK (番号が `check` なら 1、他は 0) を送り TRUE。無い親は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn start(state: Items<'_>, (hwnd, first, last, check): Self::Args) -> Result<Step<Send, Radios>, Halt> {
        let Some(window) = state.windows.get(&hwnd) else { return state.missing(hwnd, FALSE).map(Step::Done) };
        let ids = first.0.cast_signed()..=last.0.cast_signed();
        // 送る順は番号の順でなく子の並び (作った順。guest/dlgitem.golden)。
        let mut items = Vec::new();
        for child in &window.children {
            let Some(Family::Child { id, .. }) = state.windows.get(child).map(|entry| entry.family) else { continue };
            if ids.contains(&id.cast_signed()) {
                state.own(*child)?;
                items.push((*child, id.cast_signed() == check.0.cast_signed()));
            }
        }
        items.reverse();
        Ok(Radios(items).next(state.windows))
    }

    fn resume(state: Items<'_>, next: Radios, _: Lresult) -> Result<Step<Send, Radios>, Halt> {
        Ok(next.next(state.windows))
    }
}

/// `IsDlgButtonChecked(hwnd, id)`。
pub struct IsDlgButtonChecked;

impl Operation for IsDlgButtonChecked {
    type Args = (Hwnd, Number);
    type State<'a> = Items<'a>;
    type Ask = Send;
    type Next = ();

    /// # 契約
    /// - 後: 子の BM_GETCHECK の答え。無い子は 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
    fn start(state: Items<'_>, (hwnd, id): Self::Args) -> Result<Step<Send, ()>, Halt> {
        Ok(match state.item(hwnd, id, 0)? {
            Ok(child) => Step::Ask(Send { hwnd: child, message: BM_GETCHECK, wparam: Wparam(0), lparam: Lparam(0) }, ()),
            Err(answer) => Step::Done(answer),
        })
    }

    fn resume(_: Items<'_>, (): (), reply: Lresult) -> Result<Step<Send, ()>, Halt> {
        Ok(Step::Done(Answer::new(reply.0)))
    }
}
