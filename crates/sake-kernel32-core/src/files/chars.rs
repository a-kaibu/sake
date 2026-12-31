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

/// 関数の版。
pub trait Form {
    /// 文字の形。
    const CHARS: Chars;
}

/// A 版。
#[derive(Clone, Copy, Debug)]
pub struct Ansi;

/// W 版。
#[derive(Clone, Copy, Debug)]
pub struct Wide;

impl Form for Ansi {
    const CHARS: Chars = Chars::Ansi;
}

impl Form for Wide {
    const CHARS: Chars = Chars::Wide;
}
