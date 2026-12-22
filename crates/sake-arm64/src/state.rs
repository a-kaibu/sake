//! CPU の状態: 汎用レジスタ、SP、PC、条件フラグ、スレッドの基底、排他の印。

use crate::bits::{low32, wide};
use crate::fp::{Control, Status};

/// 汎用レジスタの演算の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 32 ビット (W レジスタ)。書くと上の 32 ビットは 0 になる。
    W,
    /// 64 ビット (X レジスタ)。
    X,
}

impl Size {
    /// 命令の sf のビットから決める。
    ///
    /// # 契約
    /// - 後: `sf` なら X、でなければ W @flux @test(sizes_cut_values_to_their_bits)
    #[flux_rs::spec(fn(sf: bool) -> Size[if sf { Size::X } else { Size::W }])]
    #[must_use]
    pub const fn from_sf(sf: bool) -> Size {
        if sf { Size::X } else { Size::W }
    }

    /// ビット数。
    ///
    /// # 契約
    /// - 後: W なら 32、X なら 64 @flux @test(sizes_cut_values_to_their_bits)
    #[flux_rs::spec(fn(Self[@s]) -> u32[if s == Size::W { 32 } else { 64 }])]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Size::W => 32,
            Size::X => 64,
        }
    }

    /// `value` をこの幅に切り詰める。
    ///
    /// # 契約
    /// - 後: W なら下位 32 ビット、X なら `value` のまま @test(sizes_cut_values_to_their_bits) @kani(additions_stay_in_size)
    ///
    /// 篩型で絞らない: 値はビットの並びで、切り詰めの関係は篩型に載らない
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    #[must_use]
    pub const fn cut(self, value: u64) -> u64 {
        match self {
            Size::W => wide(low32(value)),
            Size::X => value,
        }
    }

    /// 最上位のビット。
    ///
    /// # 契約
    /// - 後: この幅の最上位のビットだけが 1 の値 @test(sizes_cut_values_to_their_bits)
    ///
    /// 篩型で絞らない: ビットの印で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    #[must_use]
    pub const fn sign(self) -> u64 {
        match self {
            Size::W => 1 << 31,
            Size::X => 1 << 63,
        }
    }
}

/// X0 から X30 の番号 (0 から 30。範囲は篩型の不変条件が守る)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(0 <= n && n <= 30)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Index(#[flux_rs::field(u8[n])] u8);

impl Index {
    /// 関数の戻り先のレジスタ (LR)。
    pub const LR: Index = Index(30);
    /// 関数と OS の答えのレジスタ (X0)。
    pub const RESULT: Index = Index(0);

    /// 番号 `n` のレジスタ。31 以上は `None` (31 は命令ごとに SP か 0 を指す)。
    ///
    /// # 契約
    /// - 拒む: 31 以上なら `None` @flux
    /// - 後: 番号 `n` @flux @test(registers_read_back_what_was_written)
    #[flux_rs::sig(fn(n: u8) -> Option<Index[n]>)]
    #[must_use]
    pub const fn new(n: u8) -> Option<Index> {
        if n <= 30 { Some(Index(n)) } else { None }
    }

    /// 番号。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 30) @flux
    #[flux_rs::sig(fn(Index[@n]) -> u8[n])]
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// 配列の位置としての番号。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 30) @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: バイト列から組んだ整数の値を Flux は追えない。使う側は配列を `get` で引き、範囲に頼らない
    #[flux_rs::spec(fn(Index) -> usize)]
    #[must_use]
    pub const fn get(self) -> usize {
        // u8 から usize への広げ方。const fn では From が呼べないので、バイト列から組む。
        let mut bytes = [0; size_of::<usize>()];
        bytes[0] = self.0;
        usize::from_le_bytes(bytes)
    }
}

/// 命令が指す汎用レジスタ。番号 31 が SP か 0 のどちらを指すかは命令ごとに決まるので、解読器が一度だけ決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gpr {
    /// X0 から X30。
    X(Index),
    /// スタックポインタ。
    Sp,
    /// 読むと 0、書いても捨てるレジスタ (XZR・WZR)。
    Zero,
}

/// SIMD のレジスタ V0 から V31 の番号 (0 から 31。範囲は篩型の不変条件が守る)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(0 <= n && n <= 31)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Vreg(#[flux_rs::field(u8[n])] u8);

impl Vreg {
    /// 番号 `n` (32 を法とする) のレジスタ。
    ///
    /// # 契約
    /// - 後: 番号 `n % 32` @flux @test(registers_read_back_what_was_written)
    #[flux_rs::sig(fn(n: u8) -> Vreg[n % 32])]
    #[must_use]
    pub const fn new(n: u8) -> Vreg {
        Vreg(n % 32)
    }

    /// 番号。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 31) @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: 使う側は配列を `get` で引き、範囲に頼らない
    #[flux_rs::spec(fn(Vreg) -> usize)]
    #[must_use]
    pub fn get(self) -> usize {
        usize::from(self.0)
    }

    /// 番号 (一バイト)。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 31) @flux @test(registers_read_back_what_was_written)
    #[flux_rs::spec(fn(Vreg[@n]) -> u8{v: v == n && v <= 31})]
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// `distance` だけ後のレジスタ (V31 の次は V0)。
    ///
    /// # 契約
    /// - 後: 番号の和を 32 で割った余りのレジスタ @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: 番号は 32 を法として回る
    #[flux_rs::spec(fn(Vreg, u32) -> Vreg)]
    #[must_use]
    pub const fn after(self, distance: u32) -> Vreg {
        Vreg::new(self.0.wrapping_add(distance.to_le_bytes()[0]))
    }
}

/// 条件フラグ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nzcv {
    /// 負。
    pub n: bool,
    /// ゼロ。
    pub z: bool,
    /// 桁上がり (引き算では、借りが無いとき 1)。
    pub c: bool,
    /// 符号つきの桁あふれ。
    pub v: bool,
}

impl Nzcv {
    /// 全て 0。
    pub const CLEAR: Nzcv = Nzcv { n: false, z: false, c: false, v: false };

    /// 命令の中の 4 ビット (N が 8、Z が 4、C が 2、V が 1) から作る。
    ///
    /// # 契約
    /// - 後: `bits` の下位 4 ビットのフラグ @test(flags_round_trip_through_the_system_register)
    ///
    /// 篩型で絞らない: ビットの組はどの値も受け取り、下位 4 ビットだけを読む
    #[flux_rs::spec(fn(u32) -> Nzcv)]
    #[must_use]
    pub const fn from_bits(bits: u32) -> Nzcv {
        Nzcv { n: bits & 8 != 0, z: bits & 4 != 0, c: bits & 2 != 0, v: bits & 1 != 0 }
    }

    /// システムレジスタ NZCV の値 (N がビット 31、V がビット 28、他は 0)。
    ///
    /// # 契約
    /// - 後: NZCV の値 @test(flags_round_trip_through_the_system_register)
    ///
    /// 篩型で絞らない: ビットの組で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    #[must_use]
    pub const fn register(self) -> u64 {
        (if self.n { 1 << 31 } else { 0 })
            | (if self.z { 1 << 30 } else { 0 })
            | (if self.c { 1 << 29 } else { 0 })
            | (if self.v { 1 << 28 } else { 0 })
    }

    /// システムレジスタ NZCV へ `value` を書いた後のフラグ。
    ///
    /// # 契約
    /// - 後: `value` のビット 31 から 28 のフラグ (他のビットは読まない) @test(flags_round_trip_through_the_system_register)
    ///
    /// 篩型で絞らない: レジスタへ書く値はどの 64 ビットも受け取る
    #[flux_rs::spec(fn(u64) -> Nzcv)]
    #[must_use]
    pub const fn from_register(value: u64) -> Nzcv {
        Nzcv::from_bits(low32(value) >> 28)
    }
}

/// 一度に触れるメモリの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
    /// 16 バイト (X レジスタ二つ)。
    B16,
}

impl Span {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8・16 のどれか @flux @test(spans_are_powers_of_two)
    #[flux_rs::spec(fn(Self) -> u64{v: 1 <= v && v <= 16})]
    #[must_use]
    pub const fn bytes(self) -> u64 {
        match self {
            Span::B1 => 1,
            Span::B2 => 2,
            Span::B4 => 4,
            Span::B8 => 8,
            Span::B16 => 16,
        }
    }

    /// `value` の、この大きさに入る下位のビット。
    ///
    /// # 契約
    /// - 後: 上のビットを 0 にした値 @test(spans_are_powers_of_two)
    ///
    /// 篩型で絞らない: 値はビットの並びで、切り詰めの関係は篩型に載らない
    #[flux_rs::spec(fn(Self, u128) -> u128)]
    #[must_use]
    pub const fn cut(self, value: u128) -> u128 {
        match self {
            Span::B1 => value & 0xFF,
            Span::B2 => value & 0xFFFF,
            Span::B4 => value & 0xFFFF_FFFF,
            Span::B8 => value & 0xFFFF_FFFF_FFFF_FFFF,
            Span::B16 => value,
        }
    }
}

/// 排他の読み出し (LDXR など) がつけた印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reservation {
    /// 読んだ番地。
    pub addr: u64,
    /// 読んだ大きさ。
    pub span: Span,
}

/// 番地 `at` の、CPU が見る番地。
///
/// 上の 8 ビット (札) は番地の選び方に使われず、読み書きする番地でもレジスタから飛ぶ先でも除かれる: Linux も macOS も、利用者の番地に
/// この動き (TCR_EL1 の TBI0) を選ぶ。レジスタの値には札が残る。
///
/// # 契約
/// - 後: ビット 55 が 0 (利用者の番地) なら上の 8 ビットを 0 にした番地、1 (OS の番地) なら `at` @kani(tags_are_not_part_of_an_address)
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(u64) -> u64)]
#[must_use]
pub const fn untagged(at: u64) -> u64 {
    if at & 1 << 55 == 0 { at & 0x00FF_FFFF_FFFF_FFFF } else { at }
}

/// 一つのスレッドの CPU の状態 (EL0 から見えるもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cpu {
    x: [u64; 31],
    v: [u128; 32],
    /// スタックポインタ。
    pub sp: u64,
    /// 次に実行する命令の番地。
    pub pc: u64,
    /// 条件フラグ。
    pub nzcv: Nzcv,
    /// `FPCR`: 浮動小数点の動きの決め方。
    pub control: Control,
    /// `FPSR`: 浮動小数点の例外の積み重ね。
    pub status: Status,
    /// `TPIDR_EL0`: 利用者のコードが読み書きするスレッドの基底。
    pub tpidr: u64,
    /// `TPIDRRO_EL0`: OS だけが書くスレッドの基底。
    pub tpidrro: u64,
    /// 排他の印。排他の書き込みは、同じ番地と大きさの印が残っているときだけ書く。
    ///
    /// 印を消すのは、この CPU の排他の書き込み・CLREX・SVC と、実行の統括である。統括は、このスレッドを止めて
    /// 他のスレッドを走らせる時と、例外を届ける時に `None` にする (実機では例外から戻る命令が消す)。
    pub reservation: Option<Reservation>,
}

impl Cpu {
    /// 全てのレジスタが 0 で、`pc` から始まる状態。
    ///
    /// # 契約
    /// - 後: レジスタ・SP・フラグ・FPCR・FPSR・スレッドの基底が 0 で、排他の印が無く、PC が `pc` @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: どの 64 ビットの番地からでも始めうる
    #[flux_rs::spec(fn(u64) -> Cpu)]
    #[must_use]
    pub const fn new(pc: u64) -> Cpu {
        Cpu {
            x: [0; 31],
            v: [0; 32],
            sp: 0,
            pc,
            nzcv: Nzcv::CLEAR,
            control: Control::START,
            status: Status::CLEAR,
            tpidr: 0,
            tpidrro: 0,
            reservation: None,
        }
    }

    /// レジスタ `reg` の 64 ビットの値。
    ///
    /// # 契約
    /// - 後: X レジスタか SP の値。Zero なら 0 @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: レジスタにはどの値も入りうる
    #[flux_rs::spec(fn(&Self, Gpr) -> u64)]
    #[must_use]
    pub fn get(&self, reg: Gpr) -> u64 {
        match reg {
            Gpr::X(index) => self.x.get(index.get()).copied().unwrap_or(0),
            Gpr::Sp => self.sp,
            Gpr::Zero => 0,
        }
    }

    /// X0 から X8 の値。OS を呼ぶとき、引数と番号はこの中にある。
    ///
    /// # 契約
    /// - 後: 番号の順の九つの値 @test(registers_read_back_what_was_written)
    #[flux_rs::spec(fn(&Self) -> [u64; _])]
    #[must_use]
    pub const fn first_nine(&self) -> [u64; 9] {
        let [x0, x1, x2, x3, x4, x5, x6, x7, x8, ..] = self.x;
        [x0, x1, x2, x3, x4, x5, x6, x7, x8]
    }

    /// レジスタ `reg` へ、幅 `size` に切り詰めた `value` を書く (W なら上の 32 ビットは 0 になる)。
    ///
    /// # 契約
    /// - 後: `reg` の値が切り詰めた `value` (Zero なら何も変わらない) @test(registers_read_back_what_was_written)
    /// - 変える: self.x, self.sp
    ///
    /// 篩型で絞らない: レジスタにはどの値も入りうる
    #[flux_rs::spec(fn(&mut Self, Gpr, Size, u64))]
    pub fn set(&mut self, reg: Gpr, size: Size, value: u64) {
        let value = size.cut(value);
        match reg {
            Gpr::X(index) => {
                if let Some(slot) = self.x.get_mut(index.get()) {
                    *slot = value;
                }
            }
            Gpr::Sp => self.sp = value,
            Gpr::Zero => {}
        }
    }

    /// SIMD のレジスタ `reg` の 128 ビットの値。
    ///
    /// # 契約
    /// - 後: レジスタの値 @test(registers_read_back_what_was_written)
    ///
    /// 篩型で絞らない: レジスタにはどの値も入りうる
    #[flux_rs::spec(fn(&Self, Vreg) -> u128)]
    #[must_use]
    pub fn vector(&self, reg: Vreg) -> u128 {
        self.v.get(reg.get()).copied().unwrap_or(0)
    }

    /// SIMD のレジスタ `reg` へ書く。
    ///
    /// # 契約
    /// - 後: `reg` の値が `value` @test(registers_read_back_what_was_written)
    /// - 変える: self.v
    ///
    /// 篩型で絞らない: レジスタにはどの値も入りうる
    #[flux_rs::spec(fn(&mut Self, Vreg, u128))]
    pub fn set_vector(&mut self, reg: Vreg, value: u128) {
        if let Some(slot) = self.v.get_mut(reg.get()) {
            *slot = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_cut_values_to_their_bits() {
        assert_eq!((Size::from_sf(false), Size::from_sf(true)), (Size::W, Size::X));
        assert_eq!((Size::W.bits(), Size::X.bits()), (32, 64));
        assert_eq!(Size::W.cut(u64::MAX), 0xFFFF_FFFF);
        assert_eq!(Size::X.cut(u64::MAX), u64::MAX);
        assert_eq!((Size::W.sign(), Size::X.sign()), (0x8000_0000, 0x8000_0000_0000_0000));
    }

    #[test]
    fn spans_are_powers_of_two() {
        for (at, span) in [Span::B1, Span::B2, Span::B4, Span::B8, Span::B16].into_iter().enumerate() {
            assert_eq!(span.bytes(), 1 << at);
            assert_eq!(u64::from(span.cut(u128::MAX).count_ones()), span.bytes() * 8);
            assert_eq!(u64::from(span.cut(u128::MAX).trailing_ones()), span.bytes() * 8);
        }
    }

    #[test]
    fn registers_read_back_what_was_written() {
        let mut cpu = Cpu::new(0x1000);
        assert_eq!((cpu.pc, cpu.sp, cpu.nzcv), (0x1000, 0, Nzcv::CLEAR));
        for n in 0..=30u8 {
            let index = Index::new(n).unwrap();
            assert_eq!(index.get(), usize::from(n));
            cpu.set(Gpr::X(index), Size::X, u64::MAX - u64::from(n));
        }
        assert_eq!(Index::new(31), None);
        assert_eq!((Index::LR, Index::RESULT), (Index::new(30).unwrap(), Index::new(0).unwrap()));
        assert_eq!(cpu.first_nine(), [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|n| cpu.get(Gpr::X(Index::new(n).unwrap()))));
        cpu.set(Gpr::Zero, Size::X, 5);
        cpu.set(Gpr::Sp, Size::X, 0x7000);
        for n in 0..=30u8 {
            assert_eq!(cpu.get(Gpr::X(Index::new(n).unwrap())), u64::MAX - u64::from(n));
        }
        assert_eq!((cpu.get(Gpr::Zero), cpu.get(Gpr::Sp)), (0, 0x7000));
        for n in 0..32u8 {
            assert_eq!(Vreg::new(n).get(), usize::from(n));
            cpu.set_vector(Vreg::new(n), u128::MAX - u128::from(n));
        }
        for n in 0..32u8 {
            assert_eq!(cpu.vector(Vreg::new(n)), u128::MAX - u128::from(n));
        }
        assert_eq!((Vreg::new(30).after(3), Vreg::new(32)), (Vreg::new(1), Vreg::new(0)));
        // W の書き込みは上の 32 ビットを 0 にする。
        cpu.set(Gpr::X(Index::LR), Size::W, 0xFFFF_FFFF_0000_0001);
        assert_eq!(cpu.get(Gpr::X(Index::LR)), 1);
    }

    #[test]
    fn flags_round_trip_through_the_system_register() {
        for bits in 0..16 {
            let flags = Nzcv::from_bits(bits);
            assert_eq!(flags.register(), u64::from(bits) << 28);
            assert_eq!(Nzcv::from_register(flags.register() | 0xFFFF_FFFF_0FFF_FFFF), flags);
        }
    }
}
