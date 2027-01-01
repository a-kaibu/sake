//! アクセラレータ: 表の覚え ([`Accels`])、表の関数 ([`calls`])、行の読み書き ([`rows`])、キーの合い方 ([`keys`])、合った番号をメニューから
//! 探して送る段 ([`route`])。
//!
//! 表の関数は全て Windows 実機 (guest/accel.golden・accelmake.golden、日本語版は accelmake.ja-golden) で測った:
//! - 表の文字の行は UTF-16 のキーを持つ。W の関数はキーをそのまま読み書きし、A の関数は作るときに下位のバイトだけを ANSI の一バイトとして
//!   読み ([`rows::ansi_unit`])、写すときに ANSI のバイトへ戻す ([`rows::ansi_key`])。仮想キーの行はどちらも変えない。
//! - 表の終わりの印 (fVirt の 0x80) と、fVirt の次の詰め物のバイトは残らない (写した詰め物は 0)。
//! - 作った表は作るたびに別のハンドルで、一度の DestroyAcceleratorTable で消える。資源の表は (モジュール, 名前) ごとに一つのハンドルで、
//!   読んだ回数だけ消して初めて消え (それまでは FALSE で、最後のエラーは変わらない)、その後に読むと新しいハンドルになる。

pub mod calls;
pub mod keys;
pub mod load;
pub mod route;
pub mod translate;
pub mod rows;
mod table;
#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

pub use self::table::{Accels, Dropped};
use sake_save::Save;

/// 行の印: 仮想キー (FVIRTKEY)。
pub const FVIRTKEY: u8 = 0x01;
/// 行の印: Shift (FSHIFT)。
pub const FSHIFT: u8 = 0x04;
/// 行の印: Ctrl (FCONTROL)。
pub const FCONTROL: u8 = 0x08;
/// 行の印: Alt (FALT)。
pub const FALT: u8 = 0x10;

/// アクセラレータの一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Row {
    /// FVIRTKEY・FNOINVERT・FSHIFT・FCONTROL・FALT の組 (終わりの印を除く)。
    pub flags: u8,
    /// 仮想キーか UTF-16 の文字。
    pub key: u16,
    /// WM_COMMAND の番号。
    pub cmd: u16,
}
