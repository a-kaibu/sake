//! 画面の設定の切り替え: ChangeDisplaySettingsA・W・ExA・ExW (guest/cdstest.golden・screenhd.golden・chgex.golden)。
//!
//! 試し (CDS_TEST) は画面を変えずに、番号の順の設定にあるかだけを答える。試しでない呼び出しは CDS_FULLSCREEN で大きさを
//! 替えるか、NULL で始めの大きさへ戻し、呼んだスレッドの親の無いウィンドウに WM_DISPLAYCHANGE を送る。

mod asked;
mod calls;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_winapi::args::{Hwnd, Lresult};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step};

use crate::cases::User32Case;
use crate::screenmode::{Screens, Text};

pub use asked::{Asked, Now, available};
pub use calls::{ChangeDisplaySettingsA, ChangeDisplaySettingsExA, ChangeDisplaySettingsExW, ChangeDisplaySettingsW};

/// CDS_TEST。
const CDS_TEST: u32 = 2;
/// CDS_FULLSCREEN。
const CDS_FULLSCREEN: u32 = 4;
/// 測った試しの旗: CDS_TEST だけ、CDS_FULLSCREEN との組、意味の無い最上位のビットとの組。どれも同じ答え。
const TESTS: [u32; 3] = [2, 6, 0x8000_0002];
/// DM_PELSWIDTH | DM_PELSHEIGHT。
const SIZE_FIELDS: u32 = 0x0018_0000;
/// DM_BITSPERPEL。
const FIELD_BITS: u32 = 0x0004_0000;
/// DISP_CHANGE_SUCCESSFUL・DISP_CHANGE_BADMODE・DISP_CHANGE_BADPARAM。
const SUCCESSFUL: u32 = 0;
const BAD_MODE: u32 = 0xFFFF_FFFE;
const BAD_PARAM: u32 = 0xFFFF_FFFB;
/// 画面のビット数。
const BITS: u32 = 32;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 親の無いウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tops {
    /// 無い。
    Empty,
    /// 一つだけ。
    One {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 呼んだスレッドのものか。
        own: bool,
        /// 見えるか。
        visible: bool,
    },
    /// 二つ以上。
    Several,
}

/// 切り替えの見る画面とウィンドウ。
pub trait Monitor {
    /// 今の画面と始めの画面の大きさ。
    fn screens(&self) -> Screens;
    /// `size` が替えた後を測った大きさか。
    fn measured(&self, size: (u32, u32)) -> bool;
    /// スレッド `thread` から見た親の無いウィンドウ。
    fn tops(&self, thread: ThreadId) -> Tops;
    /// 測った大きさ `size` に替えて、ウィンドウの面 `surfaces` を合わせる。
    fn switch(&mut self, surfaces: &mut WindowSurfaces, size: (u32, u32));
}

/// 切り替えの借りる状態。
pub struct View<'a> {
    /// 画面とウィンドウ。
    pub monitor: &'a mut dyn Monitor,
    /// ウィンドウの面。
    pub surfaces: &'a mut WindowSurfaces,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// x64 のプログラムか。
    pub wide_program: bool,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 最後のエラーを 0 にしてから WM_DISPLAYCHANGE を送る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Announce {
    /// 送り先。
    pub hwnd: Hwnd,
    /// WPARAM (画面のビット数)。
    pub bits: u32,
    /// LPARAM (下の語が幅、上の語が高さ)。
    pub size: u32,
}

impl Ask for Announce {
    type Reply = Lresult;
}

/// 切り替えの一手。続きは決まった答え。
type Changed = Result<Step<Announce, Answer>, Halt>;

/// 呼び出し。
struct Call {
    text: Text,
    /// Ex でない ChangeDisplaySettingsA か (dmSize を変えた形を測ったのはこれだけ)。
    old: bool,
    devmode: Va,
    flags: u32,
}

const fn done(value: u32) -> Changed {
    Ok(Step::Done(Answer::new(value)))
}

/// DEVMODE の欄の位置: dmSize と dmBitsPerPel。
const fn places(text: Text) -> (u32, u32) {
    match text {
        Text::Narrow => (36, 104),
        Text::Wide => (68, 168),
    }
}

/// DEVMODE の全体の大きさ。
const fn whole(text: Text) -> u32 {
    match text {
        Text::Narrow => 156,
        Text::Wide => 220,
    }
}

fn words<const N: usize>(guest: &mut Guest<'_>, at: Va) -> Result<[u32; N], Halt> {
    let mut words = [0; N];
    let mut next = at;
    for word in &mut words {
        *word = u32::from_le_bytes(guest.read(next)?);
        next = next.wrapping_add(4);
    }
    Ok(words)
}

/// 試し。
fn test(mut view: View<'_>, call: Call) -> Changed {
    if !TESTS.contains(&call.flags) {
        return Err(refused(User32Case::DisplayChangeFlags));
    }
    if call.devmode.get() == 0 {
        return done(SUCCESSFUL);
    }
    let (size_at, bits_at) = places(call.text);
    // dmSize の語の上の半分は dmDriverExtra で、答えを変えない。
    let [sizes, fields] = words::<2>(&mut view.guest, call.devmode.wrapping_add(size_at))?;
    let [bits, width, height, display, frequency] = words::<5>(&mut view.guest, call.devmode.wrapping_add(bits_at))?;
    let asked = Asked { size: sizes & 0xFFFF, fields, bits, place: (width, height), flags: display, frequency };
    if !call.old && asked.size != whole(call.text) {
        return Err(refused(User32Case::OtherDisplayMode));
    }
    let now = view.monitor.screens().now;
    let there = available(asked, Now(now)).map_err(refused)?;
    let deep = fields & FIELD_BITS != 0 && matches!(bits, 8 | 16) && asked.size >= asked::SIZE_WHOLE;
    let value = if there { SUCCESSFUL } else { BAD_MODE };
    Ok(Step::Done(match (deep, view.wide_program) {
        (false, _) => Answer::new(value),
        // 8・16 ビットの設定は 32 ビットのプログラムにだけある。
        (true, true) => Answer::new(BAD_MODE),
        (true, false) => Answer::fail(WinError::NO_MORE_FILES, value),
    }))
}

/// 試しでない呼び出し。
fn switch(mut view: View<'_>, call: Call) -> Changed {
    let flags = if call.devmode.get() == 0 { 0 } else { CDS_FULLSCREEN };
    if call.flags != flags {
        return Err(refused(User32Case::DisplayChangeFlags));
    }
    let Screens { now, home } = view.monitor.screens();
    let size = if call.devmode.get() == 0 {
        if home == now {
            return done(SUCCESSFUL);
        }
        home
    } else {
        let (size_at, bits_at) = places(call.text);
        let unread = || refused(User32Case::OtherDisplayMode);
        let Ok(head) = words::<2>(&mut view.guest, call.devmode.wrapping_add(size_at)).or_fault()? else { return Err(unread()) };
        if head != [whole(call.text), SIZE_FIELDS] {
            return Err(unread());
        }
        let Ok([_, width, height]) = words::<3>(&mut view.guest, call.devmode.wrapping_add(bits_at)).or_fault()? else { return Err(unread()) };
        (width, height)
    };
    if size != now && !view.monitor.measured(size) {
        return if crate::screenmode::SIZES.contains(&size) { Err(refused(User32Case::UnmeasuredDisplaySize)) } else { done(BAD_MODE) };
    }
    let tops = view.monitor.tops(view.thread);
    let top = match tops {
        Tops::Empty => None,
        Tops::One { hwnd, own: true, visible } => Some((hwnd, visible)),
        Tops::One { own: false, .. } | Tops::Several => return Err(refused(User32Case::DisplayChangeOtherWindows)),
    };
    if size != now {
        if top.is_some_and(|(_, visible)| visible || call.devmode.get() == 0) {
            return Err(refused(User32Case::DisplaySizeWithWindows));
        }
        view.monitor.switch(view.surfaces, size);
    }
    let Some((hwnd, _)) = top else { return done(SUCCESSFUL) };
    Ok(Step::Ask(Announce { hwnd, bits: BITS, size: size.1 << 16 | size.0 }, Answer::new(SUCCESSFUL)))
}

fn change(view: View<'_>, call: Call) -> Changed {
    if call.flags & CDS_TEST == 0 { switch(view, call) } else { test(view, call) }
}

/// Ex の呼び出し。装置名は NULL か画面の装置で、ウィンドウは NULL。`param` は試しだけが受ける。
fn change_ex(mut view: View<'_>, call: Call, device: Va, (hwnd, param): (Hwnd, Va)) -> Changed {
    if !crate::screenmode::names_the_screen(&mut view.guest, device, call.text)? || hwnd.0 != 0 {
        return done(BAD_PARAM);
    }
    if param.get() != 0 && call.flags & CDS_TEST == 0 {
        return Err(refused(User32Case::DisplayChangeFlags));
    }
    change(view, call)
}

const fn resumed(next: Answer) -> Changed {
    Ok(Step::Done(next))
}
