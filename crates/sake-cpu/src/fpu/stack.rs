//! レジスタの積み重ねとタグ。

use sake_num::{Absent, OrAbsent as _};
use crate::f80::{Class, F80};
use crate::state::RegBits;
use super::{Fpu, bit, physical};

impl Fpu {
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
    pub fn push(&mut self, value: F80) {
        self.rotate(7);
        self.set_st(0, value);
    }

    /// ST(0) を空きにして TOP を一つ上げる。
    ///
    /// # 契約
    /// - 後: 前の ST(0) が空きで、TOP を一つ上げた @kani(fpu_words_round_trip)
    pub const fn pop(&mut self) {
        self.free(0);
        self.rotate(1);
    }

    /// タグ語 (物理的なレジスタごとに 2 ビット: 0 有効、1 ゼロ、2 特別、3 空き)。
    ///
    /// # 契約
    /// - 後: 物理的なレジスタごとの 2 ビット (空きは 3、空きでなければ 0 は 1、正規化数は 0、他は 2) @kani(fpu_words_round_trip)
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
