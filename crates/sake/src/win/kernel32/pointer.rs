//! kernel32 の EncodePointer・DecodePointer (C のランタイムが関数の指し先を隠して持つ)。
//!
//! Windows 実機 (guest/pointer.golden) で測った形: 隠した値は、指し先とプロセスの cookie の排他的論理和を
//! cookie の下位 5 ビットだけ右へ回したもの。戻すのはその逆 (左へ回して cookie と排他的論理和)。どちらも
//! 最後のエラーを変えない。Windows の cookie はプロセスごとに乱数で決まるが、sake は実行が毎回同じになるよう
//! 決まった値を使う (ゲストは cookie の値に頼れない: 実機でも起動ごとに変わる)。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 指し先を隠す関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "EncodePointer", encode_pointer),
    api!(Kernel32, "DecodePointer", decode_pointer),
];

/// プロセスの cookie (sake の決まった値。下位 5 ビットの回す量は 13)。
const COOKIE: u32 = 0x6B2F_D04D;

/// 指し先を隠した値。
///
/// # 契約
/// - 後: (`pointer` ^ cookie) を cookie の下位 5 ビットだけ右へ回した値 @test(sake::guests pointer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 指し先はゲストの値で、u32 の全ての値をとる (隠した値も全ての値をとる)
#[flux_rs::sig(fn(u32) -> u32)]
const fn encode(pointer: u32) -> u32 {
    (pointer ^ COOKIE).rotate_right(COOKIE & 0x1F)
}

/// 隠した値を戻した指し先。
///
/// # 契約
/// - 後: `encoded` を cookie の下位 5 ビットだけ左へ回して cookie と排他的論理和をとった値 (`encode` の逆) @test(sake::guests pointer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 隠した値はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> u32)]
const fn decode(encoded: u32) -> u32 {
    encoded.rotate_left(COOKIE & 0x1F) ^ COOKIE
}

/// EncodePointer。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`encode`] の値を返す。最後のエラーは変えない @test(sake::guests pointer::the_default_host_matches_windows)
/// - 変える: なし
const fn encode_pointer(_ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Return(encode(pointer.get())))
}

/// DecodePointer。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`decode`] の値を返す。最後のエラーは変えない @test(sake::guests pointer::the_default_host_matches_windows)
/// - 変える: なし
const fn decode_pointer(_ctx: &mut Ctx<'_, '_, Kernel32>, (encoded,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Return(decode(encoded.get())))
}

#[cfg(kani)]
mod proofs;
