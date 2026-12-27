//! ペンの混ぜ方 (ROP2) と、線の種類の読み方、太いペンの先の形。

use sake_raster::gdi::styled::UserRuns;
use sake_raster::gdi::wide::{Broken, Cap, Join, Nib};

use crate::extpen::PS_GEOMETRIC;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// ROP2 が混ぜる二つの画素: ペンと、その下の画素。
#[derive(Clone, Copy, Debug)]
pub struct Inked {
    /// ペン (またはブラシの模様) の画素。
    pub pen: u32,
    /// 転送先の画素。
    pub below: u32,
}

/// ペンの混ぜ方 (ROP2): ペンと転送先のビットごとの組合せ。実機で測った規則 (guest/gdiline.golden の x 行)。
#[must_use]
pub const fn rop2(mode: u32, Inked { pen, below }: Inked) -> u32 {
    match mode {
        1 => 0,
        2 => !(pen | below),
        3 => !pen & below,
        4 => !pen,
        5 => pen & !below,
        6 => !below,
        7 => pen ^ below,
        8 => !(pen & below),
        9 => pen & below,
        10 => !(pen ^ below),
        11 => below,
        12 => !pen | below,
        14 => pen | !below,
        15 => pen | below,
        16 | 0 => 0xFFFF_FFFF,
        // 0 も SetROP2 に受理され、白として効く (kikizake lines-32 の rop2-zero で測定)。
        _ => pen,
    }
}

/// 線の種類の番号 (下の 4 ビット、PS_SOLID から PS_ALTERNATE)。
#[must_use]
pub const fn style_kind(style: u32) -> u32 {
    style & 0xF
}

/// 太いペンの線の形: 線の種類、太さ、利用者の模様。
#[derive(Clone, Copy)]
pub struct Stroke {
    /// 線の種類 (キャップ・ジョイン・幾何の印も)。
    pub style: u32,
    /// 太さ (0 は 1 画素と同じ)。
    pub width: u32,
    /// PS_USERSTYLE の長さの並び。
    pub user: UserRuns,
}

/// 太いペンの先を決められない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 測っていない線の種類。
    LineStyle,
    /// 測っていないキャップ。
    Cap,
    /// 測っていない継ぎ。
    Join,
}

/// CreatePen の太いペンで Rectangle の枠を引くときの先。他の図形と ExtCreatePen のペンと違い、角は丸まず尖る
/// (guest/x64tools.golden)。
#[must_use]
pub fn rectangle_nib(width: u32, miter: f32) -> Nib {
    Nib::new(width, Cap::Round, Join::Miter(miter))
}

/// 線の形 `stroke` の太いペンの先。CreatePen の太いペンは、破線の種類でも実線になる。`miter` は DC の SetMiterLimit の値。
///
/// # Errors
/// 幾何のペンの知らない線の種類、知らないキャップか継ぎなら、その訳。
pub fn nib(Stroke { style, width, user }: Stroke, miter: f32) -> Result<Nib, Unmeasured> {
    let broken = if style & PS_GEOMETRIC == 0 {
        None
    } else {
        match style_kind(style) {
            0 | 6 => None,
            1 => Some(Broken::Dash),
            2 => Some(Broken::Dot),
            3 => Some(Broken::DashDot),
            4 => Some(Broken::DashDotDot),
            7 => Some(Broken::User(user)),
            _ => return Err(Unmeasured::LineStyle),
        }
    };
    let cap = match style >> 8 & 3 {
        0 => Cap::Round,
        1 => Cap::Square,
        2 => Cap::Flat,
        _ => return Err(Unmeasured::Cap),
    };
    let join = match style >> 12 & 3 {
        0 => Join::Round,
        1 => Join::Bevel,
        2 => Join::Miter(miter),
        _ => return Err(Unmeasured::Join),
    };
    let solid = Nib::new(width, cap, join);
    Ok(match broken {
        Some(broken) => solid.broken(broken),
        None => solid,
    })
}
