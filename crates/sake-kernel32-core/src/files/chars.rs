//! A 版と W 版の関数の名前の文字の形。

use sake_save::Save;

/// 名前の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Chars {
    /// 既定の ANSI コードページのバイト (A 版の関数)。
    Ansi,
    /// UTF-16 (W 版の関数)。
    Wide,
}
