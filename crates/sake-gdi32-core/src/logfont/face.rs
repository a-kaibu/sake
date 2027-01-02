//! 名前の無い書体に選ぶ機械のフォントの面と、選ぶときに読む欄。

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SystemFace {
    /// ファイルの添字。
    pub file: usize,
    /// ファイルの中の面の添字。
    pub face: usize,
    /// 面を選んだ機械の既定の ANSI コードページ (文字集合と TEXTMETRIC の文字と形を決める)。
    pub code_page: CodePage,
    /// 面を選んだ訳。
    pub choice: Choice,
}

/// 機械のフォントの面を選んだ訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Choice {
    /// 頼んだ名前が面の名前。
    Named,
    /// 頼んだ名前がレジストリの FontSubstitutes の別名。
    Substituted,
    /// 頼んだ名前が、寸法は Tahoma で日本語の字をこの面につなぐ別名 MS Shell Dlg 2 (`ShellFont`)。
    Shell,
    /// 頼んだ名前の面が無く、文字集合で選んだ。
    Mapped,
}

/// 面を選ぶ、論理フォントの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// lfCharSet。
    pub charset: u8,
    /// lfPitchAndFamily。
    pub pitch_and_family: u8,
    /// lfWeight。
    pub weight: u32,
    /// lfItalic が 0 でないか。
    pub italic: bool,
}
