//! ウィンドウの手続きの重ね掛け (`SetWindowSubclass`・`GetWindowSubclass`・`RemoveWindowSubclass`・`DefSubclassProc`)。
//!
//! 最初に足すとウィンドウの手続きを自分の入口 ([`SubclassProc`]) に差し替え、元の手続きを覚える。メッセージが来ると、新しく足した
//! 手続きから順に `DefSubclassProc` で呼び、終わりに元の手続きを呼ぶ (Windows 実機 guest/subclass.golden)。全て外すと元の手続きに戻し、
//! `WM_NCDESTROY` が元の手続きから戻ると記録を捨てる。
//!
//! x64 のプロセスの手続きには WPARAM と LPARAM をそのまま渡す。次が 32 ビットの手続き (組み込みのコントロール) で、LPARAM の指す
//! 構造体の形が幅で変わるなら、32 ビットの写しを渡して戻ったら書き戻す。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Returned;
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Ask, Halt};
use sake_winapi::word::Word;

use super::Chain;

mod delivering;
mod registering;
#[cfg(test)]
mod tests;

pub use delivering::{Arriving, DefSubclassProc, Delivering, SubclassProc};
pub use registering::{RemoveWindowSubclass, Removing, SetWindowSubclass, Setting, get_window_subclass};

/// Win32 の TRUE。
const TRUE: u32 = 1;
/// Win32 の FALSE。
const FALSE: u32 = 0;

/// 手続きを重ねたウィンドウ。
#[derive(Debug, Save)]
pub struct Subclassed {
    /// 元の手続き。
    pub old: u32,
    /// 重ねた手続き。
    pub chain: Chain,
    /// 呼んでいる途中の手続きの番号 (内側が後ろ)。
    pub running: Vec<u32>,
}

/// 重ね掛けの関数の借りるもの。
pub struct Subclasses<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 手続きを重ねたウィンドウ。
    pub windows: &'a mut BTreeMap<Hwnd, Subclassed>,
}

/// メッセージ一つ (続きに書ける形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sent {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    number: u32,
    wparam: u64,
    lparam: u64,
    wide: bool,
}

impl Sent {
    /// 呼ばれた引数のメッセージ。
    #[must_use]
    pub fn new((hwnd, message, wparam, lparam): (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Self {
        Self { hwnd, number: message.0, wparam: wparam.0, lparam: lparam.value, wide: lparam.width == Word::Wide }
    }

    /// メッセージの番号。
    #[must_use]
    pub const fn number(self) -> MessageNumber {
        MessageNumber(self.number)
    }

    /// WPARAM。
    #[must_use]
    pub const fn wparam(self) -> MessageWparam {
        MessageWparam(self.wparam)
    }

    /// LPARAM。
    #[must_use]
    pub const fn lparam(self) -> ProcedureLparam {
        ProcedureLparam { value: self.lparam, width: if self.wide { Word::Wide } else { Word::Narrow } }
    }
}

/// 重ね掛けの関数の頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 引数が次の手続きへ渡せるか確かめる。渡せなければ関数はそこで終わる。答えは [`Told::Passed`]。
    Pass(Sent),
    /// 手続き `target` を呼ぶ。`link` は重ねた手続きの番号と値 (元の手続きには無い)。答えは [`Told::Returned`]。
    Call {
        /// 呼ぶ手続き。
        target: u32,
        /// メッセージ。
        sent: Sent,
        /// 重ねた手続きに足す引数。
        link: Option<(u64, u64)>,
    },
    /// 32 ビットの手続きが読み書きした写し `bytes` を、64 ビットの構造体へ書き戻す。答えは [`Told::Written`]。
    WriteBack {
        /// 写したメッセージ。
        sent: Sent,
        /// 写し。
        bytes: Vec<u8>,
    },
    /// 呼んだスレッドの持つウィンドウか。答えは [`Told::Own`]。
    Own(Hwnd),
    /// ウィンドウの手続きを重ね掛けの手続きに差し替える。答えは [`Told::Old`]。
    Replace(Hwnd),
    /// 手続きが重ね掛けの手続きのままなら `old` に戻す。答えは [`Told::Restored`]。
    Restore {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 元の手続き。
        old: u32,
    },
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// 引数は渡せる。
    Passed,
    /// 手続きの戻り。
    Returned(Returned),
    /// 書き戻した。
    Written,
    /// 呼んだスレッドの持つウィンドウか。
    Own(bool),
    /// 差し替える前の手続き (ウィンドウが無ければ `None`)。
    Old(Option<u32>),
    /// 戻したかウィンドウが無いか。
    Restored(bool),
}

impl Ask for Request {
    type Reply = Told;
}

/// 頼みと違う答えが届いた。
const fn mismatched() -> Halt {
    Halt::Broken(sake_core::end::Broken::State("重ね掛けの頼みと違う答えが届いた"))
}

impl Subclasses<'_> {
    /// 全て外れて呼んでいる途中でもなければ、元の手続きに戻す頼み。後から手続きを差し替えられていれば、記録を残して元の手続きへ
    /// 渡し続ける。
    fn releasing(&self, hwnd: Hwnd) -> Option<Request> {
        self.windows.get(&hwnd).filter(|record| record.chain.is_empty() && record.running.is_empty()).map(|record| Request::Restore { hwnd, old: record.old })
    }
}
