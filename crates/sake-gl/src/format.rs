//! 画素の形式: 36 個の表と、求めに最も近い形式の選び方。
//!
//! Windows 実機 (guest/pixfmt.golden と、kikizake の opengl の pf-*・choose-*) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::error::GlError;
use crate::number::{narrow, truncated};
use crate::names::Side;

/// PFD_DOUBLEBUFFER。
const DOUBLEBUFFER: u32 = 0x0001;
/// PFD_DRAW_TO_WINDOW。
const DRAW_TO_WINDOW: u32 = 0x0004;
/// PFD_DRAW_TO_BITMAP。
const DRAW_TO_BITMAP: u32 = 0x0008;
/// PFD_SUPPORT_GDI。
const SUPPORT_GDI: u32 = 0x0010;
/// PFD_SUPPORT_OPENGL。
const SUPPORT_OPENGL: u32 = 0x0020;
/// PFD_GENERIC_FORMAT。
const GENERIC_FORMAT: u32 = 0x0040;
/// PFD_SWAP_COPY。
const SWAP_COPY: u32 = 0x0400;
/// PFD_SUPPORT_COMPOSITION。
const SUPPORT_COMPOSITION: u32 = 0x8000;
/// PFD_DEPTH_DONTCARE (求めだけが持つ)。
const DEPTH_DONTCARE: u32 = 0x2000_0000;
/// PFD_DOUBLEBUFFER_DONTCARE (求めだけが持つ)。
const DOUBLEBUFFER_DONTCARE: u32 = 0x4000_0000;

/// 形式の数 (DescribePixelFormat の答え)。
pub const COUNT: u32 = 36;

/// 一つの画素の色のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Color {
    /// 32 ビット (画面と、32 ビットのビットマップ)。
    #[save(1)]
    Bits32,
    /// 24 ビット。
    #[save(2)]
    Bits24,
    /// 16 ビット。
    #[save(3)]
    Bits16,
    /// 8 ビット。
    #[save(4)]
    Bits8,
    /// 4 ビット。
    #[save(5)]
    Bits4,
}

impl Color {
    /// ビットの数。
    ///
    /// # 契約
    /// - 後: 形式の色のビット数 @test(the_table_is_the_measured_one)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{bits: bits == 32 || bits == 24 || bits == 16 || bits == 8 || bits == 4})]
    pub const fn bits(self) -> u8 {
        match self {
            Color::Bits32 => 32,
            Color::Bits24 => 24,
            Color::Bits16 => 16,
            Color::Bits8 => 8,
            Color::Bits4 => 4,
        }
    }
}

/// 色の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 赤・緑・青 (アルファは無い)。
    #[save(1)]
    Rgb,
    /// 赤・緑・青と 8 ビットのアルファ。
    #[save(2)]
    Rgba,
    /// 色の番号。
    #[save(3)]
    Index,
}

/// 色の面の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Buffers {
    /// 前の面だけ。
    #[save(1)]
    Single,
    /// 前と後ろ。
    #[save(2)]
    Double,
}

/// 奥行きのビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Depth {
    /// 32 ビット。
    #[save(1)]
    Bits32,
    /// 16 ビット。
    #[save(2)]
    Bits16,
}

impl Depth {
    /// ビットの数。
    ///
    /// # 契約
    /// - 後: 奥行きのビット数 @test(the_table_is_the_measured_one)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{bits: bits == 32 || bits == 16})]
    pub const fn bits(self) -> u8 {
        match self {
            Depth::Bits32 => 32,
            Depth::Bits16 => 16,
        }
    }
}

/// 形式の番号 (1 始まり、[`COUNT`] まで)。範囲の外の番号は作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Number(u32);

impl Number {
    /// 番号 `value` の形式。
    ///
    /// # 契約
    /// - 拒む: 1 から [`COUNT`] でなければ `None`
    /// - 後: 番号が `value` @kani(gl_format_numbers)
    ///
    /// 篩型で絞らない: 番号はゲストの渡すどの値でも (範囲の外は拒む)
    #[must_use]
    pub const fn new(value: u32) -> Option<Number> {
        if value >= 1 && value <= COUNT { Some(Number(value)) } else { None }
    }

    /// 番号の値。
    ///
    /// # 契約
    /// - 後: 作ったときの値 @kani(gl_format_numbers)
    ///
    /// 篩型で絞らない: 作るときに確かめた値を返すだけ
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// 全ての番号を小さい順に。
    ///
    /// # 契約
    /// - 後: 1 から [`COUNT`] まで一度ずつ @test(the_table_is_the_measured_one)
    pub fn all() -> impl Iterator<Item = Number> {
        (1..=COUNT).filter_map(Number::new)
    }

    /// この番号の形式。
    ///
    /// # 契約
    /// - 後: 表の並び (色のビット数の大きい順、アルファ無し・有り・番号の順、32 ビットだけは一枚・二枚の順、奥行きの大きい順)
    ///   の `self` 番目 @test(the_table_is_the_measured_one) @kani(gl_format_numbers)
    #[must_use]
    pub const fn format(self) -> Format {
        let at = self.0.saturating_sub(1);
        let depth = if at.is_multiple_of(2) { Depth::Bits32 } else { Depth::Bits16 };
        let (color, group, buffers) = match at {
            0..12 => (Color::Bits32, at / 4, if (at / 2).is_multiple_of(2) { Buffers::Single } else { Buffers::Double }),
            12..18 => (Color::Bits24, (at / 2) % 3, Buffers::Single),
            18..24 => (Color::Bits16, (at / 2) % 3, Buffers::Single),
            24..30 => (Color::Bits8, (at / 2) % 3, Buffers::Single),
            _ => (Color::Bits4, (at / 2) % 3, Buffers::Single),
        };
        let kind = match group {
            0 => Kind::Rgb,
            1 => Kind::Rgba,
            _ => Kind::Index,
        };
        Format { color, kind, buffers, depth }
    }
}

/// 一つの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Format {
    /// 色のビット数。
    #[save(1)]
    pub color: Color,
    /// 色の持ち方。
    #[save(2)]
    pub kind: Kind,
    /// 色の面の数。
    #[save(3)]
    pub buffers: Buffers,
    /// 奥行きのビット数。
    #[save(4)]
    pub depth: Depth,
}

/// ステンシルのビット数 (全ての形式で同じ)。
pub const STENCIL_BITS: u8 = 8;

/// PIXELFORMATDESCRIPTOR の大きさ。
pub const DESCRIPTOR_LEN: usize = 40;

/// 累積の面: 全てのビット数と、赤・緑・青・アルファのビット数。
type Accum = (u8, [u8; 4]);

impl Format {
    /// 初めに描く面と読む面。
    ///
    /// # 契約
    /// - 後: 面が二枚なら裏、一枚なら表 @test(sides_follow_the_buffers)
    #[must_use]
    pub const fn shown(self) -> Side {
        match self.buffers {
            Buffers::Double => Side::Back,
            Buffers::Single => Side::Front,
        }
    }

    /// glDrawBuffer の面 `side` を確かめる。
    ///
    /// # 契約
    /// - 拒む: 形式の持たない面 (右、補助、一枚の形式の裏) だけの語は [`GlError::InvalidOperation`] @test(sides_follow_the_buffers)
    /// - 後: 渡された面 @test(sides_follow_the_buffers)
    pub const fn drawn(self, side: Side) -> Result<Side, GlError> {
        match side {
            Side::None | Side::Front | Side::FrontLeft | Side::Left | Side::FrontAndBack => Ok(side),
            Side::Back | Side::BackLeft => match self.buffers {
                Buffers::Double => Ok(side),
                Buffers::Single => Err(GlError::InvalidOperation),
            },
            Side::FrontRight | Side::BackRight | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => Err(GlError::InvalidOperation),
        }
    }

    /// glReadBuffer の面 `side` を確かめる。
    ///
    /// # 契約
    /// - 拒む: 一つの面でない語は [`GlError::InvalidEnum`]、形式の持たない面は [`GlError::InvalidOperation`] @test(sides_follow_the_buffers)
    /// - 後: 渡された面 @test(sides_follow_the_buffers)
    pub const fn read(self, side: Side) -> Result<Side, GlError> {
        match side {
            Side::None | Side::FrontAndBack => Err(GlError::InvalidEnum),
            Side::FrontLeft | Side::FrontRight | Side::BackLeft | Side::BackRight | Side::Front | Side::Back | Side::Left | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => self.drawn(side),
        }
    }

    /// ウィンドウに描けるか (画面の 32 ビットだけ)。
    ///
    /// # 契約
    /// - 後: 色が 32 ビットなら `true` @test(the_table_is_the_measured_one)
    #[must_use]
    pub(crate) const fn draws_to_window(self) -> bool {
        matches!(self.color, Color::Bits32)
    }

    /// ビットマップに描けるか (面が一枚の形式だけ)。
    ///
    /// # 契約
    /// - 後: 色の面が一枚なら `true` @test(the_table_is_the_measured_one)
    #[must_use]
    pub(crate) const fn draws_to_bitmap(self) -> bool {
        matches!(self.buffers, Buffers::Single)
    }

    /// PIXELFORMATDESCRIPTOR の dwFlags。
    ///
    /// # 契約
    /// - 後: ウィンドウの一枚は 0x807C、二枚は 0x8465、ビットマップだけは 0x78 @test(the_table_is_the_measured_one)
    ///
    /// 篩型で絞らない: 決まった語の一つを返すだけ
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
    ///
    /// 篩型で絞らない: 決まった組の一つを返すだけ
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
    ///
    /// 篩型で絞らない: 決まった数の一つを返すだけ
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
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
    ///
    /// 篩型で絞らない: 決まった数の一つを返すだけ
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
    ///
    /// 篩型で絞らない: 決まった組の一つを返すだけ
    #[must_use]
    pub const fn accum(self) -> Accum {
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

    /// PIXELFORMATDESCRIPTOR の 40 バイト。
    ///
    /// # 契約
    /// - 後: nSize 40、nVersion 1、形式の値の並び。補助の面・重ねの面・マスクは 0 @test(the_table_is_the_measured_one)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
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
}

impl Wanted {
    /// PIXELFORMATDESCRIPTOR の 40 バイトから、見る欄を読む。
    ///
    /// # 契約
    /// - 後: 並びの位置の欄 @test(the_measured_choices_follow)
    #[must_use]
    pub const fn read(bytes: &[u8; DESCRIPTOR_LEN]) -> Wanted {
        let [_, _, _, _, f0, f1, f2, f3, pixel_type, color, _, _, _, _, _, _, alpha, _, accum, _, _, _, _, depth, ..] = *bytes;
        Wanted { flags: u32::from_le_bytes([f0, f1, f2, f3]), pixel_type, color, alpha, accum, depth }
    }

    /// 形式 `format` が求めからどれだけ離れているか。
    ///
    /// # 契約
    /// - 後: 二枚の面を求めて一枚なら 2、累積が足りなければ 3、多ければ 1 (求めたときだけ)、型が違えば 2、色のビット数が違えば 1
    ///   (求めたときだけ)、アルファが無ければ 2、あって足りなければ 1、奥行きが足りなければ 7、余れば 16 ビットごとに 1 の和。PFD_DOUBLEBUFFER_DONTCARE は二枚の面を求めないこと、PFD_DEPTH_DONTCARE は奥行き 0 を求めることと同じ @test(the_measured_choices_follow) @kani(gl_format_choice)
    ///
    /// 篩型で絞らない: 和の上限は証明 gl_format_choice が確かめる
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

    /// 最も近い形式。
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
        best.map(|(_, number)| number).absent(Absent::NotFound, Number(1))
    }
}
