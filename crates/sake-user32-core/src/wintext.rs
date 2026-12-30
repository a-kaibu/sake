//! ウィンドウの題名を読み書きする関数の規則 (guest/wintext.golden・widewin.golden・othertext.golden)。
//!
//! 自分のスレッドのウィンドウへは WM_GETTEXT・WM_GETTEXTLENGTH を送り、手続きの答えを返す。既定の処理は覚えている題名を写す。

use kome::ThreadId;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Hwnd, Lresult, MessageNumber};
use sake_winapi::portable::MessageWparam;
use sake_winapi::guest::Va;
use sake_winapi::step::Ask;

use crate::cases::User32Case;

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// WM_SETTEXT。
pub const WM_SETTEXT: u32 = 0x000C;
/// WM_GETTEXT。
pub const WM_GETTEXT: u32 = 0x000D;
/// WM_GETTEXTLENGTH。
pub const WM_GETTEXTLENGTH: u32 = 0x000E;

/// 関数の見る、ウィンドウの文字種とタブ。
pub trait Roles {
    /// ウィンドウ `hwnd` の手続きの文字種。無いウィンドウは `None`。
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding>;

    /// `hwnd` が comctl32 のタブか (comctl32 はクラスを W で登録する)。
    fn tab(&self, hwnd: Hwnd) -> bool;
}

/// 題名の関数が、関数の外へ頼むこと。どちらの答えも、そのまま関数の答えになる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleAsk {
    /// 持ち主のスレッド `owner` のウィンドウ `hwnd` の手続きへ送る。
    Send {
        /// 送る関数の名前。
        api: &'static str,
        /// ウィンドウを作ったスレッド。
        owner: ThreadId,
        /// 送り先。
        hwnd: Hwnd,
        /// メッセージの番号。
        message: u32,
        /// WPARAM。
        wparam: u32,
        /// LPARAM。
        lparam: u32,
    },
    /// 別のスレッド `owner` のウィンドウの題名を `size` バイトの入れ物 `buffer` へ読む (`GetWindowTextA`)。
    ReadOther {
        /// ウィンドウを作ったスレッド。
        owner: ThreadId,
        /// 読むウィンドウ。
        hwnd: Hwnd,
        /// 呼んだ側の入れ物。
        buffer: Va,
        /// 入れ物の大きさ。
        size: u32,
    },
}

impl Ask for TitleAsk {
    type Reply = Lresult;
}

/// A 版と W 版の間で、wParam が `wparam` の `message` の中身が変わるか。ASCII の字の WM_CHAR は、どの ANSI コードページと
/// UTF-16 の間でも同じ値のままなので変わらない (guest/treeview.golden の typing)。
///
/// # 契約
/// - 後: ASCII の WM_CHAR は偽、他は [`carries_text`] @test(ascii_characters_convert_to_themselves)
#[must_use]
pub const fn converts(message: MessageNumber, wparam: MessageWparam) -> bool {
    carries_text(message.0) && !(message.0 == 0x0102 && wparam.0 < 0x80)
}

/// 文字か文字列 (か、その長さ) を運び、Windows が A 版と W 版の間で変えるメッセージか。
///
/// 当たるのは題名のメッセージ、作成の
/// CREATESTRUCT、WM_WININICHANGE と WM_DEVMODECHANGE の名前、文字の入力 (WM_KEYFIRST の中の WM_CHAR から
/// WM_SYSDEADCHAR まで)、WM_IME_CHAR、WM_USER より下のコントロールのメッセージの範囲 (Edit の 0x00B0〜、ComboBox の 0x0140〜、
/// ListBox の 0x0180〜)。
///
/// # 契約
/// - 後: 上のメッセージなら真 @kani(user_text_messages)
#[must_use]
pub const fn carries_text(message: u32) -> bool {
    matches!(
        message,
        WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | 0x0001 | 0x0081 | 0x001A | 0x001B | 0x0102 | 0x0103 | 0x0106 | 0x0107 | 0x0286
            | 0x00B0..=0x00DF | 0x0140..=0x016F | 0x0180..=0x01BF
    )
}

/// WM_GETTEXT の写しの長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 題名の単位の数。
    pub len: u32,
    /// 入れ物の大きさ (単位)。
    pub size: u32,
}

/// `len` 単位の題名を `size` 単位の入れ物へ写す WM_GETTEXT が、終わりの 0 の前に写す単位の数。
///
/// # 契約
/// - 拒む: `size` が 0 なら (何も書かない) `None`
/// - 後: A 版で `size` が負なら 0 (終わりの 0 だけを書く。guest/wintext.golden の direct.negative)、他は `size` を符号の無い数として min(`len`, `size` - 1) (W 版は負でも全て写す。guest/widewin.golden の text_negative) @kani(user_title_count)
#[must_use]
pub const fn title_count(encoding: Encoding, Room { len, size }: Room) -> Option<u32> {
    if size == 0 {
        return None;
    }
    if matches!(encoding, Encoding::Ansi) && size.cast_signed() < 0 {
        return Some(0);
    }
    let room = size.wrapping_sub(1);
    Some(if len < room { len } else { room })
}

/// ゲストへ渡す形の題名。
#[derive(Debug, PartialEq, Eq)]
pub enum Held {
    /// 既定の ANSI コードページのバイト。
    Ansi(Vec<u8>),
    /// UTF-16 の単位。
    Wide(Vec<u16>),
}

impl Held {
    /// 文字の単位 (A 版はバイト、W 版は UTF-16 の単位) の数。
    ///
    /// # 契約
    /// - 後: 並びの長さ @test(titles_copy_a_prefix_and_a_terminator)
    #[must_use]
    pub const fn units(&self) -> usize {
        match self {
            Self::Ansi(bytes) => bytes.len(),
            Self::Wide(units) => units.len(),
        }
    }

    /// 先頭の `count` 単位 (`count` は長さ以下) と終わりの 0 の、ゲストのメモリの形。
    ///
    /// # Errors
    ///
    /// 2 バイト文字を含む A 版の題名を切り詰める場合 (Windows で測っていない)。
    ///
    /// # 契約
    /// - 後: min(長さ, `count`) 単位と 0 一単位の小さい端のバイト @test(titles_copy_a_prefix_and_a_terminator)
    pub fn copied(&self, count: usize) -> Result<Vec<u8>, User32Case> {
        match self {
            Self::Ansi(bytes) => {
                if count != 0 && count < bytes.len() && !bytes.is_ascii() {
                    return Err(User32Case::TruncateDoubleByteTitle);
                }
                let mut copied: Vec<u8> = bytes.iter().copied().take(count).collect();
                copied.push(0);
                Ok(copied)
            }
            Self::Wide(units) => {
                let copied = units.iter().copied().take(count).chain([0]);
                Ok(copied.flat_map(u16::to_le_bytes).collect())
            }
        }
    }
}
