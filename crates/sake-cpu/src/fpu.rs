//! x87 の状態: 8 つの 80 ビットのレジスタ (物理的な番号で持つ)、スタックの先頭 (TOP)、空きの印、
//! 制御語、状態語、最後の命令のアドレス。
//!
//! 状態語の ES (ビット 7) と B (ビット 15) は持たず、例外のフラグと制御語の隠しから決める (387 以後は
//! B が ES の写しで、ES は隠していない例外のフラグが立っていること)。タグ語も持たず、空きの印と
//! レジスタの値から決める (FNSTENV が書くとき、実機もレジスタの値から決め直す)。

use crate::f80::{Class, F80};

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
/// FNINIT の後の制御語 (全ての例外を隠し、64 ビットの精度、最も近い値への丸め)。
pub const CONTROL_INIT: u16 = 0x037F;

/// x87 の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fpu {
    /// 物理的なレジスタ R0 から R7。
    regs: [F80; 8],
    /// 空きの印 (ビット i が R(i))。
    empty: u8,
    /// スタックの先頭の物理的な番号 (0 から 7)。
    top: u8,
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

/// ST(i) から物理的な番号へ。
const fn physical(top: u8, i: u8) -> u8 {
    top.wrapping_add(i) & 7
}

fn bit(physical: u8) -> u8 {
    1u8.wrapping_shl(u32::from(physical & 7))
}

impl Fpu {
    /// FNINIT の後の状態 (全てのレジスタが空き)。
    pub const INIT: Fpu = Fpu { regs: [F80::ZERO; 8], empty: 0xFF, top: 0, status: 0, control: CONTROL_INIT, last_ip: 0, last_opcode: 0, last_data: 0 };

    /// 制御語 `control` で FNINIT した状態。
    #[must_use]
    pub const fn with_control(control: u16) -> Fpu {
        Fpu { control: (control & CONTROL) | CONTROL_FIXED, ..Fpu::INIT }
    }

    /// FNINIT: レジスタの中身は残し、他は [`Fpu::INIT`] にする。
    pub const fn init(&mut self) {
        *self = Fpu { regs: self.regs, ..Fpu::INIT };
    }

    /// 制御語。
    #[must_use]
    pub const fn control(&self) -> u16 {
        self.control
    }

    /// 制御語を書く (FLDCW)。
    pub const fn set_control(&mut self, control: u16) {
        self.control = (control & CONTROL) | CONTROL_FIXED;
    }

    /// 隠していない例外のフラグが立っているか (ES)。
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.status & !self.control & EXCEPTIONS != 0
    }

    /// 状態語 (TOP、ES、B を含む)。
    #[must_use]
    pub fn status(&self) -> u16 {
        let summary = if self.pending() { SUMMARY | BUSY } else { 0 };
        self.status | summary | (u16::from(self.top & 7) << TOP_SHIFT)
    }

    /// 状態語を書く (FLDENV)。TOP も変わる。ES と B は書いた値によらず決まる。
    pub fn set_status(&mut self, status: u16) {
        self.status = status & KEPT;
        self.top = u8::try_from((status >> TOP_SHIFT) & 7).unwrap_or(0);
    }

    /// 状態語の `mask` のビットを `value` のものにする ([`KEPT`] の中だけ)。
    pub const fn set_status_bits(&mut self, mask: u16, value: u16) {
        let mask = mask & KEPT;
        self.status = (self.status & !mask) | (value & mask);
    }

    /// スタックの先頭の物理的な番号。
    #[must_use]
    pub const fn top(&self) -> u8 {
        self.top
    }

    /// TOP を `delta` だけ動かす (7 で -1)。
    pub const fn rotate(&mut self, delta: u8) {
        self.top = physical(self.top, delta);
    }

    /// ST(i)。空きなら `None`。
    #[must_use]
    pub fn st(&self, i: u8) -> Option<F80> {
        let at = physical(self.top, i);
        if self.empty & bit(at) != 0 { None } else { self.regs.get(usize::from(at)).copied() }
    }

    /// ST(i) のレジスタの中身 (空きでも、前に置いた値)。
    #[must_use]
    pub fn raw(&self, i: u8) -> F80 {
        self.regs.get(usize::from(physical(self.top, i))).copied().unwrap_or_default()
    }

    /// ST(i) を書き、空きでなくする。
    pub fn set_st(&mut self, i: u8, value: F80) {
        let at = physical(self.top, i);
        if let Some(slot) = self.regs.get_mut(usize::from(at)) {
            *slot = value;
        }
        self.empty &= !bit(at);
    }

    /// ST(i) を空きにする (FFREE)。
    pub fn free(&mut self, i: u8) {
        self.empty |= bit(physical(self.top, i));
    }

    /// 積む先 (ST(7)) が空きか。
    #[must_use]
    pub fn room(&self) -> bool {
        self.empty & bit(physical(self.top, 7)) != 0
    }

    /// TOP を一つ下げて `value` を ST(0) に置く (積む先が空きかは呼び出し側が確かめる)。
    pub fn push(&mut self, value: F80) {
        self.rotate(7);
        self.set_st(0, value);
    }

    /// ST(0) を空きにして TOP を一つ上げる。
    pub fn pop(&mut self) {
        self.free(0);
        self.rotate(1);
    }

    /// タグ語 (物理的なレジスタごとに 2 ビット: 0 有効、1 ゼロ、2 特別、3 空き)。
    #[must_use]
    pub fn tags(&self) -> u16 {
        let mut word = 0u16;
        for (at, value) in (0u8..8).zip(self.regs) {
            let tag: u16 = if self.empty & bit(at) != 0 {
                3
            } else {
                match value.class() {
                    Class::Zero => 1,
                    Class::Normal => 0,
                    Class::Denormal | Class::Infinity | Class::Quiet | Class::Signaling | Class::Unsupported => 2,
                }
            };
            word |= tag.wrapping_shl(u32::from(at).wrapping_mul(2));
        }
        word
    }

    /// タグ語を読む (FLDENV)。3 の物理的なレジスタは空き、それ以外は空きでない。
    pub fn set_tags(&mut self, tags: u16) {
        let mut empty = 0u8;
        for at in 0u8..8 {
            if tags.wrapping_shr(u32::from(at).wrapping_mul(2)) & 3 == 3 {
                empty |= bit(at);
            }
        }
        self.empty = empty;
    }
}

impl Default for Fpu {
    fn default() -> Fpu {
        Fpu::INIT
    }
}
