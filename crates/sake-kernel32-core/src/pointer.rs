//! kernel32 の EncodePointer・DecodePointer (C のランタイムが関数の指し先を隠して持つ)。
//!
//! Windows 実機 (guest/pointer.golden) で測った形: 隠した値は、指し先とプロセスの cookie の排他的論理和を
//! cookie の下位 5 ビットだけ右へ回したもの。戻すのはその逆 (左へ回して cookie と排他的論理和)。どちらも
//! 最後のエラーを変えない。Windows の cookie はプロセスごとに乱数で決まるが、sake は実行が毎回同じになるよう
//! 決まった値を使う (ゲストは cookie の値に頼れない: 実機でも起動ごとに変わる)。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::counts::Scrambled;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// プロセスの cookie (sake の決まった値。下位 5 ビットの回す量は 13)。
const COOKIE: u32 = 0x6B2F_D04D;

/// 指し先を隠した値。
///
/// # 契約
/// - 後: (`pointer` ^ cookie) を cookie の下位 5 ビットだけ右へ回した値 @test(sake::guests pointer::the_default_host_matches_windows)
const fn encode(pointer: u32) -> u32 {
    Scrambled { value: pointer, cookie: COOKIE }.encoded()
}

/// 隠した値を戻した指し先。
///
/// # 契約
/// - 後: `encoded` を cookie の下位 5 ビットだけ左へ回して cookie と排他的論理和をとった値 (`encode` の逆) @test(sake::guests pointer::the_default_host_matches_windows)
const fn decode(encoded: u32) -> u32 {
    Scrambled { value: encoded, cookie: COOKIE }.decoded()
}

/// `EncodePointer`: [`encode`] の値を返す。最後のエラーは変えない。
///
/// # Errors
/// 止まらない。
pub const fn encode_pointer(_: Guest<'_>, (pointer,): (Va,)) -> Result<Answer, Halt> {
    Ok(Answer::new(encode(pointer.get())))
}

/// `DecodePointer`: [`decode`] の値を返す。最後のエラーは変えない。
///
/// # Errors
/// 止まらない。
pub const fn decode_pointer(_: Guest<'_>, (encoded,): (Va,)) -> Result<Answer, Halt> {
    Ok(Answer::new(decode(encoded.get())))
}
