//! 後で計算するフラグ。

use sake_cpu::Width;
use super::{Value};

/// 遅延したフラグの演算の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LazyKind {
    /// `a + b` (ADD・INC)。
    Add,
    /// `a - b` (SUB・CMP・DEC・NEG)。
    Sub,
    /// ビットごとの演算の結果 `a` (AND・OR・XOR・TEST)。
    Logic,
    /// `a + b + CF` (ADC)。CF は `prior` のビット 0 から読む。
    Adc,
    /// `a - b - CF` (SBB)。CF は `prior` のビット 0 から読む。
    Sbb,
    /// `a << b` (SHL)。`b` は回数で、0 でないこと (0 ならフラグを変えないので遅延の形にできない) が契約。
    Shl,
    /// `a >> b` (SHR・論理)。`b` は回数で、0 でないことが契約。
    Shr,
    /// `a >> b` (SAR・算術)。`b` は回数で、0 でないことが契約。
    Sar,
}

/// 遅延したフラグの演算: 種類・幅 (`B` は CPU の幅の型、既定は 32 ビットの x86) と、CF を前の値のまま残すか (INC・DEC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyOp<B = Width> {
    /// 種類。
    pub kind: LazyKind,
    /// 幅。
    pub width: B,
    /// CF を前の値のまま残すか。
    pub keeps_carry: bool,
}

impl<B: Copy> LazyOp<B> {
    /// 演算が決める EFLAGS のビット (STATUS、CF を残すなら CF を除く)。
    ///
    /// # 契約
    /// - 後: STATUS (CF を残すなら CF を除く) @test(lazy_flags_match_the_reference_alu)
    #[must_use]
    pub const fn defines(self) -> u32 {
        if self.keeps_carry { sake_cpu::Flags::STATUS & !sake_cpu::Flags::CF } else { sake_cpu::Flags::STATUS }
    }
}

impl LazyOp {
    /// 全ての演算 ([`LazyOp::code`] の順)。
    pub const ALL: [LazyOp; 48] = [
        LazyOp { kind: LazyKind::Add, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Add, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Add, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Adc, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Adc, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Adc, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Adc, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Adc, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Adc, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Sbb, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Sbb, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Sbb, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Sbb, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Sbb, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Sbb, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Shl, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Shl, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Shl, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Shl, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Shl, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Shl, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Shr, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Shr, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Shr, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Shr, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Shr, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Shr, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Sar, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Sar, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Sar, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Sar, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Sar, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Sar, width: Width::W32, keeps_carry: true },
    ];

    /// 状態の記憶に置く番号 (1 から 48、0 は「遅延していない」。ADC・SBB・シフトは CF を残さないので偶数だけ)。CF を残す演算は偶数 (下位ビットが 0)、CF を決める演算は奇数。
    ///
    /// # 契約
    /// - 後: 1 から 48 の番号 (ALL の位置 + 1、CF を残す演算は偶数) @test(lazy_codes_round_trip)
    #[must_use]
    #[flux_rs::spec(fn(LazyOp) -> u32{v: 1 <= v && v <= 48})]
    pub const fn code(self) -> u32 {
        let kind: u32 = match self.kind {
            LazyKind::Add => 1,
            LazyKind::Sub => 7,
            LazyKind::Logic => 13,
            LazyKind::Adc => 19,
            LazyKind::Sbb => 25,
            LazyKind::Shl => 31,
            LazyKind::Shr => 37,
            LazyKind::Sar => 43,
        };
        let width: u32 = match self.width {
            Width::W8 => 0,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        let keeps: u32 = if self.keeps_carry { 1 } else { 0 };
        kind.wrapping_add(width).wrapping_add(keeps)
    }

    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 拒む: 1 から 48 でなければ `None`
    /// - 後: code の逆 @test(lazy_codes_round_trip)
    #[must_use]
    pub fn from_code(code: u32) -> Option<LazyOp> {
        // 番号は 1 からの並びの位置なので、探さずに引く。
        let at = usize::try_from(code.checked_sub(1)?).ok()?;
        LazyOp::ALL.get(at).copied()
    }

    /// 遅延したフラグを作った EFLAGS: `prior` の決めないビットはそのまま、決めるビットは参照実行器の alu の値。
    ///
    /// # 契約
    /// - 後: `prior` の defines の外のビット (常に 1 のビット 1 も `prior` のまま。Wasm の式と同じく足さない) と、sake-cpu の alu (add・sub・logic、引数は幅に切る) の状態フラグの defines のビットを合わせた値 @test(lazy_flags_match_the_reference_alu)
    #[must_use]
    pub const fn apply(self, sake_isa::Operands { a, b }: sake_isa::Operands<u32>, prior: u32) -> u32 {
        let carry = prior & sake_cpu::Flags::CF != 0;
        let update = match self.kind {
            LazyKind::Add => sake_cpu::alu::add(self.width, sake_isa::Operands { a, b }, false).1,
            LazyKind::Sub => sake_cpu::alu::sub(self.width, sake_isa::Operands { a, b }, false).1,
            LazyKind::Logic => sake_cpu::alu::logic(self.width, a).1,
            LazyKind::Adc => sake_cpu::alu::add(self.width, sake_isa::Operands { a, b }, carry).1,
            LazyKind::Sbb => sake_cpu::alu::sub(self.width, sake_isa::Operands { a, b }, carry).1,
            // 参照実行器にそのまま委ねる (回数 0 は「変えない」と読む)。遅延の形に載るのは 0 でない
            // 回数だけという契約は、最適化の段の式が回数 0 を織り込まないからで、ここでは気にしなくてよい。
            LazyKind::Shl => sake_cpu::alu::shift(sake_cpu::alu::Shift::Shl, self.width, a, sake_cpu::alu::Turns(b), sake_cpu::Flags::from_bits(prior)).1,
            LazyKind::Shr => sake_cpu::alu::shift(sake_cpu::alu::Shift::Shr, self.width, a, sake_cpu::alu::Turns(b), sake_cpu::Flags::from_bits(prior)).1,
            LazyKind::Sar => sake_cpu::alu::shift(sake_cpu::alu::Shift::Sar, self.width, a, sake_cpu::alu::Turns(b), sake_cpu::Flags::from_bits(prior)).1,
        };
        let defined = update.within(self.defines()).apply(sake_cpu::Flags::from_bits(prior)).bits();
        (prior & !self.defines()) | (defined & self.defines())
    }
}

/// 遅延したフラグ: statepoint の EFLAGS が `op.apply(a, b, prior)` と同じ値であること。最適化の段は、EFLAGS を
/// 作らずに演算と引数を状態へ置ける (読む所で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lazy<O = LazyOp> {
    /// 演算。
    pub op: O,
    /// 一つ目の引数 (論理演算は結果)。
    pub a: Value,
    /// 二つ目の引数 (論理演算は使わない)。
    pub b: Value,
    /// 演算の前の EFLAGS (演算が決めないビットだけを使う)。
    pub prior: Value,
}

impl<O> Lazy<O> {
    /// 使う値 (a、b、prior の順)。
    ///
    /// # 契約
    /// - 後: a、b、prior @test(simplify_is_equivalent_on_random_blocks)
    pub fn values(self) -> impl Iterator<Item = Value> {
        [self.a, self.b, self.prior].into_iter()
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: a、b、prior を `map` で置き換えた遅延したフラグ @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> Lazy<O> {
        Lazy { op: self.op, a: map(self.a), b: map(self.b), prior: map(self.prior) }
    }
}
