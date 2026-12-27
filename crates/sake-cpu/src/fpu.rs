//! x87 の状態: 8 つの 80 ビットのレジスタ (物理的な番号で持つ)、スタックの先頭 (TOP)、空きの印、
//! 制御語、状態語、最後の命令のアドレス。
//!
//! 状態語の ES (ビット 7) と B (ビット 15) は持たず、例外のフラグと制御語の隠しから決める (387 以後は
//! B が ES の写しで、ES は隠していない例外のフラグが立っていること)。タグ語も持たず、空きの印と
//! レジスタの値から決める (FNSTENV が書くとき、実機もレジスタの値から決め直す)。

use core::cmp::Ordering;
use sake_num::{Absent, Clamped, OrAbsent as _};

use crate::f80::{Class, Exceptions, F80};
use crate::state::RegBits;

mod lazy;
pub use self::lazy::{Calc, LazyC1};

/// 待っている隠していない例外 (#MF のときの状態語): 隠していない例外のフラグと SF。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatPending {
    /// 制御語で隠していない例外のフラグ。
    pub unmasked: Exceptions,
    /// SF (スタックの誤り)。
    pub stack_fault: bool,
}

impl FloatPending {
    /// 7 ビットの値 (下位 6 ビットが例外、ビット 6 が SF。状態語と同じ並び)。
    ///
    /// # 契約
    /// - 後: 例外のビットと、SF ならビット 6 @test(x87_waits_raise_the_pending_float_error)
    #[must_use]
    pub fn bits(self) -> u8 {
        u8::clamped(self.unmasked.bits()) | if self.stack_fault { 0x40 } else { 0 }
    }

    /// [`FloatPending::bits`] の逆。
    ///
    /// # 契約
    /// - 後: 下位 6 ビットの例外と、ビット 6 の SF (上のビットは捨てる) @test(x87_waits_raise_the_pending_float_error)
    #[must_use]
    pub fn from_bits(bits: u8) -> FloatPending {
        FloatPending { unmasked: Exceptions::from_bits(u16::from(bits)), stack_fault: bits & 0x40 != 0 }
    }
}

/// 状態語の例外のフラグ (IE・DE・ZE・OE・UE・PE)。
pub const EXCEPTIONS: u16 = 0x3F;
/// 状態語のスタックの誤り (SF)。
pub const STACK_FAULT: u16 = 1 << 6;
/// 状態語の ES。
const SUMMARY: u16 = 1 << 7;
/// 状態語の C0。
pub const C0: u16 = 1 << 8;
/// 状態語の C1。
pub const C1: u16 = 1 << 9;
/// 状態語の C2。
pub const C2: u16 = 1 << 10;
/// 状態語の C3。
pub const C3: u16 = 1 << 14;
/// 状態語の B。
const BUSY: u16 = 1 << 15;
/// 状態語の TOP の欄 (ビット 11 から 13)。
const TOP_SHIFT: u16 = 11;
/// 条件の符号 C0 から C3。
pub const CONDITIONS: u16 = C0 | C1 | C2 | C3;
/// 状態語のうち、持つビット (例外、SF、条件の符号)。
const KEPT: u16 = EXCEPTIONS | STACK_FAULT | CONDITIONS;
/// 制御語のうち、書けるビット (例外の隠し、PC、RC、IC)。
const CONTROL: u16 = 0x1F3F;
/// 制御語の、常に 1 と読めるビット 6。
const CONTROL_FIXED: u16 = 0x40;
/// 制御語の、書けるビットと常に 1 と読めるビット (set_parts が 1 を立ててから残す)。
const CONTROL_READ: u16 = 0x1F7F;
const _: () = assert!(CONTROL_READ == CONTROL | CONTROL_FIXED && CONTROL & CONTROL_FIXED == 0, "書けるビットと常に 1 のビットは重ならない");
/// FNINIT の後の制御語 (全ての例外を隠し、64 ビットの精度、最も近い値への丸め)。
pub const CONTROL_INIT: u16 = 0x037F;

/// x87 の状態のうち、最適化の段が状態の記憶で受け渡す部分 (FOP・FDP は除く: 最適化の段の命令は変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Parts {
    /// 物理的なレジスタ R0 から R7 (空きでも、前に置いた値)。
    #[save(1)]
    pub regs: [F80; 8],
    /// 空きの印 (ビット i が R(i))。
    #[save(2)]
    pub empty: u8,
    /// スタックの先頭の物理的な番号 (下位 3 ビット)。
    #[save(3)]
    pub top: u8,
    /// 状態語のうち例外・SF・条件の符号のビット (TOP・ES・B は除く)。
    #[save(4)]
    pub status: u16,
    /// 制御語。
    #[save(5)]
    pub control: u16,
    /// FIP。
    #[save(6)]
    pub last_ip: u32,
}

/// x87 の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
#[save(through = Image)]
pub struct Fpu {
    /// 物理的なレジスタ R0 から R7。
    regs: [F80; 8],
    /// 空きの印 (ビット i が R(i))。
    empty: u8,
    /// スタックの先頭の物理的な番号 (0 から 7)。
    top: RegBits,
    /// 状態語のうち [`KEPT`] のビット。
    status: u16,
    /// 制御語。
    control: u16,
    /// 最後の制御でない命令のアドレス (FIP)。
    pub last_ip: u32,
    /// 最後の命令の番号 (FOP、11 ビット) と、メモリのオペランドのアドレス (FDP)。今の Intel の実機と同じく、
    /// 命令は隠していない例外が起きたときだけこれを書き換える (この実行器はそこで止まるので、変えるのは
    /// FLDENV と FNINIT だけ)。
    pub last_opcode: u16,
    /// FDP。
    pub last_data: u32,
}

/// 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111)。
///
/// # 契約
/// - 後: 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111) @test(x87_instructions_match_the_real_cpu)
#[must_use]
pub const fn condition(order: Option<Ordering>) -> u16 {
    match order {
        Some(Ordering::Greater) => 0,
        Some(Ordering::Less) => C0,
        Some(Ordering::Equal) => C3,
        None => C3 | C2 | C0,
    }
}

/// FXAM の C3・C2・C0 (値の種類) と C1 (符号)。
///
/// # 契約
/// - 後: FXAM の C3・C2・C0 (種類 `class`。空きは 101) と、`negative` なら C1 @test(x87_instructions_match_the_real_cpu)
#[must_use]
pub const fn examine(class: Option<Class>, negative: bool) -> u16 {
    let kind = match class {
        Some(Class::Unsupported) => 0,
        Some(Class::Quiet | Class::Signaling) => C0,
        Some(Class::Normal) => C2,
        Some(Class::Infinity) => C2 | C0,
        Some(Class::Zero) => C3,
        None => C3 | C0,
        Some(Class::Denormal) => C3 | C2,
    };
    if negative { kind | C1 } else { kind }
}

/// ST(i) から物理的な番号へ。
const fn physical(top: RegBits, i: RegBits) -> RegBits {
    top.wrapping_add(i) % 8
}

/// 物理的な番号 `physical` (下位 3 ビット) の空きの印のビット。
#[flux_rs::spec(fn(u8) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8 || v == 16 || v == 32 || v == 64 || v == 128})]
const fn bit(physical: u8) -> u8 {
    match physical % 8 {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        4 => 16,
        5 => 32,
        6 => 64,
        _ => 128,
    }
}

impl Fpu {
    /// 最適化の段が状態の記憶で受け渡す部分。
    ///
    /// # 契約
    /// - 後: 物理的なレジスタ・空きの印・TOP・状態語の持つビット・制御語・FIP @test(x87_parts_round_trip)
    #[must_use]
    pub const fn parts(&self) -> Parts {
        Parts { regs: self.regs, empty: self.empty, top: self.top, status: self.status, control: self.control, last_ip: self.last_ip }
    }

    /// 最適化の段が状態の記憶で受け渡す部分を `parts` にする (FOP・FDP はそのまま)。TOP は下位 3 ビット、状態語は持つ
    /// ビット、制御語は書けるビットと常に 1 のビット 6 だけを取る。
    ///
    /// # 契約
    /// - 後: 物理的なレジスタ・空きの印・FIP が `parts` の値、TOP が下位 3 ビット、状態語が持つビット、制御語が書けるビットと常に 1 のビット 6。FOP・FDP は前のまま @test(x87_parts_round_trip)
    pub const fn set_parts(&mut self, parts: Parts) {
        self.regs = parts.regs;
        self.empty = parts.empty;
        self.top = parts.top % 8;
        self.status = parts.status & KEPT;
        self.control = (parts.control | CONTROL_FIXED) & CONTROL_READ;
        self.last_ip = parts.last_ip;
    }

    /// FNINIT の後の状態 (全てのレジスタが空き)。
    pub const INIT: Fpu = Fpu { regs: [F80::ZERO; 8], empty: 0xFF, top: 0, status: 0, control: CONTROL_INIT, last_ip: 0, last_opcode: 0, last_data: 0 };

    /// 制御語 `control` で FNINIT した状態。
    ///
    /// # 契約
    /// - 後: 全てのレジスタが空きで TOP が 0、制御語が `control` の書けるビットと常に 1 のビット 6 の状態 @kani(fpu_words_round_trip) @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub const fn with_control(control: u16) -> Fpu {
        Fpu { control: (control & CONTROL) | CONTROL_FIXED, ..Fpu::INIT }
    }

    /// FNINIT: レジスタの中身は残し、他は [`Fpu::INIT`] にする。
    ///
    /// # 契約
    /// - 後: レジスタの中身は残し、他は FNINIT の後の値 ([`Fpu::INIT`]) @test(fpu_registers_follow_the_stack_top)
    pub const fn init(&mut self) {
        *self = Fpu { regs: self.regs, ..Fpu::INIT };
    }
}

impl Fpu {
    /// MM`i` (物理的なレジスタ R`i` の仮数。空きでも、前に置いた値)。
    ///
    /// # 契約
    /// - 後: R(`i` の下位 3 ビット) の仮数 @test(mmx_registers_overlap_the_x87_registers)
    #[must_use]
    pub fn mm(&self, i: RegBits) -> u64 {
        self.regs.get(usize::from(i % 8)).map(|reg| reg.significand).absent(Absent::PastEnd, 0)
    }

    /// x87 から MMX の状態へ移る (EMMS の他の MMX の命令の完了): TOP を 0、全てのレジスタを空きでなくする。
    /// 状態語の他のビット・制御語・FIP・FOP・FDP は変えない (Intel SDM 9.5.1 表 9-2)。
    ///
    /// # 契約
    /// - 後: TOP が 0 で全てのレジスタが空きでない。MM レジスタを書ける印を返す @test(mmx_registers_overlap_the_x87_registers) @test(mmx_instructions_enter_the_mmx_state)
    pub const fn enter_mmx(&mut self) -> MmxState<'_> {
        self.top = 0;
        self.empty = 0;
        MmxState { fpu: self }
    }

    /// TOP を 0 にする (空きの印・他は変えない)。MMX の命令がメモリへ書けなかったとき、Intel の実機は TOP だけを 0 にする。
    ///
    /// # 契約
    /// - 後: TOP が 0 @test(mmx_store_faults_keep_the_measured_transition)
    pub const fn clear_top(&mut self) {
        self.top = 0;
    }

    /// EMMS: TOP を 0、全てのレジスタを空きにする (中身・状態語の他のビット・制御語・FIP・FOP・FDP は変えない。
    /// Intel SDM 9.5.1 表 9-2)。
    ///
    /// # 契約
    /// - 後: TOP が 0 で全てのレジスタが空き @test(mmx_registers_overlap_the_x87_registers)
    pub const fn leave_mmx(&mut self) {
        self.top = 0;
        self.empty = 0xFF;
    }
}

impl Default for Fpu {
    fn default() -> Fpu {
        Fpu::INIT
    }
}

#[cfg(test)]
mod tests;

mod stack;
mod status;
mod aliased;
pub use self::aliased::{MmxState};

mod image;
use self::image::{Image};
