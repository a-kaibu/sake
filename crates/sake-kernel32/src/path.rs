//! Win32 のファイル名から、記憶域の根からの道筋を作る。
//!
//! 扱うのは、現在のディレクトリからの相対名と `C:\` からの絶対名である。名前のバイトは既定の ANSI
//! コードページで読む: 932 では Shift_JIS の文字にし (2 バイト目の 0x5C は区切りでない)、1252 では
//! ASCII だけを扱う。932 の読み方は日本語版 Windows 実機の出力 (guest/sjispath.ja-golden) に合わせる:
//! 変換できない組は MultiByteToWideChar のフラグ無しと同じ U+30FB に置き換え、名前の終わりの先頭の
//! バイトだけの文字は捨てる。
//! ドライブは `C:` だけで、`C:\` が記憶域の根に対応する。相対名と `C:名前` (現在のディレクトリは常に C: に
//! あるので、ドライブごとの現在のディレクトリは現在のディレクトリ) は現在のディレクトリ (SetCurrentDirectoryA で
//! 移る。始めは `C:\`) から読む (guest/curdir.golden)。それ以外の形は、エラーコードが
//! 決まっているものはそれを、決めていないものは対応範囲の外であることを返す。
//!
//! 読み方は [`sake::win::kernel32::path`] にある。

pub use sake::win::kernel32::path::{Search, absent_device, current_name, current_units, encode_name, encode_units, ntfs_order, resolve_wide, search, search_units, terminated};
pub(super) use sake::win::kernel32::path::answer_units;
