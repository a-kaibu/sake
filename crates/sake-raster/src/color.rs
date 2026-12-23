//! 色の値: 色表の一つの色と、赤・緑・青の三つ組。

/// 色表の一つの色 (RGBQUAD)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// 青。
    pub blue: u8,
    /// 緑。
    pub green: u8,
    /// 赤。
    pub red: u8,
    /// 予約のバイト (書かれたまま持つ)。
    pub reserved: u8,
}

impl Quad {
    /// メモリの 4 バイトから。
    ///
    /// # 契約
    /// - 後: 青・緑・赤・予約の順の 4 バイトの色 @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn([u8; 4]) -> Quad)]
    pub const fn from_bytes([blue, green, red, reserved]: [u8; 4]) -> Quad {
        Quad { blue, green, red, reserved }
    }

    /// メモリの 4 バイト。
    ///
    /// # 契約
    /// - 後: 青・緑・赤・予約の順の 4 バイト (`from_bytes` の逆) @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 4])]
    pub const fn bytes(self) -> [u8; 4] {
        [self.blue, self.green, self.red, self.reserved]
    }

    /// 予約のバイトを除いた赤・緑・青。
    #[must_use]
    pub const fn rgb(self) -> Rgb {
        Rgb { red: self.red, green: self.green, blue: self.blue }
    }
}

/// 色。ゲストの渡した COLORREF からは sake の `ColorRef::color` だけで求める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    /// 赤。
    pub red: u8,
    /// 緑。
    pub green: u8,
    /// 青。
    pub blue: u8,
}

impl Rgb {
    /// COLORREF (0x00BBGGRR)。
    ///
    /// # 契約
    /// - 後: 0x00BBGGRR @kani(gdi_colorref_kinds)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn colorref(self) -> u32 {
        u32::from_le_bytes([self.red, self.green, self.blue, 0])
    }

    /// 色 `other` との距離 (赤・緑・青の差の二乗の和)。
    ///
    /// # 契約
    /// - 後: 差の二乗の和 (同じ色なら 0) @test(the_nearest_color_is_nearest)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, Self) -> u32)]
    #[must_use]
    pub fn distance(self, other: Rgb) -> u32 {
        let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).saturating_mul(u32::from(a.abs_diff(b)));
        square(self.red, other.red).saturating_add(square(self.green, other.green)).saturating_add(square(self.blue, other.blue))
    }

    /// 色表 `palette` の中で最も近い色の番号。距離は赤・緑・青の差の二乗の和、同じ距離なら
    /// 小さい番号。
    ///
    /// # 契約
    /// - 拒む: 色表が空なら `None` @test(the_nearest_color_is_nearest)
    /// - 後: 赤・緑・青の差の二乗の和が最も小さく、同じなら最も小さい番号 @test(the_nearest_color_is_nearest)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &[Quad]) -> Option<u32>)]
    pub fn nearest(self, palette: &[Quad]) -> Option<u32> {
        let (index, _) = palette.iter().enumerate().min_by_key(|(index, quad)| (self.distance(quad.rgb()), *index))?;
        u32::try_from(index).ok()
    }
}
