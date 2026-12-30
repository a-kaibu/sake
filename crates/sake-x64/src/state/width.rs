//! オペランドの幅。

/// オペランドの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 8 ビット。
    W8,
    /// 16 ビット。
    W16,
    /// 32 ビット。
    W32,
    /// 64 ビット。
    W64,
}

impl Width {
    /// ビット数。
    ///
    /// # 契約
    /// - 後: 8・16・32・64 のどれか @flux @test(widths_cut_and_extend)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32 || v == 64})]
    pub const fn bits(self) -> u32 {
        match self {
            Width::W8 => 8,
            Width::W16 => 16,
            Width::W32 => 32,
            Width::W64 => 64,
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 のどれか @flux @test(widths_cut_and_extend)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
    pub const fn bytes(self) -> u8 {
        match self {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
            Width::W64 => 8,
        }
    }

    /// 幅の全てのビット。
    ///
    /// # 契約
    /// - 後: 下の `bits` ビットが 1 の値 @test(widths_cut_and_extend)
    #[must_use]
    pub const fn mask(self) -> u64 {
        match self {
            Width::W8 => 0xFF,
            Width::W16 => 0xFFFF,
            Width::W32 => 0xFFFF_FFFF,
            Width::W64 => u64::MAX,
        }
    }

    /// 符号のビット。
    ///
    /// # 契約
    /// - 後: 幅の最上位のビットだけが 1 の値 @test(widths_cut_and_extend)
    #[must_use]
    pub const fn sign(self) -> u64 {
        match self {
            Width::W8 => 0x80,
            Width::W16 => 0x8000,
            Width::W32 => 0x8000_0000,
            Width::W64 => 0x8000_0000_0000_0000,
        }
    }

    /// 幅の値を 64 ビットへ符号拡張する。
    ///
    /// # 契約
    /// - 後: `value` の下の `bits` ビットを符号つきの数として 64 ビットに広げた値 @test(widths_cut_and_extend)
    #[must_use]
    pub const fn sign_extend(self, value: u64) -> u64 {
        let value = value & self.mask();
        // 符号のビットを反転して引くと、立っていれば上が全て 1 になる。
        (value ^ self.sign()).wrapping_sub(self.sign())
    }
}
