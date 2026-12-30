//! 判定の結果と方法の戻りを、HRESULT や止まる理由にする。

use sake_winapi::step::Halt;

use crate::Refused;
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::refused;

#[cfg(test)]
mod tests;

/// core の判定が作れないと言った理由 `why` の HRESULT。
///
/// # 契約
/// - 拒む: 測っていない組は、その場合の名前で止まる
/// - 後: 引数の誤りは E_INVALIDARG、形式は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT、大きさは E_OUTOFMEMORY @test(sake_d2d1_core::answers::tests::refusals_have_their_codes)
pub(crate) fn hresult(why: Refused) -> Result<u32, Halt> {
    match why {
        Refused::Argument => Ok(E_INVALIDARG),
        Refused::PixelFormat => Ok(0x8898_2F80),
        Refused::Memory => Ok(0x8007_000E),
        Refused::Unmeasured(what) => Err(refused(D2d1Case::from(what))),
    }
}

/// DirectWrite の方法の答え `result` が成功か。
///
/// # 契約
/// - 拒む: 失敗した HRESULT は測っていない文字の描き方
/// - 後: 最上位のビットが立っていなければ `Ok` @test(sake_d2d1_core::answers::tests::only_the_top_bit_fails)
pub(crate) fn succeeded(result: u32) -> Result<(), Halt> {
    if result & 0x8000_0000 == 0 { Ok(()) } else { Err(refused(D2d1Case::UnmeasuredText)) }
}
