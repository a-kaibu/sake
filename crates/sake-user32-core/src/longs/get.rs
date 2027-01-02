//! `GetWindowLongA`・`GetWindowLongW` と、x64 の DLL の `GetWindowLongPtrA`・`GetWindowLongPtrW`。
//!
//! 手続きの値は、書き換えていない一行の Edit では user32 の入口なので、その番地を DLL に頼む。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::encoding::{Encoding, Letters};
use sake_num::Halves;
use sake_winapi::args::{Hwnd, Index};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Reach, extra_exchanged};
use crate::ancestry::parent_word;
use crate::cases::User32Case;
use crate::desktop_window::DESKTOP_STYLE;
use crate::stray::{Strays, missing};
use crate::windowmenu::WindowMenus;
use crate::windowrects::menu_field;
use crate::windowstate::ImeThreads;
use crate::windowwords::WindowWords;
use crate::windowwords::calls::{GWL_STYLE, GWL_USERDATA};
use crate::windows::Windows;

/// GWL_WNDPROC。
pub const GWL_WNDPROC: u32 = (-4i32).cast_unsigned();
/// GWL_HINSTANCE。
pub const GWL_HINSTANCE: u32 = (-6i32).cast_unsigned();
/// GWL_HWNDPARENT。
pub const GWL_HWNDPARENT: u32 = (-8i32).cast_unsigned();
/// GWL_ID。
pub const GWL_ID: u32 = (-12i32).cast_unsigned();
/// GWL_EXSTYLE。
pub const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();

/// 既定の IME のウィンドウの様式 (Windows 実機 guest/immwnd.golden)。
const IME_STYLE: u32 = 0x8C00_0000;

/// GetWindowLongA・SetWindowLongA の番号 `index` が、システムのコントロール (`control`) の追加のバイト (測っていない
/// Windows の内部の欄) を指すか。
///
/// # 契約
/// - 後: コントロールで、GWL_WNDPROC・GWL_HINSTANCE・GWL_HWNDPARENT・GWL_ID・GWL_STYLE・GWL_EXSTYLE・GWL_USERDATA の
///   どれでもない番号なら真 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_extra_bytes)
#[must_use]
pub const fn control_extra_bytes(index: u32, control: bool) -> bool {
    control && !matches!(index, GWL_WNDPROC | GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_STYLE | GWL_EXSTYLE | GWL_USERDATA)
}

/// デスクトップのウィンドウの値。
///
/// # 契約
/// - 後: GWL_STYLE と GWL_EXSTYLE は測った値、他の番号は `None` @kani(user_desktop_longs)
#[must_use]
pub const fn desktop_long(index: u32) -> Option<u32> {
    match index {
        GWL_STYLE => Some(DESKTOP_STYLE),
        GWL_EXSTYLE => Some(0),
        _ => None,
    }
}

/// ウィンドウの表の外に持つ、ウィンドウの値に要ること。
pub trait Facts {
    /// ウィンドウの手続きの文字種。無いウィンドウは `None`。
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding>;
    /// システムのコントロールか。
    fn control(&self, hwnd: Hwnd) -> bool;
    /// 手続きが user32 のものの一行の Edit か (GWL_WNDPROC が user32 の入口になる)。
    fn own_edit(&self, hwnd: Hwnd) -> bool;
}

/// 読む関数の借りる状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// ウィンドウの値と追加のバイト。
    pub words: &'a WindowWords,
    /// ウィンドウのメニューの行。
    pub menus: &'a WindowMenus,
    /// ウィンドウの表の外のこと。
    pub facts: &'a dyn Facts,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// IME のウィンドウ。
    pub ime: &'a dyn ImeThreads,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
}

/// user32 の Edit の手続きの入口の番地を頼む。
#[derive(Debug)]
pub struct EditProcedure;

impl Ask for EditProcedure {
    type Reply = u32;
}

/// ウィンドウの値の読み方。
enum Read {
    /// この値。
    Value(u64),
    /// 失敗の答え。
    Failed(Answer),
    /// user32 の Edit の手続きの入口。
    Procedure,
}

impl View<'_> {
    /// `hwnd` の値 `index` を、文字種 `encoding` の幅 `reach` の関数で読む。
    fn read(&self, (encoding, reach): (Encoding, Reach), (hwnd, index): (Hwnd, u32)) -> Result<Read, Halt> {
        if hwnd == self.desktop {
            return desktop_long(index).map(|value| Read::Value(u64::from(value))).ok_or(Halt::Refused(Case::from(User32Case::UnmeasuredDesktopLong)));
        }
        if encoding == Encoding::Wide && self.ime.ime_thread(hwnd).is_some() {
            return self.ime_window((hwnd, index));
        }
        if index == GWL_WNDPROC && self.facts.encoding(hwnd).is_some_and(|own| own != encoding) {
            return Err(Halt::Refused(Case::from(User32Case::OtherEncodingProc)));
        }
        let Some(window) = self.windows.get(&hwnd) else { return Ok(Read::Failed(missing(&self.strays, hwnd, 0)?)) };
        let value = match index {
            GWL_WNDPROC if self.facts.own_edit(hwnd) => return Ok(Read::Procedure),
            GWL_WNDPROC => u64::from(window.proc_addr),
            GWL_HINSTANCE => u64::from(window.instance),
            GWL_HWNDPARENT => u64::from(parent_word(window.family)),
            GWL_ID => Halves { low: menu_field(window.family, self.menus.handle(hwnd)), high: self.words.id_high(hwnd) }.whole(),
            GWL_STYLE => u64::from(window.style),
            GWL_EXSTYLE => u64::from(window.ex_style),
            GWL_USERDATA => self.words.user_data(hwnd),
            _ if control_extra_bytes(index, self.facts.control(hwnd)) => return Err(Halt::Refused(Case::from(User32Case::ControlExtraBytes))),
            offset => match extra_exchanged(&mut self.words.extra(hwnd).to_vec(), offset, reach, None) {
                Some(value) => value,
                None => return Ok(Read::Failed(Answer::fail(WinError::INVALID_INDEX, 0))),
            },
        };
        Ok(Read::Value(value))
    }

    /// 既定の IME のウィンドウの値。呼んだスレッドのものの様式だけを測った。
    fn ime_window(&self, (hwnd, index): (Hwnd, u32)) -> Result<Read, Halt> {
        let owner = self.ime.ime_thread(hwnd);
        let own = owner == Some(self.thread) && self.ime.default_ime(self.thread) == Some(hwnd);
        if !own || index != GWL_STYLE {
            return Err(Halt::Refused(Case::from(User32Case::ImeWindowOtherUse)));
        }
        Ok(Read::Value(u64::from(IME_STYLE)))
    }
}

/// 幅 `reach` の関数の答え。
pub(super) const fn answer(reach: Reach, value: u64) -> Answer {
    let halves = Halves::of(value);
    let upper = match reach {
        Reach::Long => None,
        Reach::LongPtr => Some(halves.high),
    };
    Answer { upper, ..Answer::new(halves.low) }
}

/// ウィンドウの値を読む関数。`L` は W 版、`POINTER` は LONG_PTR の版。
///
/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、コントロールの追加のバイト、デスクトップの GWL_STYLE・GWL_EXSTYLE の他の番号、呼んだスレッドのものでない IME のウィンドウと様式の他の番号は止まる
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親、子の番号か付けたメニュー (無ければ 0、guest/formmenu.golden)、0 以上の位置は追加のバイトの値 (LONG か LONG_PTR)。無いウィンドウか範囲の外なら最後のエラーを付けて 0 @test(a_long_reads_its_field) @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests x64longs::the_default_host_matches_windows)
pub struct GetLong<L, const POINTER: bool>(PhantomData<L>);

/// GetWindowLongA・W。
pub type GetWindowLong<L> = GetLong<L, false>;
/// GetWindowLongPtrA・W。
pub type GetWindowLongPtr<L> = GetLong<L, true>;

impl<L: Letters, const POINTER: bool> GetLong<L, POINTER> {
    /// 関数の文字種と幅。
    const SHAPE: (Encoding, Reach) = (L::ENCODING, if POINTER { Reach::LongPtr } else { Reach::Long });
}

impl<L: Letters, const POINTER: bool> Operation for GetLong<L, POINTER> {
    type Args = (Hwnd, Index);
    type State<'a> = View<'a>;
    type Ask = EditProcedure;
    type Next = ();

    fn start(state: View<'_>, (hwnd, index): (Hwnd, Index)) -> Result<Step<EditProcedure, ()>, Halt> {
        let (_, reach) = Self::SHAPE;
        Ok(match state.read(Self::SHAPE, (hwnd, index.0))? {
            Read::Value(value) => Step::Done(answer(reach, value)),
            Read::Failed(answer) => Step::Done(answer),
            Read::Procedure => Step::Ask(EditProcedure, ()),
        })
    }

    fn resume(_: View<'_>, (): (), address: u32) -> Result<Step<EditProcedure, ()>, Halt> {
        let (_, reach) = Self::SHAPE;
        Ok(Step::Done(answer(reach, u64::from(address))))
    }
}
