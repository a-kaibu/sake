//! kernel32 の EncodePointer・DecodePointer (C のランタイムが関数の指し先を隠して持つ)。
//!
//! Windows 実機 (guest/pointer.golden) で測った形: 隠した値は、指し先とプロセスの cookie の排他的論理和を
//! cookie の下位 5 ビットだけ右へ回したもの。戻すのはその逆 (左へ回して cookie と排他的論理和)。どちらも
//! 最後のエラーを変えない。Windows の cookie はプロセスごとに乱数で決まるが、sake は実行が毎回同じになるよう
//! 決まった値を使う (ゲストは cookie の値に頼れない: 実機でも起動ごとに変わる)。
//!
//! 処理は [`sake_kernel32_core::pointer`] にある。

use sake::win::api::{Api, api};
use sake_kernel32_core::pointer::{decode_pointer, encode_pointer};

use crate::memory_of as memory;

/// 指し先を隠す関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "EncodePointer", pure(memory) encode_pointer),
    api!(Kernel32, "DecodePointer", pure(memory) decode_pointer),
];
