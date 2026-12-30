//! CPU の状態: 汎用レジスタ、SP、PC、条件フラグ、スレッドの基底、排他の印。

use sake_num::{Absent, OrAbsent as _};

use crate::fp::{Control, Status};

mod register;
mod value;

pub use self::register::{Gpr, Index, Size, Vreg};
pub use self::value::{Nzcv, Span};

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
    #[must_use]
    pub fn get(&self, reg: Gpr) -> u64 {
        match reg {
            Gpr::X(index) => self.x.get(index.get()).copied().absent(Absent::PastEnd, 0),
            Gpr::Sp => self.sp,
            Gpr::Zero => 0,
        }
    }

    /// X0 から X8 の値。OS を呼ぶとき、引数と番号はこの中にある。
    ///
    /// # 契約
    /// - 後: 番号の順の九つの値 @test(registers_read_back_what_was_written)
    #[must_use]
    pub const fn first_nine(&self) -> [u64; 9] {
        let [x0, x1, x2, x3, x4, x5, x6, x7, x8, ..] = self.x;
        [x0, x1, x2, x3, x4, x5, x6, x7, x8]
    }

    /// レジスタ `reg` へ、幅 `size` に切り詰めた `value` を書く (W なら上の 32 ビットは 0 になる)。
    ///
    /// # 契約
    /// - 後: `reg` の値が切り詰めた `value` (Zero なら何も変わらない) @test(registers_read_back_what_was_written)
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
    #[must_use]
    pub fn vector(&self, reg: Vreg) -> u128 {
        self.v.get(reg.get()).copied().absent(Absent::PastEnd, 0)
    }

    /// SIMD のレジスタ `reg` へ書く。
    ///
    /// # 契約
    /// - 後: `reg` の値が `value` @test(registers_read_back_what_was_written)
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
