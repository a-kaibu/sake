//! 最適化の段の x87 の命令 ([`Effect::X87`](sake_ssa::ir::Effect::X87)): ST(i) は相対の欄の f64 の局所変数
//! ([`crate::tier::x87`])。速い経路の条件 (モジュールの説明) が外れれば、命令の前の状態で参照実行器へ抜ける。

mod calc;
mod extended;
mod multiply;
mod inline;
mod add;
mod widen;

use sake_cpu::Width;
use sake_cpu::fpu::{C0, C1 as C1_BIT, C2, C3, Calc};
use sake_cpu::inst::x87::{Arith, Operand};
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Step, Value};
use wasm_encoder::Instruction;

use super::super::x87::{C1, Second, Track};
use super::super::Tier;
use crate::abi::Code;

mod dispatch;
mod store;

/// 結果が 0 で正確なのはどの入力が 0 のときか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZeroFrom {
    /// いつでも (足し算・引き算・平方根)。
    Any,
    /// どちらかの f64 の局所変数が 0 (掛け算)。
    Either(u32, u32),
    /// 一つ目の f64 の局所変数 (割られる数) が 0 (割り算)。
    First(u32),
}

/// 速い経路の条件の局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 四則と平方根 (arith_ok)。
    Arith,
    /// FST m32 (single_ok)。
    Single,
    /// FIST・FRNDINT (pe)。
    Precise,
}

/// メモリへ書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bytes {
    /// i32 の局所変数の下位 2・4 バイト。
    Word(Width, u32),
    /// i64 の局所変数の 8 バイト。
    Quad(u32),
    /// 80 ビットの値の組 (仮数の i64 の局所変数) の 10 バイト。
    Ten(u32),
}

/// 倍精度の符号を除くビット。
const MAGNITUDE: i64 = i64::MAX;
/// 最小の正規化数より一つ大きい値のビット。
const ABOVE_MIN: i64 = 0x0010_0000_0000_0001;
/// 倍精度の仮数の、単精度に無い下位のビット。
const BELOW_SINGLE: i64 = 0x1FFF_FFFF;
/// [`BELOW_SINGLE`] の一番上のビット。これだけが立つ値は、隣り合う二つの単精度の値の真ん中。
const HALF_SINGLE: i64 = 0x1000_0000;
const _: () = assert!(BELOW_SINGLE == (1 << 29) - 1 && HALF_SINGLE == 1 << 28);
/// 無限大のビット。
const INFINITY: i64 = 0x7FF0_0000_0000_0000;
/// 単精度の指数のビット。
const SINGLE_EXPONENT: u32 = 0x7F80_0000;
/// 倍精度の指数のビット。
const DOUBLE_EXPONENT: i64 = 0x7FF0_0000_0000_0000;
/// 単精度の正規化数の指数のビットから最小の指数 (0x0080_0000) を引いた値が下回る数 (指数の全て 1 を除く)。
const SINGLE_NORMALS: u32 = 0x7F00_0000;
const _: () = assert!(SINGLE_NORMALS == SINGLE_EXPONENT - 0x0080_0000);
/// 倍精度の正規化数の指数のビットから最小の指数 (1 << 52) を引いた値が下回る数。
const DOUBLE_NORMALS: i64 = 0x7FE0_0000_0000_0000;
const _: () = assert!(DOUBLE_NORMALS == DOUBLE_EXPONENT - (1 << 52));
/// 倍精度で正確に表せる整数の範囲 (-2^53 から 2^53) を 0 から始まるように足す数と、その幅。
const EXACT_BIAS: i64 = 0x0020_0000_0000_0000;
const EXACT_SPAN: i64 = 0x0040_0000_0000_0000;
const _: () = assert!(EXACT_BIAS == 1 << 53 && EXACT_SPAN == 1 << 54);
/// 状態語の条件の符号 C3・C2・C0。
const CONDITION: u16 = 0x4500;
const _: () = assert!(CONDITION == C3 | C2 | C0);
/// EFLAGS の CF と ZF。
const CF_ZF: u32 = 0x41;
const _: () = assert!(CF_ZF == sake_cpu::Flags::CF | sake_cpu::Flags::ZF);

/// # 契約
/// - 後: 演算 `op` (a が ST(0) か行き先) の計算と、施す順の二つの局所変数 (逆の形は入れ替える) @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
const fn ordered(op: Arith, a: u32, b: u32) -> (Calc, u32, u32) {
    match op {
        Arith::Add => (Calc::Add, a, b),
        Arith::Mul => (Calc::Mul, a, b),
        Arith::Sub => (Calc::Sub, a, b),
        Arith::SubR => (Calc::Sub, b, a),
        Arith::Div => (Calc::Div, a, b),
        Arith::DivR => (Calc::Div, b, a),
    }
}

impl Tier<'_> {
    /// 新しい f64 の局所変数。
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    const fn x87_fresh(&mut self) -> u32 {
        let local = self.x87.next_value;
        self.x87.next_value = local.saturating_add(1);
        local
    }

    /// 今の制御語の RC (0 から 3) を積む。
    fn x87_push_rc(&mut self) {
        self.op(Instruction::LocalGet(self.x87.locals.cw));
        self.konst(10);
        self.op(Instruction::I32ShrU);
        self.konst(3);
        self.op(Instruction::I32And);
    }

    /// 今の制御語の RC (0 から 3) を新しい i32 の局所変数へ置く。
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    fn x87_rc(&mut self) -> u32 {
        let local = self.x87.next_rc;
        self.x87.next_rc = local.saturating_add(1);
        self.x87_push_rc();
        self.op(Instruction::LocalSet(local));
        local
    }

    /// `track` の位置の ST(`i`) の値の f64 の局所変数。
    fn x87_st(&self, track: &Track, i: u8) -> u32 {
        let slot = track.slot(i);
        let home = self.x87.locals.home.get(slot).copied().absent(Absent::PastEnd, u32::MAX);
        track.value.get(slot).copied().flatten().absent(Absent::PastEnd, home)
    }

    /// 相手 `operand` の値の f64 の局所変数: レジスタは `track` の位置の ST(i)、メモリは読んだ値 `src` ([`Tier::x87_memory`])。
    #[flux_rs::spec(fn(&mut Self, &Track, Operand, [Value; 3], Option<Step>, u32) -> u32)]
    fn x87_operand(&mut self, track: &Track, operand: Operand, src: [Value; 3], before: Option<Step>, step: u32) -> u32 {
        match operand {
            Operand::St(i) => self.x87_st(track, i),
            Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => self.x87_memory(operand, src, before, step),
        }
    }

    /// 速い経路の条件 `mode` を、周の中で (最後の FLDCW の後に) 初めてなら確かめる。
    #[flux_rs::spec(fn(&mut Self, Mode, Option<Step>, u32) -> ())]
    fn x87_mode(&mut self, mode: Mode, before: Option<Step>, step: u32) {
        let l = self.x87.locals;
        let (checked, local) = match mode {
            Mode::Arith => (&mut self.x87.arith_checked, l.arith_ok),
            Mode::Single => (&mut self.x87.single_checked, l.single_ok),
            Mode::Precise => (&mut self.x87.pe_checked, l.pe),
        };
        if *checked {
            return;
        }
        *checked = true;
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }
}
