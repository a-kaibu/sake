//! IUnknown の参照の数の数え方。

/// 参照を一つ減らした後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// まだ参照が残る (残りの数)。
    Left(core::num::NonZeroU32),
    /// 最後の参照だった: オブジェクトを消す。
    Last,
}

/// `refs` 個の参照に一つ足した後 (IUnknown::AddRef の数え方)。
///
/// # 契約
/// - 拒む: u32 の上限を越えるなら `None`
/// - 後: 一つ増えた数。[`released`] で元に戻る @test(sake::guests dinput8::the_default_host_matches_windows) @kani(ole_reference_added)
#[must_use]
pub const fn added(refs: u32) -> Option<u32> {
    refs.checked_add(1)
}

/// `refs` 個の参照から一つ減らした後 (IUnknown::Release の数え方)。
///
/// # 契約
/// - 後: 0 なら None、1 なら最後、他は一つ減らした残り @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub const fn released(refs: u32) -> Option<Released> {
    match refs.checked_sub(1) {
        None => None,
        Some(left) => match core::num::NonZeroU32::new(left) {
            Some(left) => Some(Released::Left(left)),
            None => Some(Released::Last),
        },
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
