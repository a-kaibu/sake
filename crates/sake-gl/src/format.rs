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

mod descriptor;
mod driver;
mod number;
mod wanted;

pub use number::{List, Number};
pub use wanted::Wanted;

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

/// GDI Generic の形式の数。
pub const COUNT: u32 = 36;

/// 一つの画素の色のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Color {
    /// 32 ビット (画面と、32 ビットのビットマップ)。
    Bits32,
    /// 24 ビット。
    Bits24,
    /// 16 ビット。
    Bits16,
    /// 8 ビット。
    Bits8,
    /// 4 ビット。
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
    Rgb,
    /// 赤・緑・青と 8 ビットのアルファ。
    Rgba,
    /// 色の番号。
    Index,
}

/// 色の面の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Buffers {
    /// 前の面だけ。
    Single,
    /// 前と後ろ。
    Double,
}

/// 奥行きのビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Depth {
    /// 32 ビット。
    Bits32,
    /// 16 ビット。
    Bits16,
    /// ドライバーの 16 ビットの符号無しの正規化した整数 (65535 が 1.0)。
    Unorm16,
    /// ドライバーの 24 ビットの符号無しの正規化した整数 (16777215 が 1.0)。
    Unorm24,
}

impl Depth {
    /// ビットの数。
    ///
    /// # 契約
    /// - 後: 奥行きのビット数 @test(the_table_is_the_measured_one)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{bits: bits == 32 || bits == 24 || bits == 16})]
    pub const fn bits(self) -> u8 {
        match self {
            Depth::Bits32 => 32,
            Depth::Bits16 | Depth::Unorm16 => 16,
            Depth::Unorm24 => 24,
        }
    }

    /// 符号無しの正規化した整数で持つ面の、1.0 の値。固定小数点で持つ面は `None`。
    ///
    /// # 契約
    /// - 後: 16 ビットは 65535、24 ビットは 16777215 @test(depths_become_fixed_points)
    #[must_use]
    pub const fn most(self) -> Option<u32> {
        match self {
            Depth::Bits32 | Depth::Bits16 => None,
            Depth::Unorm16 => Some(0xffff),
            Depth::Unorm24 => Some(0x00ff_ffff),
        }
    }
}

/// 一つの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Format {
    /// 色のビット数。
    pub color: Color,
    /// 色の持ち方。
    pub kind: Kind,
    /// 色の面の数。
    pub buffers: Buffers,
    /// 奥行きのビット数。
    pub depth: Depth,
    /// どの一覧の形式か。
    pub origin: Origin,
}

/// 形式を挙げる側と、その側で違う面の有無。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Origin {
    /// GDI Generic: ステンシルは 8 ビット、累積はいつもある。
    Generic,
    /// ドライバー。
    Driver {
        /// 8 ビットのステンシルがあるか。
        stencil: bool,
        /// 累積の面があるか。
        accum: bool,
    },
}

/// ステンシルのある形式のビット数。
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
        matches!(self.buffers, Buffers::Single) && matches!(self.origin, Origin::Generic)
    }
}
