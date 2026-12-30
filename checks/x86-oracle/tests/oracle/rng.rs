//! 命令を作るための乱数列。


/// 決定的な乱数列 (差分試験の共通の [`sake_harness::Rng`] に、命令を作るための値の選び方を足す)。
pub(super) struct Rng(pub(super) sake_harness::Rng);

impl Rng {
    pub(super) fn next(&mut self) -> u64 {
        self.0.next()
    }

    pub(super) fn below(&mut self, n: u32) -> u32 {
        u32::try_from(self.0.below(u64::from(n))).unwrap()
    }

    /// `n` より小さいバイト。
    pub(super) fn small(&mut self, n: u8) -> u8 {
        u8::try_from(self.below(u32::from(n))).unwrap()
    }

    /// `items` の一つ。
    pub(super) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(u32::try_from(items.len()).unwrap())).unwrap()]
    }

    /// 32 ビットの値 (乱数の下位 32 ビット)。
    pub(super) fn word(&mut self) -> u32 {
        u32::try_from(self.next() & u64::from(u32::MAX)).unwrap()
    }

    pub(super) fn byte(&mut self) -> u8 {
        self.0.byte()
    }

    pub(super) fn chance(&mut self) -> bool {
        self.0.chance()
    }

    /// 境界の値に寄せた 32 ビットの値。
    pub(super) fn value(&mut self) -> u32 {
        const EDGES: [u32; 14] = [
            0, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFE,
            0xFFFF_FFFF,
        ];
        match self.below(4) {
            0 => self.pick(&EDGES),
            1 => self.word() & 0xFF,
            _ => self.word(),
        }
    }

    /// ESP 以外のレジスタの番号。
    pub(super) fn reg(&mut self) -> u8 {
        self.pick(&[0, 1, 2, 3, 5, 6, 7])
    }
}
