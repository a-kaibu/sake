//! x87 の状態: 8 つの 80 ビットのレジスタ (物理的な番号で持つ)、スタックの先頭 (TOP)、空きの印、
//! 制御語、状態語、最後の命令のアドレス。
//!
//! 状態語の ES (ビット 7) と B (ビット 15) は持たず、例外のフラグと制御語の隠しから決める (387 以後は
//! B が ES の写しで、ES は隠していない例外のフラグが立っていること)。タグ語も持たず、空きの印と
//! レジスタの値から決める (FNSTENV が書くとき、実機もレジスタの値から決め直す)。

use crate::state::Masked;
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
    ///
    /// 篩型で絞らない: 状態語へ入れるビット列で、数値としての範囲に意味は無い
    #[must_use]
    pub fn bits(self) -> u8 {
        u8::clamped(self.unmasked.bits()) | if self.stack_fault { 0x40 } else { 0 }
    }

    /// [`FloatPending::bits`] の逆。
    ///
    /// # 契約
    /// - 後: 下位 6 ビットの例外と、ビット 6 の SF (上のビットは捨てる) @test(x87_waits_raise_the_pending_float_error)
    ///
    /// 篩型で絞らない: 状態語の生のビット列なので、どのバイトも受け取る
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

/// 保存に書く x87 の状態。
#[derive(sake_save::Save)]
struct Image {
    #[save(1)]
    parts: Parts,
    #[save(2)]
    last_opcode: u16,
    #[save(3)]
    last_data: u32,
}

impl From<&Fpu> for Image {
    fn from(fpu: &Fpu) -> Image {
        Image { parts: fpu.parts(), last_opcode: fpu.last_opcode, last_data: fpu.last_data }
    }
}

/// x87 の持てない値 (範囲の外の TOP、状態語と制御語の書けないビット、12 ビットの FOP) を拒む。
impl TryFrom<Image> for Fpu {
    type Error = Image;

    fn try_from(image: Image) -> Result<Fpu, Image> {
        let mut fpu = Fpu { last_opcode: image.last_opcode, last_data: image.last_data, ..Fpu::INIT };
        fpu.set_parts(image.parts);
        if fpu.parts() == image.parts && image.last_opcode < 1 << 11 { Ok(fpu) } else { Err(image) }
    }
}

/// 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111)。
///
/// # 契約
/// - 後: 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: 状態語のフラグの並びはビットの位置で決まり、添字・長さには使わない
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
///
/// 篩型で絞らない: 状態語のフラグの並びはビットの位置で決まり、添字・長さには使わない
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
    /// - 変える: self.regs, self.empty, self.top, self.status, self.control, self.last_ip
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
    ///
    /// 篩型で絞らない: 制御語の生のビット列なので、どの 16 ビットも受け取る
    #[must_use]
    pub const fn with_control(control: u16) -> Fpu {
        Fpu { control: (control & CONTROL) | CONTROL_FIXED, ..Fpu::INIT }
    }

    /// FNINIT: レジスタの中身は残し、他は [`Fpu::INIT`] にする。
    ///
    /// # 契約
    /// - 後: レジスタの中身は残し、他は FNINIT の後の値 ([`Fpu::INIT`]) @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self
    pub const fn init(&mut self) {
        *self = Fpu { regs: self.regs, ..Fpu::INIT };
    }

    /// 制御語。
    ///
    /// # 契約
    /// - 後: 制御語 @test(fpu_registers_follow_the_stack_top)
    ///
    /// 篩型で絞らない: 制御語はビットごとに独立で、数値としての範囲に意味は無い
    #[must_use]
    pub const fn control(&self) -> u16 {
        self.control
    }

    /// 制御語を書く (FLDCW)。
    ///
    /// # 契約
    /// - 後: 制御語が `control` の書けるビットと常に 1 のビット 6 @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self.control
    ///
    /// 篩型で絞らない: 制御語の生のビット列なので、どの 16 ビットも受け取る
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub const fn set_control(&mut self, control: u16) {
        self.control = (control & CONTROL) | CONTROL_FIXED;
    }

    /// 隠していない例外のフラグが立っているか (ES)。
    ///
    /// # 契約
    /// - 後: 制御語で隠していない例外のフラグが立っていれば `true` (状態語の ES) @kani(fpu_words_round_trip) @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.status & !self.control & EXCEPTIONS != 0
    }

    /// 待っている隠していない例外 (#MF で渡すもの)。
    ///
    /// # 契約
    /// - 後: 制御語で隠していない例外のフラグと SF @test(x87_waits_raise_the_pending_float_error)
    #[must_use]
    pub const fn pending_error(&self) -> FloatPending {
        FloatPending { unmasked: Exceptions::from_bits(self.status & !self.control & EXCEPTIONS), stack_fault: self.status & STACK_FAULT != 0 }
    }

    /// 状態語 (TOP、ES、B を含む)。
    ///
    /// # 契約
    /// - 後: 持つビット (例外、SF、条件の符号) と TOP、隠していない例外があれば ES と B を立てた状態語 @kani(fpu_words_round_trip)
    ///
    /// 篩型で絞らない: 状態語はビットごとに独立で、数値としての範囲に意味は無い
    #[must_use]
    pub fn status(&self) -> u16 {
        let summary = if self.pending() { SUMMARY | BUSY } else { 0 };
        self.status | summary | (u16::from(self.top & 7) << TOP_SHIFT)
    }

    /// 状態語を書く (FLDENV)。TOP も変わる。ES と B は書いた値によらず決まる。
    ///
    /// # 契約
    /// - 後: 持つビットと TOP が `status` のもの。ES と B は書いた値によらず、隠していない例外から決まる @kani(fpu_words_round_trip)
    /// - 変える: self.status, self.top
    ///
    /// 篩型で絞らない: 状態語の生のビット列なので、どの 16 ビットも受け取る
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub const fn set_status(&mut self, status: u16) {
        self.status = status & KEPT;
        // TOP はビット 11 から 13。2048 で割った下位のバイトの 8 の剰余 (剰余なら篩型の検査器が範囲を追える)。
        let [field, _] = (status / 2048).to_le_bytes();
        self.top = field % 8;
    }

    /// 状態語の `mask` のビットを `value` のものにする ([`KEPT`] の中だけ)。
    ///
    /// # 契約
    /// - 後: 持つビットのうち `mask` のビットが `value` のもの、他は前のまま @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self.status
    ///
    /// 篩型で絞らない: 状態語のビットの組合せと値は任意
    #[flux_rs::spec(fn(&mut Self, Masked<u16>))]
    pub const fn set_status_bits(&mut self, Masked { mask, value }: Masked<u16>) {
        let mask = mask & KEPT;
        self.status = (self.status & !mask) | (value & mask);
    }

    /// スタックの先頭の物理的な番号。
    ///
    /// # 契約
    /// - 後: スタックの先頭の物理的な番号 (0 から 7) @kani(fpu_words_round_trip)
    #[must_use]
    pub const fn top(&self) -> RegBits {
        self.top
    }

    /// TOP を `delta` だけ動かす (7 で -1)。
    ///
    /// # 契約
    /// - 後: TOP が `top + delta` の下位 3 ビット (7 で一つ下げる) @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self.top
    pub const fn rotate(&mut self, delta: RegBits) {
        self.top = physical(self.top, delta);
    }

    /// ST(i)。空きなら `None`。
    ///
    /// # 契約
    /// - 拒む: ST(`i`) が空きなら `None`
    /// - 後: ST(`i`) の値 @kani(fpu_words_round_trip) @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub fn st(&self, i: RegBits) -> Option<F80> {
        let at = physical(self.top, i);
        if self.empty & bit(at) != 0 { None } else { self.regs.get(usize::from(at)).copied() }
    }

    /// ST(i) のレジスタの中身 (空きでも、前に置いた値)。
    ///
    /// # 契約
    /// - 後: ST(`i`) のレジスタの中身 (空きでも、前に置いた値) @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub fn raw(&self, i: RegBits) -> F80 {
        self.regs.get(usize::from(physical(self.top, i))).copied().absent_default(Absent::PastEnd)
    }

    /// ST(0) から ST(7) のレジスタの中身をこの順に (空きでも、前に置いた値。FXSAVE・FSAVE の並び)。
    ///
    /// # 契約
    /// - 後: 位置 `i` が ST(`i`) のレジスタの中身 @test(a_saved_context_restores_the_same_fpu)
    #[must_use]
    pub fn stack(&self) -> [F80; 8] {
        let mut values = self.regs;
        values.rotate_left(usize::from(self.top));
        values
    }

    /// ST(0) から ST(7) のレジスタの中身をこの順に書く (空きの印は変えない。FXRSTOR・FRSTOR は後でタグから決める)。
    ///
    /// # 契約
    /// - 後: ST(`i`) のレジスタの中身が `values` の位置 `i` @test(a_saved_context_restores_the_same_fpu)
    /// - 変える: self.regs
    #[flux_rs::spec(fn(&mut Self, [F80; 8]))]
    pub fn set_stack(&mut self, values: [F80; 8]) {
        let mut regs = values;
        regs.rotate_right(usize::from(self.top));
        self.regs = regs;
    }

    /// ST(i) を書き、空きでなくする。
    ///
    /// # 契約
    /// - 後: ST(`i`) が `value` で空きでない @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self.regs, self.empty
    pub fn set_st(&mut self, i: RegBits, value: F80) {
        let at = physical(self.top, i);
        if let Some(slot) = self.regs.get_mut(usize::from(at)) {
            *slot = value;
        }
        self.empty &= !bit(at);
    }

    /// ST(i) を空きにする (FFREE)。
    ///
    /// # 契約
    /// - 後: ST(`i`) が空き (中身は残る) @test(fpu_registers_follow_the_stack_top)
    /// - 変える: self.empty
    pub const fn free(&mut self, i: RegBits) {
        self.empty |= bit(physical(self.top, i));
    }

    /// 積む先 (ST(7)) が空きか。
    ///
    /// # 契約
    /// - 後: 積む先 ST(7) が空きなら `true` @kani(fpu_words_round_trip)
    #[must_use]
    pub const fn room(&self) -> bool {
        self.empty & bit(physical(self.top, 7)) != 0
    }

    /// TOP を一つ下げて `value` を ST(0) に置く (積む先が空きかは呼び出し側が確かめる)。
    ///
    /// # 契約
    /// - 前: 積む先 (ST(7)) は空き @caller
    /// - 後: TOP を一つ下げ、ST(0) が `value` で空きでない @kani(fpu_words_round_trip)
    /// - 変える: self.top, self.regs, self.empty
    pub fn push(&mut self, value: F80) {
        self.rotate(7);
        self.set_st(0, value);
    }

    /// ST(0) を空きにして TOP を一つ上げる。
    ///
    /// # 契約
    /// - 後: 前の ST(0) が空きで、TOP を一つ上げた @kani(fpu_words_round_trip)
    /// - 変える: self.empty, self.top
    pub const fn pop(&mut self) {
        self.free(0);
        self.rotate(1);
    }

    /// タグ語 (物理的なレジスタごとに 2 ビット: 0 有効、1 ゼロ、2 特別、3 空き)。
    ///
    /// # 契約
    /// - 後: 物理的なレジスタごとの 2 ビット (空きは 3、空きでなければ 0 は 1、正規化数は 0、他は 2) @kani(fpu_words_round_trip)
    ///
    /// 篩型で絞らない: タグ語はレジスタごとの 2 ビットの並びで、数値としての範囲に意味は無い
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
    ///
    /// # 契約
    /// - 後: タグが 3 の物理的なレジスタだけが空き @kani(fpu_words_round_trip)
    /// - 変える: self.empty
    ///
    /// 篩型で絞らない: タグ語の生のビット列なので、どの 16 ビットも受け取る
    #[flux_rs::spec(fn(&mut Self, u16))]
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

/// MMX の状態に移った x87 の状態 (TOP が 0 で、全てのレジスタが空きでない)。作れるのは [`Fpu::enter_mmx`] だけで、
/// MM レジスタを書くのはこれを通す (移らずに MM レジスタを書くことは書けない)。
pub struct MmxState<'a> {
    /// 移った x87 の状態。
    fpu: &'a mut Fpu,
}

impl MmxState<'_> {
    /// MM`i` を `value` にする: 物理的なレジスタ R`i` の仮数を `value`、符号と指数 (ビット 64 から 79) を全て 1 にする。
    ///
    /// # 契約
    /// - 後: R(`i` の下位 3 ビット) が仮数 `value`・符号と指数が 0xFFFF @test(mmx_registers_overlap_the_x87_registers)
    /// - 変える: self.fpu
    ///
    /// 篩型で絞らない: MM レジスタの値は生のビットの並びで、番号は下位 3 ビットだけを使うので全ての値を受け付ける
    #[flux_rs::spec(fn(&mut Self, RegBits, u64))]
    pub fn set(&mut self, i: RegBits, value: u64) {
        if let Some(slot) = self.fpu.regs.get_mut(usize::from(i % 8)) {
            *slot = F80 { significand: value, sign_exponent: u16::MAX };
        }
    }
}

impl Fpu {
    /// MM`i` (物理的なレジスタ R`i` の仮数。空きでも、前に置いた値)。
    ///
    /// # 契約
    /// - 後: R(`i` の下位 3 ビット) の仮数 @test(mmx_registers_overlap_the_x87_registers)
    ///
    /// 篩型で絞らない: MM レジスタの値は生のビットの並びで、番号は下位 3 ビットだけを使うので全ての値を受け付ける
    #[must_use]
    pub fn mm(&self, i: RegBits) -> u64 {
        self.regs.get(usize::from(i % 8)).map(|reg| reg.significand).absent(Absent::PastEnd, 0)
    }

    /// x87 から MMX の状態へ移る (EMMS の他の MMX の命令の完了): TOP を 0、全てのレジスタを空きでなくする。
    /// 状態語の他のビット・制御語・FIP・FOP・FDP は変えない (Intel SDM 9.5.1 表 9-2)。
    ///
    /// # 契約
    /// - 後: TOP が 0 で全てのレジスタが空きでない。MM レジスタを書ける印を返す @test(mmx_registers_overlap_the_x87_registers) @test(mmx_instructions_enter_the_mmx_state)
    /// - 変える: self
    pub const fn enter_mmx(&mut self) -> MmxState<'_> {
        self.top = 0;
        self.empty = 0;
        MmxState { fpu: self }
    }

    /// TOP を 0 にする (空きの印・他は変えない)。MMX の命令がメモリへ書けなかったとき、Intel の実機は TOP だけを 0 にする。
    ///
    /// # 契約
    /// - 後: TOP が 0 @test(mmx_store_faults_keep_the_measured_transition)
    /// - 変える: self.top
    pub const fn clear_top(&mut self) {
        self.top = 0;
    }

    /// EMMS: TOP を 0、全てのレジスタを空きにする (中身・状態語の他のビット・制御語・FIP・FOP・FDP は変えない。
    /// Intel SDM 9.5.1 表 9-2)。
    ///
    /// # 契約
    /// - 後: TOP が 0 で全てのレジスタが空き @test(mmx_registers_overlap_the_x87_registers)
    /// - 変える: self.top, self.empty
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
mod tests {
    use super::*;

    #[test]
    fn x87_parts_round_trip() {
        let mut fpu = Fpu::with_control(0x027F);
        fpu.push(F80::ONE);
        fpu.set_status_bits(Masked { mask: C1 | C3 | 0x20, value: C1 | 0x20 });
        let parts = fpu.parts();
        let mut other = Fpu { last_opcode: 0x123, last_data: 0x456, ..Fpu::INIT };
        other.set_parts(parts);
        assert_eq!(Fpu { last_opcode: 0, last_data: 0, ..other }, fpu);
        assert_eq!((other.last_opcode, other.last_data), (0x123, 0x456));
        // 範囲の外のビットは落とす。
        other.set_parts(Parts { top: 0xF9, status: 0xFFFF, control: 0xFFFF, ..parts });
        assert_eq!((other.top(), other.status() & !(7 << 11), other.control()), (1, KEPT, CONTROL | CONTROL_FIXED));
    }

    #[test]
    fn fpu_registers_follow_the_stack_top() {
        let mut fpu = Fpu::with_control(0xFFFF);
        assert_eq!(fpu.control(), CONTROL | CONTROL_FIXED);
        fpu.set_control(0);
        assert_eq!(fpu.control(), CONTROL_FIXED);
        // 隠していない例外のフラグが立てば ES。
        fpu.set_status_bits(Masked { mask: 0xFFFF, value: 0x01 });
        assert!(fpu.pending());
        fpu.set_status_bits(Masked { mask: EXCEPTIONS, value: 0 });
        assert!(!fpu.pending());
        fpu.set_status_bits(Masked { mask: C0 | C3, value: C3 });
        assert_eq!(fpu.status() & CONDITIONS, C3);
        // ST(i) は TOP からの相対。空きの印は物理的なレジスタごと。
        fpu.set_st(1, F80::ONE);
        assert_eq!((fpu.st(1), fpu.st(0)), (Some(F80::ONE), None));
        fpu.rotate(1);
        assert_eq!((fpu.top(), fpu.st(0)), (1, Some(F80::ONE)));
        fpu.free(0);
        assert_eq!((fpu.st(0), fpu.raw(0)), (None, F80::ONE));
        fpu.rotate(7);
        assert_eq!(fpu.top(), 0);
        // FNINIT はレジスタの中身を残す。
        fpu.set_st(1, F80::ONE);
        fpu.init();
        assert_eq!((fpu.top(), fpu.st(1), fpu.raw(1), fpu.control()), (0, None, F80::ONE, CONTROL_INIT));
    }

    /// 空きの印は物理的な番号ごとに別の一つのビットで、状態語を書けば TOP はビット 11 から 13 から読み、
    /// 持つビットはそのまま残る。
    #[test]
    fn empty_bits_and_the_top_field_are_per_register() {
        for physical in 0..8u8 {
            assert_eq!(bit(physical), 1u8 << physical);
        }
        let mut fpu = Fpu::INIT;
        for top in 0..8u16 {
            for other in [0u16, KEPT, !(7 << 11)] {
                fpu.set_status((top << 11) | other);
                assert_eq!(u16::from(fpu.top()), top);
                assert_eq!(fpu.status() & KEPT, other & KEPT);
            }
        }
    }
}
