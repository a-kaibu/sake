//! `madvise` と `posix_madvise` の助言への答え (macOS 26 Intel、kikizake の組 dynamic)。

/// 知らない助言 (`EINVAL`)。
pub const INVALID: u8 = 22;
/// 受けない助言 (`ENOTSUP`、`MADV_PAGEOUT`)。
pub const NOT_SUPPORTED: u8 = 45;

/// 呼んだ関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// `madvise`
    Madvise,
    /// `posix_madvise`
    Posix,
}

/// 助言への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 受ける (番地の範囲は呼ぶ側が確かめる)。
    Accepted,
    /// 受けて、範囲の頁を 0 にする (`MADV_ZERO`)。
    Zeroes,
    /// errno で断る。
    Refused(u8),
    /// 確かめていない。
    Unmeasured,
}

/// `call` の助言 `advice` への答え。
///
/// # 契約
/// - 後: 測った番号は macOS と同じ、ほかは確かめていない @test(the_measured_advice_is_answered_as_macos_did)
#[must_use]
pub const fn answer(call: Call, advice: i32) -> Answer {
    match (call, advice) {
        (Call::Madvise, 0..=9) | (Call::Posix, 0..=7) => Answer::Accepted,
        (Call::Madvise, 10) => Answer::Refused(NOT_SUPPORTED),
        (Call::Madvise, 11) => Answer::Zeroes,
        (_, 99) => Answer::Refused(INVALID),
        _ => Answer::Unmeasured,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Answer, Call, answer};

    proptest! {
        #[test]
        fn the_measured_advice_is_answered_as_macos_did(advice: i32) {
            let posix = answer(Call::Posix, advice);
            let native = answer(Call::Madvise, advice);
            prop_assert_eq!(posix == Answer::Accepted, (0..=7).contains(&advice));
            prop_assert_eq!(native == Answer::Accepted, (0..=9).contains(&advice));
            prop_assert_eq!(native == Answer::Unmeasured, !(0..=11).contains(&advice) && advice != 99);
        }
    }
}
