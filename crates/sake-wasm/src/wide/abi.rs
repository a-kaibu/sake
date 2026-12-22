//! 64 ビットの CPU のブロックとホストの約束: 状態の記憶 `env.state` の置き場所。
//!
//! 初めの部分はどの CPU でも同じで、その後に入口の状態の欄 (一つ 8 バイト) が [`super::Target::slot`] の順に並ぶ。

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
pub const SCRATCH_BYTES: u32 = 8;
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
