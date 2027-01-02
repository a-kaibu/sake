//! Kani の証明。
//!
//! - `*_agree_with_the_model_of_arm`: 整数の計算の命令の実行が、公式の Sail のモデルから Isla が導いた式 (`spec`) と、
//!   全てのレジスタの値・全てのフラグで同じ答えになる。式は `arm64-oracle spec` (checks/arm64-oracle) が書き出す。
//! - 残りは、Isla の式で示さない命令 (割り算、数え上げ) と、演算の定義そのものを、全ての入力で確かめる。
//!
//! `sake-ci kani` が解く。

mod spec;

use sake_isa::{Operands, Sign};
use crate::alu::{Turned, add_with_carry, divide, holds, logical_immediate, shift, unary};
use crate::decode::decode;
use crate::exec::data::execute;
use crate::inst::{Cond, Data, Inst, Shift, Unary};
use crate::state::{Cpu, Gpr, Index, Nzcv, Size, untagged};

/// X`n` (X0 から X30)。
fn reg(n: u8) -> Gpr {
    Gpr::X(Index::new(n).unwrap())
}

fn x(cpu: &Cpu, n: u8) -> u64 {
    cpu.get(reg(n))
}

fn set(cpu: &mut Cpu, n: u8, value: u64) {
    cpu.set(reg(n), Size::X, value);
}

/// 幅 `width` の値を、符号つきの数として読む。
fn signed(value: u128, width: u32) -> i128 {
    (value << (128 - width)).cast_signed() >> (128 - width)
}

/// X0 から X3 とフラグが任意の値の状態。
fn any_cpu() -> Cpu {
    let mut cpu = Cpu::new(0);
    cpu.sp = kani::any();
    for n in 0..4 {
        set(&mut cpu, n, kani::any());
    }
    cpu.nzcv = Nzcv { n: kani::any(), z: kani::any(), c: kani::any(), v: kani::any() };
    cpu
}

/// 語 `word` の整数の計算の命令。解読はコンパイルの時に済ませる。
const fn data(word: u32) -> Data {
    match decode(word) {
        Some(Inst::Data(inst)) => inst,
        _ => panic!("整数の計算の命令でない"),
    }
}

/// 命令 `inst` の参照実行器の終わりの状態が、公式のモデルの式 `spec` と、全ての値で等しい。
fn agree(start: &Cpu, inst: Data, spec: impl Fn(&Cpu) -> Option<Cpu>) {
    let mut cpu = *start;
    execute(&mut cpu, inst);
    let end = spec(start);
    // どの経路の条件も成り立たなければ None。
    assert!(end.is_some());
    if let Some(end) = end {
        for n in 0..4 {
            assert!(x(&cpu, n) == x(&end, n));
        }
        assert!(cpu.nzcv == end.nzcv);
        assert!(cpu.sp == end.sp);
    }
}

// 命令の種類の形に合うが公式のモデルが拒む語を、解読器も拒む。
const _: () = {
    let mut at = 0;
    while at < spec::UNASSIGNED.len() {
        assert!(matches!(decode(spec::UNASSIGNED[at]), None));
        at += 1;
    }
};

/// 範囲: ADD・SUB の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn sums_agree_with_the_model_of_arm() {
    spec::sums(&any_cpu());
}

/// 範囲: ADDS・SUBS (CMP・CMN) の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn sums_with_flags_agree_with_the_model_of_arm() {
    spec::sums_with_flags(&any_cpu());
}

/// 範囲: ADC・ADCS・SBC・SBCS の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn sums_with_carry_agree_with_the_model_of_arm() {
    spec::sums_with_carry(&any_cpu());
}

/// 範囲: AND・BIC・EOR・EON・ORR・ORN の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn logic_agree_with_the_model_of_arm() {
    spec::logic(&any_cpu());
}

/// 範囲: ANDS・BICS の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn logic_with_flags_agree_with_the_model_of_arm() {
    spec::logic_with_flags(&any_cpu());
}

/// 範囲: BFM・SBFM・UBFM・EXTR の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn bitfields_agree_with_the_model_of_arm() {
    spec::bitfields(&any_cpu());
}

/// 範囲: MOVK・MOVN・MOVZ の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn wide_moves_agree_with_the_model_of_arm() {
    spec::wide_moves(&any_cpu());
}

/// 範囲: CCMN・CCMP の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn conditional_compares_agree_with_the_model_of_arm() {
    spec::conditional_compares(&any_cpu());
}

/// 範囲: CSEL・CSINC・CSINV・CSNEG の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn conditional_selects_agree_with_the_model_of_arm() {
    spec::conditional_selects(&any_cpu());
}

/// 範囲: ASRV・LSLV・LSRV・RORV の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn variable_shifts_agree_with_the_model_of_arm() {
    spec::variable_shifts(&any_cpu());
}

/// 範囲: RBIT・REV・REV16・REV32 の W と X の代表の語 (欄が全て 0、全て 1、0011 の繰り返し) の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
fn reversals_agree_with_the_model_of_arm() {
    spec::reversals(&any_cpu());
}

/// 範囲: W の MADD・MSUB の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
#[kani::solver(kissat)]
fn narrow_products_agree_with_the_model_of_arm() {
    spec::narrow_products(&any_cpu());
}

/// 範囲: X の MADD・MSUB の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
#[kani::solver(kissat)]
fn wide_products_agree_with_the_model_of_arm() {
    spec::wide_products(&any_cpu());
}

/// 範囲: UMADDL・UMSUBL の、全てのレジスタの値と全てのフラグ。
#[kani::proof]
#[kani::unwind(5)]
#[kani::solver(kissat)]
fn widening_products_agree_with_the_model_of_arm() {
    spec::widening_products(&any_cpu());
}

fn any_size() -> Size {
    Size::from_sf(kani::any())
}

/// 範囲: 両方の幅、全ての 64 ビットの値、全てのキャリー。
#[kani::proof]
#[kani::unwind(1)]
fn additions_stay_in_size() {
    let (size, a, b): (Size, u64, u64) = (any_size(), kani::any(), kani::any());
    let (sum, _) = add_with_carry(size, Operands { a, b }, kani::any());
    assert!(size.cut(sum) == sum);
    // 足した和から引くと元に戻る。
    let (sum, _) = add_with_carry(size, Operands { a, b }, false);
    assert!(add_with_carry(size, Operands { a: sum, b: !b }, true).0 == size.cut(a));
}

/// CMP の後の条件の名前が、比べた二つの値の大小の通り。
#[kani::proof]
#[kani::unwind(6)]
fn addition_flags_mean_what_the_comparisons_say() {
    let (size, a, b): (Size, u64, u64) = (any_size(), kani::any(), kani::any());
    let (_, flags) = add_with_carry(size, Operands { a, b: !b }, true);
    let (a, b) = (size.cut(a), size.cut(b));
    // 符号のビットを裏返すと、符号つきの順が符号なしの順になる。
    let (above, below) = (a ^ size.sign(), b ^ size.sign());
    for (cond, meaning) in [(Cond::Eq, a == b), (Cond::Hs, a >= b), (Cond::Hi, a > b), (Cond::Ge, above >= below), (Cond::Gt, above > below)] {
        assert!(holds(cond, flags) == meaning);
    }
    for (cond, meaning) in [(Cond::Ne, a != b), (Cond::Lo, a < b), (Cond::Ls, a <= b), (Cond::Lt, above < below), (Cond::Le, above <= below)] {
        assert!(holds(cond, flags) == meaning);
    }
    assert!(holds(Cond::Always, flags));
    assert!(holds(Cond::Mi, flags) != holds(Cond::Pl, flags) && holds(Cond::Vs, flags) != holds(Cond::Vc, flags));
}

/// ずらした値のビットは、元の値の決まった位置のビット。
#[kani::proof]
#[kani::unwind(1)]
fn shifts_match_their_definition() {
    let (size, value, amount, at): (Size, u64, u32, u32) = (any_size(), kani::any(), kani::any(), kani::any());
    let bits = size.bits();
    kani::assume(at < bits);
    let count = amount % bits;
    let bit = |value: u64, at: u32| value >> at & 1;
    let shifted = |kind| bit(shift(kind, size, value, amount), at);
    let above = at + count;
    assert!(shifted(Shift::Lsl) == if at < count { 0 } else { bit(value, at - count) });
    assert!(shifted(Shift::Lsr) == if above < bits { bit(value, above) } else { 0 });
    assert!(shifted(Shift::Asr) == bit(value, if above < bits { above } else { bits - 1 }));
    assert!(shifted(Shift::Ror) == bit(value, above % bits));
}

/// 範囲: 両方の幅、N・immr・imms の全ての 32 ビットの値。
#[kani::proof]
#[kani::unwind(7)]
fn logical_immediates_are_never_zero_or_all_ones() {
    let size = any_size();
    if let Some(value) = logical_immediate(size, kani::any(), Turned { immr: kani::any(), imms: kani::any() }) {
        assert!(value != 0 && value != size.cut(u64::MAX) && size.cut(value) == value);
    }
}

/// 上から続く同じビットの数は、その数だけ同じで、次が違うただ一つの数。
#[kani::proof]
#[kani::unwind(1)]
fn leading_bits_match_their_definition() {
    let (size, value, at): (Size, u64, u32) = (any_size(), kani::any(), kani::any());
    let bits = size.bits();
    kani::assume(at < bits);
    let bit = |at: u32| value >> (bits - 1 - at) & 1;
    let zeros = unary(Unary::LeadingZeros, size, value);
    assert!(zeros <= u64::from(bits));
    assert!(u64::from(at) >= zeros || bit(at) == 0);
    assert!(u64::from(at) != zeros || bit(at) == 1);
    // 最上位のビット自身は数えない。
    let signs = unary(Unary::LeadingSigns, size, value) + 1;
    assert!(signs <= u64::from(bits));
    assert!(u64::from(at) >= signs || bit(at) == bit(0));
    assert!(u64::from(at) != signs || bit(at) != bit(0));
}

/// 範囲: 両方の幅、符号の有無、全ての 64 ビットの値の組。
#[kani::proof]
#[kani::unwind(1)]
fn divisions_never_panic_and_stay_in_size() {
    let (size, a, b): (Size, u64, u64) = (any_size(), kani::any(), kani::any());
    let quotient = divide(size, Sign::from_unsigned_bit(kani::any()), Operands { a, b });
    assert!(size.cut(quotient) == quotient);
    assert!(size.cut(b) != 0 || quotient == 0);
}

/// 札を除いた番地は、下の 56 ビットが元と同じで、上の 8 ビットは、利用者の番地 (ビット 55 が 0) なら 0、OS の番地なら元と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn tags_are_not_part_of_an_address() {
    let (at, bit): (u64, u32) = (kani::any(), kani::any());
    kani::assume(bit < 64);
    let kept = bit < 56 || at >> 55 & 1 == 1;
    assert!(untagged(at) >> bit & 1 == if kept { at >> bit & 1 } else { 0 });
}
