//! 環境変数を読み書き・展開する関数。
//!
//! `GetEnvironmentVariableA`・`SetEnvironmentVariableA` と、その W の版、`ExpandEnvironmentStringsA`・`W`。
//! Windows 実機 (guest/wideenv.golden の env.*) で測った規則は、W の版も A の版と同じで、大きさと長さを単位で数える。
//! 足りない入れ物の先頭に 0 を書くところだけが違う (ANSI の関数は何も書かない)。

pub mod copies;
mod expand;
mod narrow;
mod wide;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::guest::Guest;

use super::Environment;
use crate::codepage::CodePage;

pub use expand::expand_environment_strings_a;
pub use narrow::{get_environment_variable_a, set_environment_variable_a};
pub use wide::{expand_environment_strings_w, get_environment_variable_w, set_environment_variable_w};

/// 名前と値の長さの上限 (Windows の環境変数の上限、0 を含まない)。
const MAX_TEXT: usize = 32_767;

/// 環境変数の関数の借りる状態。
pub struct Variables<'a> {
    /// プロセスの環境。
    pub environment: &'a mut Environment,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 空の名前か先頭の後に = のある名前か。先頭の = は "=C:" などの隠れた変数の名前。
fn bad_name<T: PartialEq + Copy>(name: &[T], equals: T) -> bool {
    name.is_empty() || name.iter().skip(1).any(|&unit| unit == equals)
}
