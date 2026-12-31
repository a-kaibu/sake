//! ダイアログのキーの扱いが見る状態と、答えで決まる続きの値。

use kome::ThreadId;
use sake_geom::Point;
use sake_input_core::key::Vk;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Halt;

use crate::cases::User32Case;
use crate::dialog::defid;
use crate::dialog::end::{Act, Session};
use crate::focus::Focused;
use crate::message::{Msg, TickCount, narrow};
use crate::wintext::Roles;

/// WM_GETDLGCODE。
pub const WM_GETDLGCODE: u32 = 0x0087;
/// BM_SETSTYLE。
pub const BM_SETSTYLE: u32 = 0x00F4;
/// BM_SETDONTCLICK。
pub(crate) const BM_SETDONTCLICK: u32 = 0x00F8;
/// DM_GETDEFID。
pub const DM_GETDEFID: u32 = 0x0400;
/// VK_SPACE。
pub(crate) const VK_SPACE: u64 = 0x20;
/// DLGC_HASSETSEL。
pub(crate) const DLGC_HASSETSEL: u32 = 0x0008;
/// DLGC_DEFPUSHBUTTON。
pub(crate) const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
/// DLGC_UNDEFPUSHBUTTON。
pub(crate) const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
/// DLGC_RADIOBUTTON。
pub(crate) const DLGC_RADIOBUTTON: u32 = 0x0040;
/// DLGC_WANTCHARS。
pub(crate) const DLGC_WANTCHARS: u32 = 0x0080;
/// DLGC_STATIC: 静的なコントロール。矢印ではフォーカスを移さない。
pub(crate) const DLGC_STATIC: u32 = 0x0100;
/// DLGC_BUTTON。
pub(crate) const DLGC_BUTTON: u32 = 0x2000;
/// 押しボタンの符号。
pub(crate) const PUSH: u32 = DLGC_DEFPUSHBUTTON | DLGC_UNDEFPUSHBUTTON;
/// BS_PUSHBUTTON。
pub(crate) const PLAIN: u32 = 0;
/// BS_DEFPUSHBUTTON。
pub(crate) const DEFAULT: u32 = 1;
/// IDOK。
pub(crate) const IDOK: u32 = 1;
/// IDCANCEL。
pub(crate) const IDCANCEL: u32 = 2;

/// ダイアログのキーの扱いが見るものと変えるもの。
pub trait Keyboard: Session + Roles + Focused {
    /// スレッド `thread` で仮想キー `vk` が押されているか。
    fn down(&self, thread: ThreadId, vk: Vk) -> bool;
    /// `hwnd` がコンボボックスの外の一行の Edit か。
    fn plain_edit(&self, hwnd: Hwnd) -> bool;
    /// 配られたメッセージがキャレットの点滅か。
    fn blinks(&self, message: &Msg) -> bool;
}

/// 送りの段に持てる大きさのキーのメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct KeyMsg {
    hwnd: u32,
    message: u16,
    wparam: u16,
    lparam: u32,
    time: TickCount,
    pt: Point<i32>,
}

impl KeyMsg {
    /// キーのメッセージ `message` を詰める。
    ///
    /// # Errors
    ///
    /// 番号か wParam が 16 ビット、lParam が 32 ビットに収まらない。
    ///
    /// # 契約
    /// - 後: [`KeyMsg::message`] が同じメッセージを返す @test(dialog::modal::tests::keys_are_asked_with_a_copy_of_the_message)
    pub fn new(message: Msg) -> Result<KeyMsg, Halt> {
        let Msg { hwnd, message, wparam, lparam, time, pt } = message;
        let (Ok(message), Ok(wparam)) = (u16::try_from(message), u16::try_from(wparam)) else { return Err(refused(User32Case::DialogInputMessage)) };
        Ok(KeyMsg { hwnd, message, wparam, lparam: word(lparam)?, time, pt })
    }

    /// 詰めたメッセージ。
    #[must_use]
    pub fn message(self) -> Msg {
        let KeyMsg { hwnd, message, wparam, lparam, time, pt } = self;
        Msg { hwnd, message: u32::from(message), wparam: u64::from(wparam), lparam: u64::from(lparam), time, pt }
    }

    /// WPARAM (仮想キーか文字)。
    #[must_use]
    pub fn wparam(self) -> u32 {
        u32::from(self.wparam)
    }
}

/// 一つのメッセージの、扱いの途中の情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Input {
    /// ダイアログ。
    pub dialog: Hwnd,
    /// メッセージ。
    pub message: Msg,
    /// ゲストの MSG の番地 (WM_GETDLGCODE の lParam)。ダイアログの輪が取り出したメッセージは番地を持たず、送る間だけ写しを置く。
    pub msg: Option<u32>,
}

/// 既定の押しボタンの移し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shift {
    /// ダイアログ。
    pub dialog: Hwnd,
    /// フォーカスのあったコントロール。
    pub from: Hwnd,
    /// 移す先。
    pub to: Hwnd,
}

/// 前の段の答えを見て決まる段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Follow {
    /// フォーカスのコントロールの、キーを渡した符号。
    Pressed(Input),
    /// Enter のときの、フォーカスのコントロールの符号。
    Entered(Input),
    /// Enter のときの、DM_GETDEFID の答え。
    Chosen(Hwnd),
    /// Tab の移す先の符号。
    Tabbed(Shift),
    /// 矢印の移す先の、キーを渡した符号。
    Arrowed(Shift),
    /// 矢印の移す先の符号。
    Entering {
        /// 移し先。
        shift: Shift,
        /// BM_SETDONTCLICK を立てたか。
        quiet: bool,
    },
    /// 既定を移す先の符号。
    To(Shift),
    /// 既定を移す元の符号 (`code` は移す先の符号)。
    From {
        /// 移し先。
        shift: Shift,
        /// 移す先の符号。
        code: u32,
    },
    /// 一周の途中のコントロールの符号。
    Strip(Hwnd),
    /// スペースの文字の宛先の、キーを渡した符号。
    Typed,
    /// 移した後の DM_GETDEFID の答え。
    Settled,
    /// 押しボタンでない所へ移した後の、ダイアログの DM_GETDEFID の答え。
    Former(Hwnd),
    /// DM_GETDEFID の番号の押しボタンの符号。
    Regain(Hwnd),
    /// 一行の Edit への文字の宛先の、文字を渡した符号。
    Lettered(Input),
    /// DM_SETDEFID の移す先の符号。
    Retarget {
        /// 送り先のダイアログ。
        dialog: Hwnd,
        /// 移す先。
        to: Hwnd,
        /// 置く番号。
        id: u32,
    },
    /// DM_SETDEFID の元の、一周の後の符号。
    Restore(Hwnd),
    /// DM_SETDEFID の元の符号。
    Walk {
        /// 移す先。
        target: defid::Target,
        /// 元。
        old: Hwnd,
    },
}

/// 扱わない使い方。
pub(crate) fn refused(case: User32Case) -> Halt {
    Halt::Refused(case.into())
}

/// メッセージの引数の下の語。32 ビットに収まらなければ扱わない。
pub(crate) fn word(value: u64) -> Result<u32, Halt> {
    narrow(value).map_err(|_| refused(User32Case::DialogInputMessage))
}

/// `hwnd` へ値の引数で送り、答えを `follow` へ渡す二段。
pub(crate) const fn asked(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, follow: Follow) -> [Act; 2] {
    [Act::Ask { hwnd, message, wparam, lparam }, Act::Follow(follow)]
}

/// `input` のメッセージを渡して `hwnd` の符号を聞き、答えを `follow` へ渡す二段。
pub(crate) fn asked_key(hwnd: Hwnd, input: Input, follow: Follow) -> Result<[Act; 2], Halt> {
    let Input { message, msg, .. } = input;
    Ok(match msg {
        Some(msg) => asked(hwnd, WM_GETDLGCODE, word(message.wparam)?, msg, follow),
        None => [Act::AskKey { hwnd, key: KeyMsg::new(message)? }, Act::Follow(follow)],
    })
}

/// 値の引数で送る段。
pub(crate) const fn tell(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Act {
    Act::Send { hwnd, message, wparam, lparam }
}

/// メッセージをその宛先へ配る段。
///
/// # Errors
///
/// 32 ビットの語に収まらない引数。
pub(crate) fn dispatch(message: Msg) -> Result<Act, Halt> {
    Ok(tell(Hwnd(message.hwnd), message.message, word(message.wparam)?, word(message.lparam)?))
}

/// 既定の押しボタンを移す二段。
pub(crate) const fn shift_acts(shift: Shift) -> [Act; 2] {
    asked(shift.to, WM_GETDLGCODE, 0, 0, Follow::To(shift))
}
