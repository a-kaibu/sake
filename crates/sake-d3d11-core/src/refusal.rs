//! 作れない説明に、関数が返す値。

use sake_winapi::step::Halt;

use crate::cases::D3d11CoreCase;
use crate::describe::{Refused, Unmeasured};

#[cfg(test)]
mod tests;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 拒み方 `refused` に返す値。
///
/// # 契約
/// - 拒む: 測っていない組
/// - 後: 説明の誤りは E_INVALIDARG、大きさが尽きれば E_OUTOFMEMORY @test(sake_d3d11_core::refusal::tests::only_measured_refusals_have_a_code) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn refusal(refused: Refused) -> Result<u32, Halt> {
    let case = match refused {
        Refused::Bad => return Ok(E_INVALIDARG),
        Refused::TooBig => return Ok(E_OUTOFMEMORY),
        Refused::Unmeasured(Unmeasured::BufferFlags) => D3d11CoreCase::BufferFlags,
        Refused::Unmeasured(Unmeasured::TextureFlags) => D3d11CoreCase::TextureFlags,
        Refused::Unmeasured(Unmeasured::VideoFormat) => D3d11CoreCase::VideoFormat,
        Refused::Unmeasured(Unmeasured::HugeTexture) => D3d11CoreCase::HugeTexture,
        Refused::Unmeasured(Unmeasured::SharedExponent) => D3d11CoreCase::SharedExponent,
        Refused::Unmeasured(Unmeasured::LayoutElements) => D3d11CoreCase::LayoutElements,
    };
    Err(Halt::Refused(case.into()))
}
