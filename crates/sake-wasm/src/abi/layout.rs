//! 状態の記憶の中の欄の位置。

use super::{LINK_SLOTS, LINK_TAGS, STATE_PAGES};

/// 汎用レジスタ 8 つ (`Reg::ALL` の順、4 バイトずつ)。
pub const REGS: u32 = 0;

/// EIP。
pub const EIP: u32 = 32;

/// EFLAGS。
pub const FLAGS: u32 = 36;

/// FS の基底。
pub const FS_BASE: u32 = 40;

/// GS の基底。
pub const GS_BASE: u32 = 44;

/// 基本の段のブロックが実行した命令の数 (8 バイト)。
pub const BASELINE_STEPS: u32 = 48;

/// トラップの種類 ([`trap_code`])。
pub const TRAP_KIND: u32 = 56;

/// トラップの付随の値。
pub const TRAP_VALUE: u32 = 60;

/// メモリとの受け渡しの領域 ([`SCRATCH_BYTES`] バイト)。
pub const SCRATCH: u32 = 64;

/// 受け渡しの領域の大きさ (PUSHAD・POPAD の 32 バイト)。
pub const SCRATCH_BYTES: u32 = 32;

/// 遅い経路で答えた後に、その頁を速い経路の表に載せるアクセスの長さ: ブロックが速い経路で引く長さ (1・2・4 バイトと、
/// SSE と x87 の 8・10・16 バイト、128 ビットのレジスタ二つの 32 バイト)。他の長さ (実行器が import で読み書きする列など) は速い経路から外れて来たのではない。
///
/// # 契約
/// - 後: 1・2・4・8・10・16・32 なら真 @test(an_sse_loop_over_data_takes_the_fast_path)
#[must_use]
pub const fn fills(len: usize) -> bool {
    matches!(len, 1 | 2 | 4 | 8 | 10 | 16 | 32)
}

// 直に読み書きする長さは全て表に載る (載らない長さは毎回遅い経路を通る)。
const _: () = {
    use sake_ssa::ir::Span;
    assert!(matches!((Span::Eight.bytes(), Span::Ten.bytes(), Span::Sixteen.bytes()), (8, 10, 16)) && fills(8) && fills(10) && fills(16), "まとめて読み書きする長さが表に載らない");
};

/// いま走っているブロックの先頭の EIP。ブロックは入口で書く。つないだブロックへ移った後の書き込みは、
/// ホストがこの値で実行中のブロックの命令を引いて照らす ([`Stored::of`])。
pub const RUNNING: u32 = 96;

const _: () = assert!(RUNNING == SCRATCH + SCRATCH_BYTES, "受け渡しの領域のすぐ後");

/// 速い経路の表 ([`sake_guestmem::tlb::TLB_SLOTS`] 項目) の先頭の、`env.guest` の中の番地。ホストが呼び出しごとに書く
/// ([`Bases`])。
pub const TLB_BASE: u32 = 100;

/// ゲストのメモリの領域の先頭の、`env.guest` の中の番地。ホストが呼び出しごとに書く ([`Bases`])。
pub const REGION_BASE: u32 = 104;

const _: () = assert!(TLB_BASE == RUNNING + 4 && REGION_BASE == TLB_BASE + 4, "RUNNING の後に並べる");

/// 最適化の段のブロックが実行した命令の数 (8 バイト)。ホストは 0 にしてから呼ぶ。
pub const OPTIMIZED_STEPS: u32 = 112;

const _: () = assert!(OPTIMIZED_STEPS >= REGION_BASE + 4 && OPTIMIZED_STEPS.is_multiple_of(8), "REGION_BASE の後の 8 バイトの境");

/// 遅延したフラグの演算の番号 ([`sake_ssa::ir::LazyOp::code`])。
///
/// 0 なら EFLAGS は [`FLAGS`] そのもの。
/// 0 でなければ、EFLAGS は [`FLAGS`] の演算が決めないビットと、演算 ([`LAZY_A`]・[`LAZY_B`] が引数) の
/// 状態フラグを合わせた値 ([`sake_ssa::ir::LazyOp::apply`])。最適化の段のブロックは、EFLAGS を作らずに
/// 演算と引数を置き、読むブロックが入口で作る (`env.flags`、[`crate::chain`])。ホストは [`decode`] で作る。
pub const LAZY_OP: u32 = OPTIMIZED_STEPS + 8;

/// 遅延したフラグの一つ目の引数。
pub const LAZY_A: u32 = LAZY_OP + 4;

/// 遅延したフラグの二つ目の引数。
pub const LAZY_B: u32 = LAZY_A + 4;

/// MXCSR。SSE の命令を行う最適化の段のブロックが読み、例外のフラグが変わりうる計算では参照実行器へ抜ける。
pub const MXCSR: u32 = LAZY_B + 4;

/// XMM0 (16 バイトごとに XMM0 から XMM7、欄はリトルエンディアン)。最適化の段のブロックはここを直に読み書きする。
pub const XMM: u32 = MXCSR + 12;

const _: () = assert!(XMM.is_multiple_of(16), "XMM は 16 バイトの境");

/// x87 の状態 ([`X87_LEN`] バイト)。初めに物理的なレジスタ R0 から R7 (16 バイトごとに、仮数 8 バイトと符号・指数 2 バイト。
/// [`X87_F64`] のビットが立つレジスタは初めの 8 バイトが倍精度のビット)、その後に [`X87_TOP`] から [`X87_F64`] の欄。x87 の命令を行う最適化の段のブロックがここを直に読み書きする。
pub const X87: u32 = XMM + 8 * 16;

/// TOP (下位 3 ビット)。
pub const X87_TOP: u32 = X87 + 8 * 16;

/// 空きの印 (ビット i が R(i))。
pub const X87_EMPTY: u32 = X87_TOP + 4;

/// 状態語の持つビット (例外・SF・条件の符号。TOP・ES・B は除く。C1 は [`X87_C1`] が 0 のときだけ意味がある)。
pub const X87_STATUS: u32 = X87_EMPTY + 4;

/// 制御語。
pub const X87_CONTROL: u32 = X87_STATUS + 4;

/// FIP。
pub const X87_IP: u32 = X87_CONTROL + 4;

/// 遅延した C1 の演算の番号 ([`sake_cpu::fpu::LazyC1::code`])。
///
/// 0 なら C1 は [`X87_STATUS`] のビット。0 でなければ、C1 は
/// 演算を [`X87_C1_A`]・[`X87_C1_B`] (倍精度のビット) に施した参照実行器の丸めが切り上げたか ([`sake_cpu::fpu::LazyC1::up`])。
/// 最適化の段のブロックは C1 を作らずに演算と値を置き、ホストが [`decode_x87`] で作る。
pub const X87_C1: u32 = X87_IP + 4;

/// 遅延した C1 の一つ目の値 (8 バイト)。
pub const X87_C1_A: u32 = X87_C1 + 4;

/// 遅延した C1 の二つ目の値 (8 バイト)。
pub const X87_C1_B: u32 = X87_C1_A + 8;

const _: () = assert!(X87_C1_A.is_multiple_of(8), "倍精度の値は 8 バイトの境");

/// 倍精度で持つ物理的なレジスタの印 (ビット i が R(i))。
///
/// ビットが立つレジスタは、16 バイトの初めの 8 バイトが値を正確に表す倍精度のビットで、符号・指数の 2 バイトは意味を持たない。
/// 最適化の段のブロックは値を倍精度で持つので、入口と抜け道で 80 ビットの形と行き来せずに倍精度のまま読み書きする。
/// ホストは [`encode_x87`] で倍精度に正確に収まる値 (0 か倍精度の正規化数) を倍精度で置き、[`decode_x87`] で 80 ビットに戻す。
pub const X87_F64: u32 = X87_C1_B + 8;

/// 状態の記憶の大きさ。
pub const STATE_BYTES: u32 = X87_F64 + 4;

/// 状態の記憶の大きさ (ホストの配列の長さ)。
pub const STATE_LEN: usize = 444;

const _: () = assert!(STATE_BYTES == 444, "STATE_LEN と同じにする");

/// 整数の部分 (MXCSR の手前まで) のバイト数。
pub const INTEGER_LEN: usize = 132;

const _: () = assert!(MXCSR == 132, "INTEGER_LEN と同じにする");

/// MXCSR から x87 の手前までの SIMD の部分のバイト数。
pub const SIMD_LEN: usize = 140;

const _: () = assert!(X87 == MXCSR + 140, "SIMD_LEN と同じにする");

/// SIMD の部分の中の XMM0 から XMM7 の範囲 (128 バイト)。
pub(super) const XMM_RANGE: core::ops::Range<usize> = 12..SIMD_LEN;

const _: () = assert!(XMM == MXCSR + 12 && X87 == XMM + 128, "XMM_RANGE と同じにする");

/// x87 の部分のバイト数。
pub const X87_LEN: usize = STATE_LEN - INTEGER_LEN - SIMD_LEN;

const _: () = assert!(X87_LEN == 172 && STATE_BYTES == X87 + 172, "x87 は状態の記憶の終わりまで");

const _: () = assert!(LINK_SLOTS.is_power_of_two(), "欄の番号はハッシュの上のビット");

const _: () = assert!(LINK_TAGS >= STATE_BYTES && LINK_TAGS + LINK_SLOTS * 4 <= STATE_PAGES * 65536, "印は状態の記憶に収める");

/// 64 ビットの番地のつなぎの表の欄の印 (8 バイトずつ、[`crate::wide::abi`] の状態の記憶の中) の終わり。
const _: () = assert!(LINK_TAGS + LINK_SLOTS * 8 <= STATE_PAGES * 65536, "64 ビットの印も状態の記憶に収める");
