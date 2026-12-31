//! `SetWindowLongA`・`SetWindowLongW` と、x64 の DLL の `SetWindowLongPtrA`・`SetWindowLongPtrW`。
//!
//! ウィンドウの表の外のこと (手続きの文字種と役割) は表の確かめの後で DLL に尋ね、様式の書き換えは WM_STYLECHANGING と
//! WM_STYLECHANGED を送る列を DLL に頼む。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_core::end::{Broken, Case};
use sake_kernel32_core::encoding::Encoding;
use sake_num::Halves;
use sake_save::Save;
use sake_winapi::args::{Hwnd, Index, WindowWord};
use sake_winapi::error::WinError;
use sake_winapi::portable::LongPtr;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::get::{GWL_EXSTYLE, GWL_HINSTANCE, GWL_HWNDPARENT, GWL_ID, GWL_WNDPROC, answer, control_extra_bytes};
use super::{Reach, extra_exchanged};
use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::window::Family;
use crate::windowwords::WindowWords;
use crate::windowwords::calls::{GWL_STYLE, GWL_USERDATA};
use crate::windows::Windows;

/// ウィンドウの表の外の、ウィンドウの値の書き換えに要ること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Described {
    /// 手続きの文字種。
    pub encoding: Option<Encoding>,
    /// システムのコントロールか。
    pub control: bool,
    /// ゲストのクラスのウィンドウか。
    pub guest: bool,
}

/// 書き換えの頼み。
#[derive(Debug)]
pub enum LongAsk {
    /// `hwnd` の文字種と役割を尋ねる。
    Describe(Hwnd),
    /// 様式の書き換えの列。終われば関数は前の様式を返す。
    Style(Hwnd, u32, Reach),
    /// 拡張の様式の書き換えの列。
    ExStyle(Hwnd, u32),
}

impl Ask for LongAsk {
    type Reply = Described;
}

/// 尋ねた後で書く値。
#[derive(Clone, Copy, Debug, Save)]
pub struct Write {
    /// 書くウィンドウ。
    hwnd: u32,
    /// 番号。
    index: u32,
    /// 書く値。
    value: u64,
}

/// 書く関数の借りる状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a mut Windows,
    /// ウィンドウの値と追加のバイト。
    pub words: &'a mut WindowWords,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
}

impl View<'_> {
    /// 表にあれば尋ね、無ければ 0 と ERROR_INVALID_WINDOW_HANDLE。
    fn asked(&self, write: Write) -> Result<Step<LongAsk, Write>, Halt> {
        let hwnd = Hwnd(write.hwnd);
        if !self.windows.contains_key(&hwnd) {
            return Ok(Step::Done(missing(&self.strays, hwnd, 0)?));
        }
        Ok(Step::Ask(LongAsk::Describe(hwnd), write))
    }

    /// 幅 `reach` の文字種 `encoding` の関数の書き換え。
    fn written(&mut self, (encoding, reach): (Encoding, Reach), Write { hwnd, index, value }: Write, described: Described) -> Result<Step<LongAsk, Write>, Halt> {
        let hwnd = Hwnd(hwnd);
        let refused = |case: User32Case| Halt::Refused(Case::from(case));
        if index == GWL_WNDPROC && described.encoding.is_some_and(|own| own != encoding) {
            return Err(refused(User32Case::OtherEncodingProc));
        }
        let window = self.windows.get_mut(hwnd).ok_or(Halt::Broken(Broken::State("ウィンドウが無い")))?;
        let old = match index {
            // ゲストの番地は 4 GiB より下なので、収まらない値は手続きにならない。
            GWL_WNDPROC => {
                let near = u32::try_from(value).map_err(|_| refused(User32Case::FarWindowProc))?;
                u64::from(core::mem::replace(&mut window.proc_addr, near))
            }
            GWL_USERDATA => self.words.set_user_data(hwnd, value),
            GWL_STYLE => return Ok(Step::Ask(LongAsk::Style(hwnd, Halves::of(value).low, reach), Write { hwnd: hwnd.0, index, value })),
            GWL_EXSTYLE => return Ok(Step::Ask(LongAsk::ExStyle(hwnd, Halves::of(value).low), Write { hwnd: hwnd.0, index, value })),
            GWL_ID if described.guest && let Family::Child { id, .. } = &mut window.family => {
                let old = Halves { low: *id, high: self.words.id_high(hwnd) }.whole();
                let new = Halves::of(value);
                *id = new.low;
                self.words.set_id_high(hwnd, new.high);
                old
            }
            GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID => return Err(refused(User32Case::RewriteModuleParentId)),
            _ if control_extra_bytes(index, described.control) => return Err(refused(User32Case::ControlExtraBytes)),
            offset => match extra_exchanged(self.words.extra_mut(hwnd), offset, reach, Some(value)) {
                Some(old) => old,
                None => return Ok(Step::Done(Answer::fail(WinError::INVALID_INDEX, 0))),
            },
        };
        Ok(Step::Done(answer(reach, old)))
    }
}

/// 文字種 `WIDE` の SetWindowLong。
///
/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC、4 GiB より上の手続き、モジュール・親・コントロールの子の番号、コントロールの追加のバイトは止まる
/// - 後: 手続き・利用者の値・ゲストのクラスの子の番号 (guest/ownedtool.golden の id)・追加のバイトの値を替え、前の値を返す。様式と拡張の様式は列を頼んで前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0 @test(a_user_value_is_exchanged) @test(sake::guests ovlstatic::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
pub struct SetLong<const WIDE: bool>(PhantomData<()>);

/// 文字種 `WIDE` の SetWindowLongPtr。
///
/// # 契約
/// - 拒む: [`SetLong`] の拒むもの
/// - 後: [`SetLong`] の LONG_PTR の版 @test(sake::guests x64longs::the_default_host_matches_windows)
pub struct SetLongPtr<const WIDE: bool>(PhantomData<()>);

/// 文字種。
const fn encoding(wide: bool) -> Encoding {
    if wide { Encoding::Wide } else { Encoding::Ansi }
}

impl<const WIDE: bool> Operation for SetLong<WIDE> {
    type Args = (Hwnd, Index, WindowWord);
    type State<'a> = View<'a>;
    type Ask = LongAsk;
    type Next = Write;

    fn start(state: View<'_>, (hwnd, index, value): (Hwnd, Index, WindowWord)) -> Result<Step<LongAsk, Write>, Halt> {
        state.asked(Write { hwnd: hwnd.0, index: index.0, value: u64::from(value.0) })
    }

    fn resume(mut state: View<'_>, next: Write, described: Described) -> Result<Step<LongAsk, Write>, Halt> {
        state.written((encoding(WIDE), Reach::Long), next, described)
    }
}

impl<const WIDE: bool> Operation for SetLongPtr<WIDE> {
    type Args = (Hwnd, Index, LongPtr);
    type State<'a> = View<'a>;
    type Ask = LongAsk;
    type Next = Write;

    fn start(state: View<'_>, (hwnd, index, value): (Hwnd, Index, LongPtr)) -> Result<Step<LongAsk, Write>, Halt> {
        state.asked(Write { hwnd: hwnd.0, index: index.0, value: value.0 })
    }

    fn resume(mut state: View<'_>, next: Write, described: Described) -> Result<Step<LongAsk, Write>, Halt> {
        state.written((encoding(WIDE), Reach::LongPtr), next, described)
    }
}
