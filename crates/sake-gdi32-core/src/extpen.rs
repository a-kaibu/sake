//! ExtCreatePen の引数の受け方と、できるペンの形 (guest/stock.golden と guest/gdiwidedash.golden)。
//!
//! 化粧のペンは線の種類 0 から 4、7 (PS_USERSTYLE)、8 (PS_ALTERNATE) で太さは 1 のみ、PS_NULL は太さを問わない。6 と 9 は
//! 作れない (実機は CreatePen と違って 0 に直さない)。幾何のペンは、破線の種類 (1 から 4) が太さ 0 で作れず、8 と 9 は無い。利用者の
//! 模様は 1 個から 16 個の長さで、化粧のペンは 0 の長さを置けない。

use sake_raster::gdi::styled::{USER_RUNS, UserRuns};

/// 何も描かないペン。
pub const PS_NULL: u32 = 5;
/// 利用者の模様。
pub const PS_USERSTYLE: u32 = 7;
/// 幾何のペンの印。
pub const PS_GEOMETRIC: u32 = 0x0001_0000;

/// ExtCreatePen の利用者の模様の引数。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// 線の種類と印。
    pub style: u32,
    /// 長さの個数。
    pub count: u32,
    /// 長さの並びのポインタが NULL でないか。
    pub given: bool,
}

/// 模様の引数の受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Styles {
    /// 模様を使わない。
    Unused,
    /// 最後のエラーを変えずに NULL。
    Silent,
    /// NULL と ERROR_INVALID_PARAMETER。
    Invalid,
    /// 並びを読む。
    Read {
        /// 読むバイト数。
        bytes: usize,
    },
}

/// 模様の引数の受け方。
///
/// # 契約
/// - 後: PS_USERSTYLE の他は、個数もポインタも 0 のときだけ受ける @test(only_the_user_style_takes_runs)
/// - 後: PS_USERSTYLE は 1 個から 16 個の並びを個数の分だけ読む。個数 0 で並びを渡すと最後のエラーを変えない @test(the_user_style_reads_one_word_for_each_run)
#[must_use]
///
/// 篩型で絞らない: ゲストの引数はどの値でも (受け方を決めるだけ)
pub fn styles(request: Request) -> Styles {
    if request.style & 0xF != PS_USERSTYLE {
        return if request.count == 0 && !request.given { Styles::Unused } else { Styles::Invalid };
    }
    let count = sake_num::host_len(request.count);
    if count == 0 && request.given {
        Styles::Silent
    } else if count == 0 || count > USER_RUNS || !request.given {
        Styles::Invalid
    } else {
        Styles::Read { bytes: count.saturating_mul(4) }
    }
}

/// 読んだ並びの長さ。作れない並びなら `None`。
///
/// # 契約
/// - 後: 4 バイトごとの長さ。全部 0 の並びと、化粧のペンの 0 の長さは `None` @test(a_cosmetic_pen_takes_no_empty_run)
#[must_use]
///
/// 篩型で絞らない: バイト列はどれでも (長さを読むだけ)
pub fn runs(style: u32, words: &[u8]) -> Option<UserRuns> {
    let lengths: Vec<u32> = words.as_chunks::<4>().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
    if style & PS_GEOMETRIC == 0 && lengths.contains(&0) {
        return None;
    }
    UserRuns::new(&lengths)
}

/// ExtCreatePen の線の種類と太さ。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 線の種類と印。
    pub style: u32,
    /// 太さ。
    pub width: i32,
}

/// できるペンの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 線の種類と印。
    pub style: u32,
    /// 太さ。
    pub width: u32,
    /// PS_NULL でないペンか。偽なら色は 0 で、GetObject は LOGPEN の形。
    pub drawn: bool,
}

/// できるペンの形。作れない種類と太さなら `None`。
///
/// # 契約
/// - 後: PS_NULL は太さ 1 の印の無い形 @test(a_null_pen_keeps_neither_marks_nor_width)
/// - 後: 化粧のペンは太さ 1 だけ。幾何のペンの破線は太さ 0 で作れない @test(refused_shapes_are_the_measured_ones)
#[must_use]
///
/// 篩型で絞らない: ゲストの引数はどの値でも (表を引くだけ)
pub const fn shape(asked: Asked) -> Option<Shape> {
    let Asked { style, width } = asked;
    let kind = style & 0xF;
    let marked = style & !0xF != 0;
    let refused = if style & PS_GEOMETRIC != 0 {
        matches!(kind, 8 | 9) || matches!(kind, 1..=4) && width == 0
    } else if kind == PS_NULL {
        marked
    } else {
        !matches!(kind, 0..=4 | 7 | 8) || marked || width != 1
    };
    if refused {
        None
    } else if kind == PS_NULL {
        Some(Shape { style: PS_NULL, width: 1, drawn: false })
    } else {
        Some(Shape { style, width: width.cast_unsigned(), drawn: true })
    }
}

#[cfg(test)]
mod tests;
