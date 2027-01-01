//! 形式の欄と、PIXELFORMATDESCRIPTOR。

use super::*;

impl Format {
    /// GDI Generic の PIXELFORMATDESCRIPTOR の dwFlags。
    ///
    /// # 契約
    /// - 後: ウィンドウの一枚は 0x807C、二枚は 0x8465、ビットマップだけは 0x78 @test(the_table_is_the_measured_one)
    #[must_use]
    pub const fn flags(self) -> u32 {
        let always = SUPPORT_OPENGL | GENERIC_FORMAT;
        match (self.color, self.buffers) {
            (Color::Bits32, Buffers::Single) => always | DRAW_TO_WINDOW | DRAW_TO_BITMAP | SUPPORT_GDI | SUPPORT_COMPOSITION,
            (Color::Bits32, Buffers::Double) => always | DOUBLEBUFFER | DRAW_TO_WINDOW | SWAP_COPY | SUPPORT_COMPOSITION,
            (Color::Bits24 | Color::Bits16 | Color::Bits8 | Color::Bits4, Buffers::Single | Buffers::Double) => always | DRAW_TO_BITMAP | SUPPORT_GDI,
        }
    }

    /// 赤・緑・青のビット数と位置。
    ///
    /// # 契約
    /// - 後: 赤・緑・青の順の (ビット数, 位置) @test(the_table_is_the_measured_one)
    #[must_use]
    pub const fn channels(self) -> [(u8, u8); 3] {
        match self.color {
            Color::Bits32 | Color::Bits24 => [(8, 16), (8, 8), (8, 0)],
            Color::Bits16 => [(5, 10), (5, 5), (5, 0)],
            Color::Bits8 => [(3, 0), (3, 3), (2, 6)],
            Color::Bits4 => [(1, 0), (1, 1), (1, 2)],
        }
    }

    /// アルファのビット数。
    ///
    /// # 契約
    /// - 後: アルファのある形式は 8、他は 0 @test(the_table_is_the_measured_one)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{bits: bits == 0 || bits == 8})]
    pub const fn alpha_bits(self) -> u8 {
        match self.kind {
            Kind::Rgba => 8,
            Kind::Rgb | Kind::Index => 0,
        }
    }

    /// 色の番号のビット数 (GL_INDEX_BITS)。
    ///
    /// # 契約
    /// - 後: 色のビット数。8 を超えない (色の形式でも同じ) @test(indexes_have_at_most_eight_bits)
    #[must_use]
    pub(crate) const fn index_bits(self) -> u8 {
        match self.color {
            Color::Bits32 | Color::Bits24 | Color::Bits16 | Color::Bits8 => 8,
            Color::Bits4 => 4,
        }
    }

    /// 描く色の番号 `index` の整数の部分を、[`Format::index_mask`] のビットにする。
    ///
    /// # 契約
    /// - 後: 0 から番号の数までの間なら同じ値。負なら番号の数を法とする値。32 ビットの整数に入らない番号は、-2 の 31 乗を引いた値 @test(indexes_wrap_at_the_size_of_the_palette) @test(sake::guests gldraw::the_default_host_matches_windows) @test(sake::guests glindex::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self, f32) -> f32)]
    pub(crate) fn wrapped_index(self, index: f32) -> f32 {
        let held = truncated(index);
        let part = index - narrow(f64::from(held));
        let (held, part) = if part < 0.0 { (held.wrapping_sub(1), part + 1.0) } else { (held, part) };
        part + narrow(f64::from(held.cast_unsigned() & self.index_mask()))
    }

    /// 消す色の番号 (glClearIndex) を覚える形にする: 小数 4 ビットの固定小数点の、[`Format::index_mask`] のビット。
    ///
    /// # 契約
    /// - 後: 0 へ寄せた 1/16 の倍数の、番号のビットだけ @test(clear_indexes_are_fixed_point) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn held_index(self, index: f32) -> f32 {
        let fixed = truncated(index * 16.0).cast_unsigned() & (self.index_mask() << 4 | 0xf);
        let [low, high, _, _] = fixed.to_le_bytes();
        f32::from(u16::from_le_bytes([low, high])) / 16.0
    }

    /// 色の番号のビット。
    ///
    /// # 契約
    /// - 後: 下から [`Format::index_bits`] 個のビット @test(indexes_have_at_most_eight_bits)
    #[must_use]
    pub const fn index_mask(self) -> u32 {
        match self.color {
            Color::Bits32 | Color::Bits24 | Color::Bits16 | Color::Bits8 => 0xff,
            Color::Bits4 => 0xf,
        }
    }

    /// 累積の面。
    ///
    /// # 契約
    /// - 後: 色の番号の形式は 0。他は色のビット数で決まる大きさと、成分のビット数 @test(the_table_is_the_measured_one)
    #[must_use]
    pub const fn accum(self) -> Accum {
        match self.origin {
            Origin::Driver { accum: false, .. } => return (0, [0; 4]),
            Origin::Driver { accum: true, .. } => return (64, [16; 4]),
            Origin::Generic => {}
        }
        match (self.color, self.kind) {
            (Color::Bits32 | Color::Bits24 | Color::Bits16 | Color::Bits8 | Color::Bits4, Kind::Index) => (0, [0; 4]),
            (Color::Bits32 | Color::Bits24, Kind::Rgb) => (64, [16, 16, 16, 0]),
            (Color::Bits32 | Color::Bits24, Kind::Rgba) => (64, [16; 4]),
            (Color::Bits16 | Color::Bits8, Kind::Rgb) => (32, [11, 11, 10, 0]),
            (Color::Bits16 | Color::Bits8, Kind::Rgba) => (32, [8; 4]),
            (Color::Bits4, Kind::Rgb) => (16, [5, 6, 5, 0]),
            (Color::Bits4, Kind::Rgba) => (16, [4; 4]),
        }
    }

    /// ステンシルのビット数 (GL_STENCIL_BITS)。
    ///
    /// # 契約
    /// - 後: ステンシルの無いドライバーの形式は 0、他は 8 @test(driver_numbers_follow_the_measured_list)
    #[must_use]
    pub const fn stencil_bits(self) -> u8 {
        match self.origin {
            Origin::Driver { stencil: false, .. } => 0,
            Origin::Driver { stencil: true, .. } | Origin::Generic => STENCIL_BITS,
        }
    }

    /// PIXELFORMATDESCRIPTOR の 40 バイト。
    ///
    /// # 契約
    /// - 後: nSize 40、nVersion 1、形式の値の並び。補助の面・重ねの面・マスクは 0 @test(the_table_is_the_measured_one)
    #[must_use]
    pub const fn descriptor(self) -> [u8; DESCRIPTOR_LEN] {
        let [f0, f1, f2, f3] = self.flags().to_le_bytes();
        let [(red, red_at), (green, green_at), (blue, blue_at)] = self.channels();
        let (accum, [accum_red, accum_green, accum_blue, accum_alpha]) = self.accum();
        [
            40, 0, 1, 0, f0, f1, f2, f3, // 大きさ、版、フラグ
            self.pixel_type(), self.color.bits(), red, red_at, green, green_at, blue, blue_at, // 型と色
            self.alpha_bits(), 0, accum, accum_red, accum_green, accum_blue, accum_alpha, // アルファと累積
            self.depth.bits(), STENCIL_BITS, 0, 0, 0, // 奥行き、ステンシル、補助、重ね、予約
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 三つのマスク
        ]
    }

    /// iPixelType (PFD_TYPE_RGBA が 0、PFD_TYPE_COLORINDEX が 1)。
    ///
    /// # 契約
    /// - 後: 色の番号の形式は 1、他は 0 @test(the_table_is_the_measured_one)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{kind: kind <= 1})]
    pub const fn pixel_type(self) -> u8 {
        match self.kind {
            Kind::Rgb | Kind::Rgba => 0,
            Kind::Index => 1,
        }
    }
}
