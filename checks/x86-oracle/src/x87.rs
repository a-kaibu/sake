//! 32 ビットと 64 ビットの差分試験が共に使う、x87 の結果の比べ方。

use sake_cpu::f80::F80;
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::x87::X87;

use crate::traced::X87State;

/// 命令 `op` の後の二つの状態が同じか。`pointers` でなければ、FOP・FIP・FDP は比べない。
#[must_use]
pub fn agree(op: Option<X87>, pointers: bool, ours: &X87State, theirs: &X87State) -> bool {
    let near = op.is_some_and(transcendental);
    // 値が一つ分ずれたレジスタは、空きでなければ中身だけが違う (縮めたタグは空きかどうかだけ)。
    let same = |(a, b): (&[u8; 10], &[u8; 10])| a == b || near && within_an_ulp(a, b);
    let status = |state: &X87State| op.map_or(state.status, |op| comparable_status(op, state.status));
    let last = |state: &X87State| pointers.then_some((state.opcode, state.ip, state.data));
    ours.control == theirs.control
        && status(ours) == status(theirs)
        && ours.tags == theirs.tags
        && last(ours) == last(theirs)
        && ours.stack.iter().zip(&theirs.stack).all(same)
}

/// FOP・FDP を、隠していない例外のときだけ書く CPU か (新しい Intel。参照実行器が倣う形)。ほかの CPU は命令のたびに書く。
#[must_use]
pub fn keeps_pointers() -> bool {
    /// CPUID の番号 7 の EBX の FDP_EXCPTN_ONLY。
    const ONLY_ON_EXCEPTIONS: u32 = 1 << 6;
    std::arch::x86_64::__cpuid(0).eax >= 7 && std::arch::x86_64::__cpuid_count(7, 0).ebx & ONLY_ON_EXCEPTIONS != 0
}

/// 実機の値が正しく丸めた値と最後のビットの一つ分ずれうる命令 (三角関数と超越関数)。差を許すのはこれだけで、
/// 剰余・指数・算術などの厳密な命令は全てのビットを比べる。全ての命令を一つずつ挙げる (命令を足すと、
/// どちらかに決めるまでビルドが通らない)。
#[must_use]
pub const fn transcendental(op: X87) -> bool {
    match op {
        X87::Trig(_) | X87::Math(_) => true,
        X87::Load(_)
        | X87::Constant(_)
        | X87::Store { .. }
        | X87::StorePopQuiet(_)
        | X87::Arith { .. }
        | X87::ArithTo { .. }
        | X87::Compare { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Examine
        | X87::Unary(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::Exchange(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Wait
        | X87::Nop
        | X87::Legacy => false,
    }
}

/// 非正規化数を値はそのままに返す二つの場合 (∞ で割る FPREM・FPREM1 の余り、±0 でずらす FSCALE) で下位桁
/// あふれを隠していないときは CPU で違う: Xeon (Intel、参照実行器が倣う形) は下位桁あふれにせず、CI の機械の
/// CPU は下位桁あふれにして指数をずらした値を書く。この場合だけは比べない。
#[must_use]
pub fn differs_between_cpus(op: X87, fpu: &Fpu) -> bool {
    let denormal = |x: F80| x.sign_exponent.trailing_zeros() >= 15 && x.significand != 0 && x.significand >> 63 == 0;
    let infinite = |y: F80| y.sign_exponent & 0x7FFF == 0x7FFF && y.significand == 1 << 63;
    let zero = |y: F80| y.sign_exponent.trailing_zeros() >= 15 && y.significand == 0;
    let by = match op {
        X87::Remainder { .. } => fpu.st(1).is_some_and(infinite),
        X87::Scale => fpu.st(1).is_some_and(zero),
        _ => false,
    };
    by && fpu.control() & 0x10 == 0 && fpu.st(0).is_some_and(denormal)
}

/// 実機の最後のビットの一つ分の差が C1 に出ることがあるのは超越関数だけ。
#[must_use]
pub const fn comparable_status(op: X87, status: u16) -> u16 {
    if transcendental(op) { status & !0x0200 } else { status }
}

/// 二つの 80 ビットの値 (10 バイト) が等しいか、同じ符号で隣り合う (正規化した数か非正規化数で最後のビットの一つ分)。
/// 非正規化数の三角関数は CPU で違う: Xeon (Intel) は丸めの方向によらず x と 1 を返し、CI の機械は丸めの方向に
/// 従って最後のビットを一つ動かす (sin は 0 の側、cos は 1 の下)。sake は前者に合わせる。
#[must_use]
pub fn within_an_ulp(a: &[u8; 10], b: &[u8; 10]) -> bool {
    let key = |bytes: &[u8; 10]| {
        let F80 { significand, sign_exponent } = F80::from_bytes(*bytes);
        // 正規化した数 (整数のビットが立つ) と非正規化数 (指数 0) は、指数と仮数の小数部をつないだ値で並ぶ。
        let ordered = significand >> 63 == 1 || sign_exponent.trailing_zeros() >= 15;
        (sign_exponent >> 15, (i128::from(sign_exponent & 0x7FFF) << 63) + i128::from(significand & !(1 << 63)), ordered)
    };
    let ((sign_a, order_a, ordered_a), (sign_b, order_b, ordered_b)) = (key(a), key(b));
    a == b || (sign_a == sign_b && ordered_a && ordered_b && (order_a - order_b).abs() == 1)
}
