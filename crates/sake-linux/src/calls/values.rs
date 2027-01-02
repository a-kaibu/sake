//! 番号の幅、答えの数、一度に写す長さ。

use super::*;

/// `request` が sendfile なら、写す元の記述子。
///
/// # 契約
/// - 後: sendfile と sendfile64 の二つ目の引数、他は `None` @test(processes_behave_like_linux)
#[must_use]
pub(crate) const fn sent_from(abi: Abi, request: &Request) -> Option<i32> {
    match numbers::numbered(abi, request.number) {
        Some(Call::SendFile | Call::SendFile64) => {
            let [_, from, ..] = request.arguments;
            Some(low32(from).cast_signed())
        }
        Some(_) | None => None,
    }
}

/// レジスタへ戻す答え。
///
/// # 契約
/// - 後: 成功なら値、失敗なら errno の負の数 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
pub(super) fn answer(result: Result<u64, Errno>) -> u64 {
    match result {
        Ok(value) => value,
        Err(error) => u64::from(error.number()).wrapping_neg(),
    }
}

/// 16 ビットの識別。収まらない値は 65534 (overflowuid) になる。
///
/// # 契約
/// - 後: 16 ビットに収まれば同じ値、収まらなければ 65534 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
#[flux_rs::spec(fn(u32) -> u32{v: v <= 65535})]
pub(super) const fn narrow(id: u32) -> u32 {
    if id <= 0xFFFF { id } else { 65534 }
}

/// 16 ビットの識別の引数。上の半分は見ない。
///
/// # 契約
/// - 後: 下の 16 ビット。それが -1 なら 32 ビットの -1 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
pub(crate) const fn widen(id: u32) -> u32 {
    let low = id & 0xFFFF;
    if low == 0xFFFF { u32::MAX } else { low }
}

/// 一度に読み書きする長さ。
///
/// # 契約
/// - 後: `len` と、一度に読み書きできる上限の、小さい方 @test(sake-linux calls::tests::transfers_are_cut_at_the_limit)
pub(super) fn transfer(len: u64) -> usize {
    host_len(low32(len.min(u64::from(TRANSFER_LIMIT))))
}
