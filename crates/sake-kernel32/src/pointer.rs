//! kernel32 の EncodePointer・DecodePointer (C のランタイムが関数の指し先を隠して持つ)。
//!
//! Windows 実機 (guest/pointer.golden) で測った形: 隠した値は、指し先とプロセスの cookie の排他的論理和を
//! cookie の下位 5 ビットだけ右へ回したもの。戻すのはその逆 (左へ回して cookie と排他的論理和)。どちらも
//! 最後のエラーを変えない。Windows の cookie はプロセスごとに乱数で決まるが、sake は実行が毎回同じになるよう
//! 決まった値を使う (ゲストは cookie の値に頼れない: 実機でも起動ごとに変わる)。

use sake_kernel32_core::counts::Scrambled;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;

/// 指し先を隠す関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "EncodePointer", portable encode_pointer),
    api!(Kernel32, "DecodePointer", portable decode_pointer),
];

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

/// EncodePointer。
///
/// # 契約
/// - 後: [`encode`] の値を返す。最後のエラーは変えない @test(sake::guests pointer::the_default_host_matches_windows)
const fn encode_pointer(_ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Return(encode(pointer.get())))
}

/// DecodePointer。
///
/// # 契約
/// - 後: [`decode`] の値を返す。最後のエラーは変えない @test(sake::guests pointer::the_default_host_matches_windows)
const fn decode_pointer(_ctx: &mut Ctx<'_, '_, Kernel32>, (encoded,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Return(decode(encoded.get())))
}

#[cfg(kani)]
mod proofs;
