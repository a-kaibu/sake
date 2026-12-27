//! 地域 (ロケール) の関数の処理。
pub mod info;
pub mod named;
pub mod numbers;
pub mod threads;

#[cfg(test)]
mod tests;

use sake_winapi::guest::Guest;
use sake_core::end::Broken;
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::locale::{Accepted, ThreadLocale};

/// 地域の関数の借りる状態。
pub struct Localed<'a> {
    /// 実行の設定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだスレッドに設定した地域 (スレッドの記録が無ければ `None`)。
    pub own: Option<&'a mut Option<ThreadLocale>>,
    /// 一度正しいと答えた地域の名前。
    pub accepted: &'a mut Accepted,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止める。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// あり得ない状態で止める。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// UTF-16 の単位を小さい端のバイトにする。
fn le_units(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}
