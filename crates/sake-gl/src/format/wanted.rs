//! 求める形式と、近い形式の選び方。

use super::*;

/// ChoosePixelFormat が見る求め (他の欄は答えを変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// dwFlags。
    pub flags: u32,
    /// iPixelType。
    pub pixel_type: u8,
    /// cColorBits。
    pub color: u8,
    /// cAlphaBits。
    pub alpha: u8,
    /// cAccumBits。
    pub accum: u8,
    /// cDepthBits。
    pub depth: u8,
    /// cStencilBits (ドライバーだけが見る)。
    pub stencil: u8,
}

impl Wanted {
    /// PIXELFORMATDESCRIPTOR の 40 バイトから、見る欄を読む。
    ///
    /// # 契約
    /// - 後: 並びの位置の欄 @test(the_measured_choices_follow)
    #[must_use]
    pub const fn read(bytes: &[u8; DESCRIPTOR_LEN]) -> Wanted {
        let [_, _, _, _, f0, f1, f2, f3, pixel_type, color, _, _, _, _, _, _, alpha, _, accum, _, _, _, _, depth, stencil, ..] = *bytes;
        Wanted { flags: u32::from_le_bytes([f0, f1, f2, f3]), pixel_type, color, alpha, accum, depth, stencil }
    }

    /// 形式 `format` が求めからどれだけ離れているか。
    ///
    /// # 契約
    /// - 後: 二枚の面を求めて一枚なら 2、累積が足りなければ 3、多ければ 1 (求めたときだけ)、型が違えば 2、色のビット数が違えば 1
    ///   (求めたときだけ)、アルファが無ければ 2、あって足りなければ 1、奥行きが足りなければ 7、余れば 16 ビットごとに 1 の和。PFD_DOUBLEBUFFER_DONTCARE は二枚の面を求めないこと、PFD_DEPTH_DONTCARE は奥行き 0 を求めることと同じ @test(the_measured_choices_follow) @kani(gl_format_choice)
    #[must_use]
    pub const fn distance(self, format: Format) -> u32 {
        let twice = self.flags & DOUBLEBUFFER != 0 && self.flags & DOUBLEBUFFER_DONTCARE == 0;
        let buffers: u32 = if twice && matches!(format.buffers, Buffers::Single) { 2 } else { 0 };
        let accum: u32 = match format.accum().0 {
            has if self.accum > 0 && has < self.accum => 3,
            has if self.accum > 0 && has > self.accum => 1,
            _ => 0,
        };
        let kind = if format.pixel_type() == self.pixel_type { 0 } else { 2 };
        let color = if self.color == 0 || format.color.bits() == self.color { 0 } else { 1 };
        let alpha = match format.alpha_bits() {
            has if has >= self.alpha => 0,
            0 => 2,
            _ => 1,
        };
        let deep = if self.flags & DEPTH_DONTCARE == 0 { self.depth } else { 0 };
        let depth = match format.depth.bits().checked_sub(deep) {
            Some(0..16) => 0,
            Some(16..32) => 1,
            Some(_) => 2,
            None => 7,
        };
        buffers.saturating_add(accum).saturating_add(kind).saturating_add(color).saturating_add(alpha).saturating_add(depth)
    }

    /// 一覧 `list` から選ぶ形式。
    ///
    /// ドライバーは、色の番号とビットマップと GDI の描画を求めると GDI Generic の形式から選ぶ。他はドライバーの形式で、色 64 は
    /// 16 ビットずつ、色 32 かアルファはアルファ付き、ステンシルを求めると 24 ビットの奥行きとステンシル、奥行き 16 は 16 ビット、
    /// 他は 24 ビット、累積と二枚の面は求めたとおり。
    ///
    /// # 契約
    /// - 後: guest/gl2formats.golden の番号 @test(the_driver_chooses_as_measured) @test(sake::guests gl2formats::the_default_host_matches_windows)
    #[must_use]
    pub fn chosen_from(self, list: List) -> Number {
        match list {
            List::Generic => self.choose(),
            List::Driver => {
                let generic = self.pixel_type != 0 || self.flags & (DRAW_TO_BITMAP | SUPPORT_GDI) != 0;
                let value = if generic { driver::COUNT.saturating_add(self.choose().get()) } else { self.driven() };
                Number::listed(list, value).absent(Absent::NotFound, Number::FIRST)
            }
        }
    }

    /// ドライバーの形式の番号。
    const fn driven(self) -> u32 {
        let pigment: u32 = match self.color {
            64 => 2,
            32 => 1,
            _ if self.alpha > 0 => 1,
            _ => 0,
        };
        let plane: u32 = if self.stencil > 0 {
            2
        } else if self.depth == 16 && self.flags & DEPTH_DONTCARE == 0 {
            1
        } else {
            0
        };
        let double: u32 = if self.flags & DOUBLEBUFFER != 0 && self.flags & DOUBLEBUFFER_DONTCARE == 0 { 1 } else { 0 };
        let accum: u32 = if self.accum > 0 { 1 } else { 0 };
        pigment.saturating_mul(36).saturating_add(plane.saturating_mul(12)).saturating_add(double.saturating_mul(2)).saturating_add(accum).saturating_add(1)
    }

    /// GDI Generic の最も近い形式。
    ///
    /// # 契約
    /// - 後: ウィンドウ・ビットマップ・GDI の描画のうち求めたもの全てができる形式のうち、[`Wanted::distance`] の最も小さい、同じなら最初の番号 @test(the_measured_choices_follow)
    #[must_use]
    pub fn choose(self) -> Number {
        let needed = self.flags & (DRAW_TO_WINDOW | DRAW_TO_BITMAP | SUPPORT_GDI);
        let mut best: Option<(u32, Number)> = None;
        for number in Number::all() {
            let format = number.format();
            let distance = self.distance(format);
            if format.flags() & needed == needed && best.is_none_or(|(least, _)| distance < least) {
                best = Some((distance, number));
            }
        }
        best.map(|(_, number)| number).absent(Absent::NotFound, Number::FIRST)
    }
}
