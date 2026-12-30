//! `NCryptDeriveKey` の引数の並び (NCryptBufferDesc) を読む。

use sake::end::End;
use sake::guest::Va;
use sake::win::args::Capacity;
use sake::win::ctx::Ctx;
use sake::win::portable::BufferListAt;
use sake_cng_core::ncrypt::agreement::Parameter;

use super::Ncrypt;
use crate::cng_guest::{Refusal, bytes_at, pointer_at, pointers, word_at};

/// NCryptBufferDesc `at` の中身。NULL なら空。
///
/// # 契約
/// - 拒む: 読めないもの、64 を超える数は `Unsupported`
/// - 後: 並びの順の種類と中身 @test(sake::guests ncryptecdh::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(super) fn parameters_at(ctx: &mut Ctx<'_, '_, Ncrypt>, unmeasured: Refusal, list: BufferListAt) -> Result<Vec<Parameter>, End> {
    let (at, width) = (list.at(), list.width());
    let mut parameters = Vec::new();
    if at.get() == 0 {
        return Ok(parameters);
    }
    let count = word_at(ctx, unmeasured, Va::new(at.get().wrapping_add(4)))?;
    if count > PARAMETER_LIMIT {
        return Err(unmeasured.end());
    }
    let mut buffer = pointer_at(ctx, unmeasured, Va::new(at.get().wrapping_add(8)), width)?.get();
    for _ in 0..count {
        let length = Capacity(word_at(ctx, unmeasured, Va::new(buffer))?);
        let kind = word_at(ctx, unmeasured, Va::new(buffer.wrapping_add(4)))?;
        let value = pointer_at(ctx, unmeasured, Va::new(buffer.wrapping_add(8)), width)?;
        parameters.push(Parameter { kind, value: bytes_at(ctx, unmeasured, value, length)? });
        buffer = pointers(width).after_buffer(buffer);
    }
    Ok(parameters)
}

/// 読む NCryptBuffer の数の上限。
const PARAMETER_LIMIT: u32 = 64;
