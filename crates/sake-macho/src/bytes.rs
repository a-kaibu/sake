//! ファイルの中の数と、頁の境。

/// 頁の大きさ。
pub const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

/// 位置 `at` の 32 ビット (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `at` から 4 バイトが外なら `None`
/// - 後: `at` の 32 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
pub(crate) fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..)?.first_chunk().map(|chunk| u32::from_le_bytes(*chunk))
}

/// 位置 `at` の 64 ビット (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `at` から 8 バイトが外なら `None`
/// - 後: `at` の 64 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す全関数 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u64>)]
pub(crate) fn long(bytes: &[u8], at: usize) -> Option<u64> {
    bytes.get(at..)?.first_chunk().map(|chunk| u64::from_le_bytes(*chunk))
}

/// バイト数を番地と同じ幅にする。
///
/// # 契約
/// - 拒む: 64 ビットに収まらなければ `None`
/// - 後: 同じ数
#[flux_rs::spec(fn(&[u8]) -> Option<u64>)]
pub(crate) fn length(bytes: &[u8]) -> Option<u64> {
    u64::try_from(bytes.len()).ok()
}

/// 番地を持つ頁の始まり。
///
/// # 契約
/// - 後: 番地以下で最も大きい頁の境 @kani(page_boundaries_are_the_nearest)
///
/// 篩型で絞らない: 番地はどの値でも (ビットを落とすだけ)
#[must_use]
#[flux_rs::spec(fn(u64) -> u64)]
pub const fn page_of(at: u64) -> u64 {
    at & !(PAGE - 1)
}

/// 番地以上の最初の頁の境。
///
/// # 契約
/// - 後: 番地以上で最も小さい頁の境。最後の頁の途中からは 0 へ回る (カーネルの計算と同じ) @kani(page_boundaries_are_the_nearest)
///
/// 篩型で絞らない: 番地はどの値でも (回る足し算で、桁あふれも決まった答え)
#[must_use]
#[flux_rs::spec(fn(u64) -> u64)]
pub const fn page_after(at: u64) -> u64 {
    page_of(at.wrapping_add(PAGE - 1))
}
