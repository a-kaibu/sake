//! CallWindowProcA と CallWindowProcW。呼べる手続きを選んで、(hwnd, message, wparam, lparam) で呼ぶ。
//!
//! Windows 実機 (guest/ovlstatic.golden・wideclass.golden・sheetwide.golden) で測った: ウィンドウを確かめず、最後のエラーを変えない。

use core::marker::PhantomData;

use sake_winapi::encoding::{Encoding, Letters};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_core::end::Broken;
use sake_winapi::args::{Hwnd, MessageNumber, Ansi, Wide};
use sake_winapi::guest::Va;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::classes::Class;
use crate::message::narrow;
use crate::windows::Windows;
use crate::wintext::{Roles, converts};

#[cfg(test)]
mod tests;

/// CallWindowProc の借りる状態。
pub struct CallView<'a> {
    /// 登録したクラス。
    pub classes: &'a BTreeMap<u16, Class>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// ウィンドウの文字種。
    pub roles: &'a dyn Roles,
}

/// 手続き `target` を呼んで、その値を受ける頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// 手続き。
    pub target: u32,
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// メッセージ。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
}

impl Ask for Call {
    type Reply = u32;
}

/// 手続きが戻るのを待っている。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Calling;

/// CallWindowProcA が呼ぶ番地: 手続き `proc` (`wide_class` は W で登録したクラスの手続きか)。
///
/// # 契約
/// - 拒む: NULL は `NullWindowProc`、W のクラスの手続きは `WideClass` (どちらも Windows で測っていない) @test(only_a_narrow_procedure_is_called)
/// - 後: 他は `proc` そのもの @test(sake::guests ovlstatic::the_default_host_matches_windows) @test(only_a_narrow_procedure_is_called)
pub(crate) const fn ansi_target(proc: u32, wide_class: bool) -> Result<u32, User32Case> {
    if proc == 0 {
        return Err(User32Case::NullWindowProc);
    }
    if wide_class {
        return Err(User32Case::WideClass);
    }
    Ok(proc)
}

/// `proc` をクラスの手続きに持つ、文字種 `encoding` のクラスがあるか。
fn registered(view: &CallView<'_>, proc: u32, encoding: Encoding) -> bool {
    view.classes.values().any(|class| class.proc_addr == proc && class.encoding == encoding)
}

/// `proc` が、UTF-16 のウィンドウ `hwnd` 自身のクラスの手続きか。W のダイアログの中のシステムのコントロールの手続きは、文字の
/// 文字種をウィンドウから取るので、変換せずに呼べる。
///
/// # 契約
/// - 後: ウィンドウの文字種が UTF-16 でクラスの手続きが `proc` なら真 @test(sake::guests sheetwide::the_default_host_matches_windows)
fn aware_of_wide(view: &CallView<'_>, hwnd: Hwnd, proc: u32) -> bool {
    let class = view.windows.get(&hwnd).and_then(|window| view.classes.get(&window.atom));
    matches!(view.roles.encoding(hwnd), Some(Encoding::Wide)) && class.is_some_and(|class| class.proc_addr == proc)
}

/// CallWindowProcA と CallWindowProcW の呼ぶ先 (`L` は W 版)。
///
/// # 契約
/// - 拒む: NULL の手続き。A は W で登録したクラスの手続き (文字の変換を測っていない)。W は中身の変わるメッセージ ([`converts`]) を A で
///   登録したクラスの手続き ([`aware_of_wide`] のものの他) へ渡すもの
/// - 後: 手続き `proc` をそのまま呼ぶ @test(sake::guests wideclass::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
fn target(view: &CallView<'_>, encoding: Encoding, (proc, hwnd, message, wparam): (u32, Hwnd, MessageNumber, u32)) -> Result<u32, User32Case> {
    if encoding == Encoding::Ansi {
        return ansi_target(proc, registered(view, proc, Encoding::Wide));
    }
    if proc == 0 {
        return Err(User32Case::NullWindowProc);
    }
    if converts(message, MessageWparam(u64::from(wparam))) && !aware_of_wide(view, hwnd, proc) && registered(view, proc, Encoding::Ansi) {
        return Err(User32Case::OtherEncodingText);
    }
    Ok(proc)
}

/// 32 ビットの呼び出しの語。
fn word(value: u64) -> Result<u32, Halt> {
    narrow(value).map_err(|_| Halt::Broken(Broken::State("32 ビットの呼び出しの引数が語に収まらない")))
}

/// CallWindowProcA (`L` が [`Ansi`](sake_winapi::args::Ansi)) と CallWindowProcW。
pub struct CallWindowProc<L>(PhantomData<L>);
/// CallWindowProcA。
pub type CallWindowProcA = CallWindowProc<Ansi>;
/// CallWindowProcW。
pub type CallWindowProcW = CallWindowProc<Wide>;

impl<L: Letters> Operation for CallWindowProc<L> {
    type Args = (Va, Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = CallView<'a>;
    type Ask = Call;
    type Next = Calling;

    fn start(view: CallView<'_>, (proc, hwnd, message, wparam, lparam): Self::Args) -> Result<Step<Call, Calling>, Halt> {
        let (wparam, lparam) = (word(wparam.0)?, word(lparam.0)?);
        let target = target(&view, L::ENCODING, (proc.get(), hwnd, message, wparam)).map_err(|case| Halt::Refused(case.into()))?;
        Ok(Step::Ask(Call { target, hwnd, message: message.0, wparam, lparam }, Calling))
    }

    fn resume(_: CallView<'_>, Calling: Calling, value: u32) -> Result<Step<Call, Calling>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}
