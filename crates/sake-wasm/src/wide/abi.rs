//! 64 ビットの CPU のブロックとホストの約束: 状態の記憶 `env.state` の置き場所。
//!
//! 初めの部分はどの CPU でも同じで、その後に入口の状態の欄 (一つ 8 バイト) が [`super::Target::slot`] の順に並ぶ。

use sake_ssa::isa::LazyFlags;

use crate::abi::Bases;

/// 次の命令の番地 (8 バイト)。ブロックは返るか次のブロックへ移る直前にだけ書くので、走っている間はそのブロックの先頭の番地である
/// (ホストが前もって入口の番地を書く)。書き込みを受けたホストは、これで命令のバイトの書き換えを見つける。
pub const NEXT: u32 = 0;
/// ブロックが実行した命令の数 (8 バイト)。ホストは 0 にしてから呼ぶ。
pub const STEPS: u32 = 8;
/// 遅延したフラグの一つ目の引数 (8 バイト)。
pub const LAZY_A: u32 = 16;
/// 遅延したフラグの二つ目の引数 (8 バイト)。
pub const LAZY_B: u32 = 24;
/// 遅延したフラグの演算の番号 (4 バイト)。0 ならフラグの欄の値そのもの。
pub const LAZY_OP: u32 = 32;
/// 速い経路の表の先頭の、`env.guest` の中の番地 (4 バイト)。
pub const TLB_BASE: u32 = 36;
/// ゲストのメモリの領域の先頭の、`env.guest` の中の番地 (4 バイト)。
pub const REGION_BASE: u32 = 40;
/// メモリとの受け渡しの領域 ([`SCRATCH_BYTES`] バイト)。
pub const SCRATCH: u32 = 48;
/// 受け渡しの領域の大きさ。
pub const SCRATCH_BYTES: u32 = 32;
/// 入口の状態の最初の欄。
pub const SLOTS: u32 = SCRATCH + SCRATCH_BYTES;
const _: () = assert!(REGION_BASE + 4 <= SCRATCH && SLOTS.is_multiple_of(8), "欄は重ならず、8 バイトの境に並ぶ");

/// 番号 `index` の入口の状態の欄の位置。
///
/// # 契約
/// - 後: SLOTS + 8 × `index` @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 欄の数は CPU の種類ごとに違う
#[must_use]
#[flux_rs::spec(fn(u32) -> u32)]
pub const fn slot(index: u32) -> u32 {
    SLOTS.saturating_add(index.saturating_mul(8))
}

/// 状態の記憶の `offset` から 8 バイトの整数。
///
/// # 契約
/// - 拒む: 範囲が記憶の外なら `None`
/// - 後: リトルエンディアンの 8 バイト
///
/// 篩型で絞らない: 位置はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u64>)]
pub(super) fn word(bytes: &[u8], offset: u32) -> Option<u64> {
    let at = usize::try_from(offset).ok()?;
    bytes.get(at..)?.first_chunk::<8>().map(|word| u64::from_le_bytes(*word))
}

/// 状態の記憶の `offset` から 16 バイトの整数。
///
/// # 契約
/// - 拒む: 範囲が記憶の外なら `None`
/// - 後: リトルエンディアンの 16 バイト
///
/// 篩型で絞らない: 位置はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u128>)]
pub(super) fn vector(bytes: &[u8], offset: u32) -> Option<u128> {
    let at = usize::try_from(offset).ok()?;
    bytes.get(at..)?.first_chunk::<16>().map(|vector| u128::from_le_bytes(*vector))
}

/// 状態の記憶の `offset` へ `data` を書く。
///
/// # 契約
/// - 後: 範囲が記憶の中なら `data` を書く。外なら何もしない
/// - 変える: bytes
///
/// 篩型で絞らない: 位置はどの値でも (外なら何もしない)
#[flux_rs::spec(fn(&mut [u8], u32, &[u8]) -> ())]
pub(super) fn put(bytes: &mut [u8], offset: u32, data: &[u8]) {
    let range = usize::try_from(offset).ok().and_then(|at| at.checked_add(data.len()).map(|end| at..end));
    if let Some(slot) = range.and_then(|range| bytes.get_mut(range)) {
        slot.copy_from_slice(data);
    }
}

/// 全て 0 の状態の記憶の、どの CPU でも同じ部分を書く。
///
/// # 契約
/// - 後: 次の命令の番地と、速い経路の表と領域の先頭を書く
/// - 変える: bytes
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(&mut [u8], u64, Bases) -> ())]
pub(super) fn begin(bytes: &mut [u8], next: u64, bases: Bases) {
    put(bytes, NEXT, &next.to_le_bytes());
    put(bytes, TLB_BASE, &bases.tlb.to_le_bytes());
    put(bytes, REGION_BASE, &bases.region.to_le_bytes());
}

/// 欄 `index` のフラグ (遅延していれば作る)。
///
/// # 契約
/// - 拒む: 遅延したフラグの演算の番号が知らないものか、フラグが 32 ビットに収まらなければ `None`
/// - 後: フラグの値 @test(an_unknown_lazy_code_changes_nothing)
///
/// 篩型で絞らない: 欄の番号はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u32>)]
pub(super) fn flags<O: LazyFlags>(bytes: &[u8], index: u32) -> Option<u32> {
    let stored = u32::try_from(word(bytes, slot(index))?).ok()?;
    // 番号の欄の後の 4 バイトは表の先頭。
    match u32::try_from(word(bytes, LAZY_OP)? & u64::from(u32::MAX)).ok()? {
        0 => Some(stored),
        code => Some(O::from_code(code)?.flags(word(bytes, LAZY_A)?, word(bytes, LAZY_B)?, stored)),
    }
}
