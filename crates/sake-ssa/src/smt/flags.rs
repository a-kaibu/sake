//! Statepoint の遅延フラグを、評価器と同じビットの値として検証の問いへ書く。

use alloc::{format, string::String, vec::Vec};
use crate::ir::{LazyKind, Step};
use crate::isa::{FlagLayout, FlagRecipe, Isa, LazyFlags, Statepoint, Word};

/// ビット列か、定数による div/mod を使う整数の線形算術。
#[derive(Clone, Copy)]
pub(super) enum Form {
    Bits,
    Integers,
}

impl Form {
    /// value の下位 bits ビット。整数の式では定数を法とする余り。
    fn cut(self, value: &str, bits: u32, source: u32) -> String {
        if bits == source {
            return String::from(value);
        }
        match self {
            Self::Bits => format!("((_ extract {} 0) {value})", bits.saturating_sub(1)),
            Self::Integers => format!("(mod {value} {})", 1u128.wrapping_shl(bits)),
        }
    }

    fn number(self, value: u32, bits: u32) -> String {
        match self {
            Self::Bits => format!("(_ bv{value} {bits})"),
            Self::Integers => format!("{value}"),
        }
    }

    /// 指定したビットが立つか。
    fn bit(self, value: &str, bit: u32) -> String {
        match self {
            Self::Bits => format!("(= ((_ extract {bit} {bit}) {value}) #b1)"),
            Self::Integers => format!("(= (mod (div {value} {}) 2) 1)", 1u128.wrapping_shl(bit)),
        }
    }

    fn less(self, left: &str, right: &str) -> String {
        let op = match self { Self::Bits => "bvult", Self::Integers => "<" };
        format!("({op} {left} {right})")
    }

    fn result(self, kind: LazyKind, bits: u32) -> String {
        match (self, kind) {
            // 整数の線形算術では変数の回数のシフトを書けない。linear_equivalence は遅延シフトを見ると
            // 線形でないとして辞退するので、シフトの腕には来ない (Logic と同じ形に寄せる)。
            (_, LazyKind::Logic) | (Self::Integers, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar) => String::from("fa"),
            (Self::Bits, LazyKind::Add) => String::from("(bvadd fa fb)"),
            (Self::Bits, LazyKind::Sub) => String::from("(bvsub fa fb)"),
            (Self::Integers, LazyKind::Add) => format!("(mod (+ fa fb) {})", 1u128.wrapping_shl(bits)),
            (Self::Integers, LazyKind::Sub) => format!("(mod (- fa fb) {})", 1u128.wrapping_shl(bits)),
            (Self::Bits, LazyKind::Adc) => format!("(bvadd (bvadd fa fb) (ite {} {} {}))", self.bit("fp", 0), self.number(1, bits), self.number(0, bits)),
            (Self::Bits, LazyKind::Sbb) => format!("(bvsub (bvsub fa fb) (ite {} {} {}))", self.bit("fp", 0), self.number(1, bits), self.number(0, bits)),
            (Self::Integers, LazyKind::Adc) => format!("(mod (+ (+ fa fb) (ite {} 1 0)) {})", self.bit("fp", 0), 1u128.wrapping_shl(bits)),
            (Self::Integers, LazyKind::Sbb) => format!("(mod (- (- fa fb) (ite {} 1 0)) {})", self.bit("fp", 0), 1u128.wrapping_shl(bits)),
            // ビット列では幅の中のシフト。回数が幅を超えれば 0 になるのはビット列のシフトの性質で、
            // 一語で計算して幅に切る参照と同じ値 (左は幅以上ずらせば下位は皆 0、右は論理・算術とも幅の規則)。
            (Self::Bits, LazyKind::Shl) => String::from("(bvshl fa fb)"),
            (Self::Bits, LazyKind::Shr) => String::from("(bvlshr fa fb)"),
            (Self::Bits, LazyKind::Sar) => String::from("(bvashr fa fb)"),
        }
    }

    /// 決めないビットは prior、決めるビットは式の値。全て互いに素なビットなので足してよい。
    fn merge(self, mask: u32, conditions: Vec<(u32, String)>, word: u32) -> String {
        let old = match self {
            Self::Bits => format!("(bvand fp {})", self.number(!mask, 32)),
            Self::Integers => {
                let mut old = String::from("fp");
                for bit in 0..32 {
                    let weight = 1u32.wrapping_shl(bit);
                    if mask & weight != 0 {
                        old = format!("(- {old} (ite {} {weight} 0))", self.bit("fp", bit));
                    }
                }
                old
            }
        };
        let op = match self { Self::Bits => "bvadd", Self::Integers => "+" };
        let mut result = old;
        for (bit, condition) in conditions {
            if mask & bit != 0 {
                result = format!("({op} {result} (ite {condition} {} {}))", self.number(bit, 32), self.number(0, 32));
            }
        }
        match self {
            Self::Bits if word > 32 => format!("((_ zero_extend {}) {result})", word.saturating_sub(32)),
            Self::Bits | Self::Integers => result,
        }
    }
}

/// adc/sbb の繰り込み入力: fp (前のフラグ) のビット 0。
fn self_bit0_cin(form: Form) -> String {
    match form {
        Form::Bits => String::from("(= (bvand fp #x00000001) #x00000001)"),
        Form::Integers => form.bit("fp", 0),
    }
}

/// シフトの押し出されたキャリー (回数は 0 でない契約)。
///
/// SHL は fa のビット (幅 - 回数): 幅ちょうどならビット 0、幅を超えると引き算が回って大きくなり、
/// ビット列の論理シフトは 0 を返すので select なしで 0 になる。SHR はビット (回数 - 1) で、幅を超えれば
/// やはりシフトが 0 を返す。SAR は算術シフトなので、幅を超えると符号のビットが残る。
fn shift_carry(form: Form, kind: LazyKind, bits: u32) -> String {
    match form {
        Form::Bits => {
            let width = format!("(_ bv{bits} {bits})");
            let one = format!("(_ bv1 {bits})");
            let (at, shift) = if kind == LazyKind::Shl {
                (format!("(bvsub {width} fb)"), "bvlshr")
            } else if kind == LazyKind::Sar {
                (format!("(bvsub fb {one})"), "bvashr")
            } else {
                (format!("(bvsub fb {one})"), "bvlshr")
            };
            format!("(= ((_ extract 0 0) ({shift} fa {at})) #b1)")
        }
        // 整数の線形算術では変数の回数のシフトを書けない (linear_equivalence は辞退する)。
        Form::Integers => String::from("false"),
    }
}

fn conditions(form: Form, kind: LazyKind, bits: u32, arm: bool) -> Vec<(u32, String)> {
    let sign = bits.saturating_sub(1);
    let sa = form.bit("fa", sign);
    let sb = form.bit("fb", sign);
    let sr = form.bit("fr", sign);
    let zero = format!("(= fr {})", form.number(0, bits));
    let carry = match kind {
        LazyKind::Add => form.less("fr", "fa"),
        LazyKind::Sub if arm => format!("(not {})", form.less("fa", "fb")),
        LazyKind::Sub => form.less("fa", "fb"),
        LazyKind::Logic => String::from("false"),
        LazyKind::Adc => {
            let sum = match form {
                Form::Bits => String::from("(bvadd fa fb)"),
                Form::Integers => format!("(mod (+ fa fb) {})", 1u128.wrapping_shl(bits)),
            };
            // fr is the wrapped sum including the carry input. Either addition
            // can wrap, and the unsigned comparison is exact at every width.
            format!("(or {} {})", form.less(&sum, "fa"), form.less("fr", &sum))
        }
        LazyKind::Sbb => {
            let cin = self_bit0_cin(form);
            format!("(or {} (and {cin} (= fa fb)))", form.less("fa", "fb"))
        }
        LazyKind::Shl | LazyKind::Shr | LazyKind::Sar => shift_carry(form, kind, bits),
    };
    let overflow = match kind {
        LazyKind::Add | LazyKind::Adc => format!("(and (= {sa} {sb}) (distinct {sa} {sr}))"),
        LazyKind::Sub | LazyKind::Sbb => format!("(and (distinct {sa} {sb}) (distinct {sa} {sr}))"),
        // SHL は結果の最上位と押し出されたキャリーが違えば立つ。SHR は元の値の最上位。SAR は立たない。
        LazyKind::Shl => format!("(xor {sr} {})", shift_carry(form, kind, bits)),
        LazyKind::Shr => sa,
        LazyKind::Logic | LazyKind::Sar => String::from("false"),
    };
    if arm {
        return alloc::vec![(0x8000_0000, sr), (0x4000_0000, zero), (0x2000_0000, carry), (0x1000_0000, overflow)];
    }
    let parity = (0..8).fold(String::from("false"), |out, bit| format!("(xor {out} {})", form.bit("fr", bit)));
    // Logic の AF は未定義だが、この参照実行器は 0 を書く。
    let adjust = match kind {
        LazyKind::Add | LazyKind::Sub | LazyKind::Adc | LazyKind::Sbb => format!("(xor (xor {} {}) {})", form.bit("fa", 4), form.bit("fb", 4), form.bit("fr", 4)),
        // シフトの AF は未定義だが、この参照実行器は 0 を書く。
        LazyKind::Logic | LazyKind::Shl | LazyKind::Shr | LazyKind::Sar => String::from("false"),
    };
    alloc::vec![(sake_cpu::Flags::CF, carry), (sake_cpu::Flags::PF, format!("(not {parity})")), (sake_cpu::Flags::AF, adjust), (sake_cpu::Flags::ZF, zero), (sake_cpu::Flags::SF, sr), (sake_cpu::Flags::OF, overflow)]
}

/// 命令の後のフラグ。遅延した形があれば statepoint の欄ではなく、その演算の意味を用いる。
fn value<M: Isa>(prefix: char, step: &Step<M>, form: Form) -> String {
    let Some(lazy) = step.lazy else {
        return format!("{prefix}{}", step.after.flags().0);
    };
    let (kind, bits, arm) = match lazy.op.recipe() {
        FlagRecipe::X86(kind, bits) => (kind, bits, false),
        FlagRecipe::Arm64(kind, bits) => (kind, bits, true),
    };
    let word = M::Word::BITS;
    let a = form.cut(&format!("{prefix}{}", lazy.a.0), bits, word);
    let shift = matches!(kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar);
    let b = form.cut(&format!("{prefix}{}", lazy.b.0), bits, word);
    let b = if shift && !arm && matches!(form, Form::Bits) {
        let mask = if bits == 64 { 63 } else { 31 };
        format!("(bvand {b} {})", form.number(mask, bits))
    } else {
        b
    };
    let prior = form.cut(&format!("{prefix}{}", lazy.prior.0), 32, word);
    let result = form.result(kind, bits);
    let flags = form.merge(lazy.op.defines(), conditions(form, kind, bits, arm), word);
    let flags = if shift && !arm && matches!(form, Form::Bits) {
        let unchanged = if word > 32 { format!("((_ zero_extend {}) fp)", word.saturating_sub(32)) } else { String::from("fp") };
        format!("(ite (= fb {}) {unchanged} {flags})", form.number(0, bits))
    } else {
        flags
    };
    format!("(let ((fa {a}) (fb {b}) (fp {prior})) (let ((fr {result})) {flags}))")
}

/// 64ビットの評価器が prior (x64 では statepoint の旗の欄も) の u32 変換を拒む場合は、
/// 成功する側と同じ結果とみなしてはならない。
fn valid<M: Isa>(prefix: char, step: &Step<M>, form: Form) -> String {
    if M::Word::BITS == 32 {
        return String::from("true");
    }
    let fits = |v: crate::ir::Value| match form {
        Form::Bits => format!("(= ((_ extract 63 32) {prefix}{}) #x00000000)", v.0),
        Form::Integers => format!("(< {prefix}{} 4294967296)", v.0),
    };
    let state = match M::State::FLAG_LAYOUT {
        FlagLayout::X86 => fits(step.after.flags()),
        FlagLayout::Arm64 => String::from("true"),
    };
    match step.lazy {
        Some(lazy) => format!("(and {state} {})", fits(lazy.prior)),
        None => state,
    }
}

/// CPU に置くときの正規化。x86 の固定ビットと Arm64 の NZCV の位置。
fn normalized<M: Isa>(raw: &str, form: Form) -> String {
    let word = M::Word::BITS;
    match (M::State::FLAG_LAYOUT, form) {
        (FlagLayout::X86, Form::Bits) => format!("(bvor {raw} {})", form.number(sake_cpu::Flags::from_bits(0).bits(), word)),
        (FlagLayout::X86, Form::Integers) => format!("(+ {raw} (ite {} 0 2))", form.bit(raw, 1)),
        (FlagLayout::Arm64, Form::Bits) => format!("(bvand {raw} {})", form.number(0xf000_0000, word)),
        (FlagLayout::Arm64, Form::Integers) => format!("(* (div (mod {raw} 4294967296) 268435456) 268435456)"),
    }
}

/// 遅延した statepoint のうち、片側だけ評価可能か、両側が評価可能でフラグが異なる場合。
/// 遅延したフラグがない組は従来どおり statepoint の値そのものを比べる。
pub(super) fn difference<M: Isa>(a: &Step<M>, b: &Step<M>, form: Form) -> String {
    let av = valid('a', a, form);
    let bv = valid('b', b, form);
    let left = normalized::<M>(&value('a', a, form), form);
    let right = normalized::<M>(&value('b', b, form), form);
    format!("(or (distinct {av} {bv}) (and {av} {bv} (distinct {left} {right})))")
}
