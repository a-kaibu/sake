//! oleaut32 の関数の途中の答え。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::concluded;
use sake_oleaut32_core::safearray::Fail;
use crate::Oleaut32;

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

/// 処理の途中で決まった終わり方。
pub(super) enum Stop {
    /// ゲストへの答え (失敗の HRESULT か access violation)。
    Answer(Reply),
    /// 実行の終わり。
    End(End),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// 失敗の HRESULT `code` で終わる。
pub(super) const fn failed(code: u32) -> Stop {
    Stop::Answer(Reply::Return(code))
}

/// 処理の答え `done` を API の答えにする。
pub(super) fn settled(done: Result<u32, Stop>) -> Result<Reply, End> {
    match done {
        Ok(value) => Ok(Reply::Return(value)),
        Err(Stop::Answer(reply)) => Ok(reply),
        Err(Stop::End(end)) => Err(end),
    }
}

/// core の途中の終わり `result` を、API `api` の終わり方にする。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、扱わない使い方と kome の失敗なら `End`
/// - 後: 値 @test(sake::guests varcmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Result<T, Fail>) -> Result<T, Stop>)]
pub(super) fn lift<T>(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, result: Result<T, Fail>) -> Result<T, Stop> {
    match result {
        Ok(value) => Ok(value),
        Err(Fail::Code(code)) => Err(failed(code)),
        Err(Fail::Halt(halt)) => Err(match concluded(ctx, api, Err(halt)) {
            Ok(reply) => Stop::Answer(reply),
            Err(end) => Stop::End(end),
        }),
    }
}
