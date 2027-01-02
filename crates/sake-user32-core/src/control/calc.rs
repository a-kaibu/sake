//! コントロールの手続きが使う、語・様式・位置の計算。

#[cfg(test)]
mod tests;

use core::ops::Range;

use sake_geom::{Point, Rect, Size};

use super::style::{SS_CENTER, SS_RIGHT, SS_TYPEMASK};
use crate::drawtext::Align;

/// 値の下位の語。
///
/// # 契約
/// - 後: 下の 16 ビット @test(words_split_a_value)
#[must_use]
pub const fn low_word(value: u32) -> u32 {
    value & 0xFFFF
}

/// 値の上位の語。
///
/// # 契約
/// - 後: 上の 16 ビット @test(words_split_a_value)
#[must_use]
pub const fn high_word(value: u32) -> u32 {
    value >> 16
}

/// WM_COMMAND の wParam の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// 知らせの番号。
    pub code: u32,
    /// コントロールの番号。
    pub id: u32,
}

impl Command {
    /// wParam。
    ///
    /// # 契約
    /// - 後: 知らせが上位の語、番号の下位の語が下位の語 @test(words_split_a_value)
    #[must_use]
    pub const fn wparam(self) -> u32 {
        self.code << 16 | low_word(self.id)
    }
}

/// 様式のビット一つを立てるか落とすか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bit {
    /// 変えるビット。
    pub mask: u32,
    /// 立てるなら真。
    pub on: bool,
}

impl Bit {
    /// 様式 `style` の、このビットだけを合わせた値。
    ///
    /// # 契約
    /// - 後: `mask` のビットは `on` の通りで、他は変わらない @test(a_bit_is_set_or_cleared)
    #[must_use]
    pub const fn applied(self, style: u32) -> u32 {
        style & !self.mask | if self.on { self.mask } else { 0 }
    }
}

/// 様式 `style` の固定文の揃え方。
///
/// # 契約
/// - 後: SS_CENTER は中央、SS_RIGHT は右、他は左 @test(static_alignment_reads_the_type_bits) @test(sake::guests ctlwrap::the_default_host_matches_windows)
#[must_use]
pub const fn static_align(style: u32) -> Align {
    match style & SS_TYPEMASK {
        SS_CENTER => Align::Center,
        SS_RIGHT => Align::Right,
        _ => Align::Left,
    }
}

/// 親のクライアントの左上 `origin` からの CreateWindowExA の位置と大きさの、画面の座標の長方形。
///
/// # 契約
/// - 後: 位置と大きさを符号つきで足した長方形 (32 ビットの端で止まる) @test(a_child_rect_starts_at_the_origin) @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub const fn child_rect(origin: Point<i32>, at: Point<u32>, size: Size<u32>) -> Rect<i32> {
    let left = origin.x.saturating_add(at.x.cast_signed());
    let top = origin.y.saturating_add(at.y.cast_signed());
    Rect { left, top, right: left.saturating_add(size.width.cast_signed()), bottom: top.saturating_add(size.height.cast_signed()) }
}

/// 左上 `at` に大きさ `size` の像を置いた長方形。
///
/// # 契約
/// - 拒む: 右端か下端が 32 ビットを超えれば `None` @test(an_image_rect_refuses_overflow)
/// - 後: 左上が `at` で、大きさが `size` @test(an_image_rect_refuses_overflow) @test(sake::guests staticicon::the_default_host_matches_windows)
#[must_use]
pub fn image_rect(at: Point<i32>, size: Size<u32>) -> Option<Rect<i32>> {
    let right = at.x.checked_add(i32::try_from(size.width).ok()?)?;
    let bottom = at.y.checked_add(i32::try_from(size.height).ok()?)?;
    Some(Rect { left: at.x, top: at.y, right, bottom })
}

/// EM_GETSEL の戻り値。
///
/// # 契約
/// - 拒む: 終わりが 16 ビットに収まらなければ `None` @test(a_selection_packs_into_words)
/// - 後: 下位の語が始め、上位の語が終わり @test(a_selection_packs_into_words) @test(sake::guests editline::the_default_host_matches_windows)
#[must_use]
pub const fn selection_word(selection: &Range<u32>) -> Option<u32> {
    if selection.end > 0xFFFF { None } else { Some(selection.end << 16 | selection.start) }
}

/// 上位の語が `y`、下位の語が `x` の値 (EM_POSFROMCHAR)。
///
/// # 契約
/// - 拒む: どちらかが 16 ビットの符号の無い数でなければ `None` @test(a_point_packs_into_words)
/// - 後: 下位の語が x、上位の語が y @test(a_point_packs_into_words) @test(sake::guests editline::the_default_host_matches_windows)
#[must_use]
pub fn point_word(at: Point<i32>) -> Option<u32> {
    let x = u16::try_from(at.x).ok()?;
    let y = u16::try_from(at.y).ok()?;
    Some(u32::from(y) << 16 | u32::from(x))
}

/// 一行の文字の中の横の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Along {
    /// クライアントの中の位置。
    pub x: i64,
    /// 一文字目の左端。
    pub margin: i64,
}

impl Along {
    /// 一文字目の左端からの位置。
    ///
    /// # 契約
    /// - 後: `x - margin` (端で止まる) @test(positions_shift_by_the_margin)
    #[must_use]
    pub const fn from_text(self) -> i64 {
        self.x.saturating_sub(self.margin)
    }

    /// 一文字目の左端から `x` の所のクライアントの中の位置。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None` @test(positions_shift_by_the_margin)
    /// - 後: `x + margin` @test(positions_shift_by_the_margin)
    #[must_use]
    pub fn in_client(self) -> Option<i32> {
        i32::try_from(self.x.saturating_add(self.margin)).ok()
    }
}

/// コントロールの面の中の、文字を置ける所の幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room(pub (i64, i64));

impl Room {
    /// 押しボタンと群の枠の下の 1 ドットを除いた所。
    ///
    /// # 契約
    /// - 後: 高さだけ 1 小さい @test(rooms_shrink_by_the_parts)
    #[must_use]
    pub const fn above_edge(self) -> (i64, i64) {
        (self.0.0, self.0.1.saturating_sub(1))
    }

    /// チェックボックスの印と、フォーカスの枠を除いた所。
    ///
    /// # 契約
    /// - 後: 幅は `left` と (フォーカスなら) 1 だけ小さく、高さは 1 小さい @test(rooms_shrink_by_the_parts)
    #[must_use]
    pub fn beside_mark(self, left: i64, focused: bool) -> (i64, i64) {
        (self.0.0.saturating_sub(left).saturating_sub(i64::from(focused)), self.0.1.saturating_sub(1))
    }

    /// 左から `x` を除いた所。
    ///
    /// # 契約
    /// - 後: 幅だけ `x` 小さい @test(rooms_shrink_by_the_parts)
    #[must_use]
    pub const fn right_of(self, x: i64) -> (i64, i64) {
        (self.0.0.saturating_sub(x), self.0.1)
    }
}

/// 横に `width` だけ進んだ位置。
///
/// # 契約
/// - 後: x だけ `width` 大きく (端で止まる)、y は同じ @test(positions_advance_across)
#[must_use]
pub const fn advanced(at: Point<i64>, width: i64) -> Point<i64> {
    Point { x: at.x.saturating_add(width), y: at.y }
}

/// DIB の頭の 1 画素のビット数 (biBitCount)。
///
/// # 契約
/// - 拒む: 頭の 16 バイトより短ければ `None` @test(a_dib_header_names_its_depth)
/// - 後: 14 バイト目からの 2 バイト @test(a_dib_header_names_its_depth) @test(sake::guests staticicon::the_default_host_matches_windows)
#[must_use]
pub fn dib_bit_count(image: &[u8]) -> Option<u16> {
    let head = image.first_chunk::<16>()?;
    Some(u16::from_le_bytes([head[14], head[15]]))
}

/// WM_SIZE の lParam。
///
/// # 契約
/// - 後: 下位の語が幅の下位の語、上位の語が高さの下位の語 @test(a_size_packs_into_words) @test(sake::guests childmove::the_default_host_matches_windows)
#[must_use]
pub const fn size_word(size: Size<u32>) -> u32 {
    low_word(size.height) << 16 | low_word(size.width)
}
