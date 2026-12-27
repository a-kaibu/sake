//! 帯を描く前に親へ送る NM_CUSTOMDRAW と、親に地を塗らせる DC のずれ (Windows 実機 guest/toolbarshow.golden・toolbarshow6.golden)。

use sake_geom::{Point, Rect, Size};

/// NMTBCUSTOMDRAW の大きさ (32 ビット)。
pub const BYTES: usize = 112;
/// NM_CUSTOMDRAW。
const CUSTOM_DRAW: u32 = 0xFFFF_FFF4;
/// CDDS_PREPAINT。
const PREPAINT: u32 = 1;

/// 親へ送る通知の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// 帯のハンドル。
    pub from: u32,
    /// 帯のコントロールの番号。
    pub id: u32,
    /// 描く DC。
    pub dc: u32,
    /// 帯のクライアントの大きさ。
    pub client: Size<i32>,
}

/// 描き始めの NMTBCUSTOMDRAW。項目の欄、ブラシとペンと色と文字の欄は 0。
///
/// # 契約
/// - 後: hdr、CDDS_PREPAINT、DC、クライアントの矩形の順で、残りは 0 @test(the_notice_holds_its_source)
#[must_use]
pub fn custom_draw(notice: Notice) -> [u8; BYTES] {
    let Notice { from, id, dc, client } = notice;
    let words = [from, id, CUSTOM_DRAW, PREPAINT, dc, 0, 0, client.width.cast_unsigned(), client.height.cast_unsigned()];
    let mut out = [0; BYTES];
    for (at, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *at = word.to_le_bytes();
    }
    out
}

/// MapWindowPoints の答え (下の語が横、上の語が縦の符号つきのずれ)。
///
/// # 契約
/// - 後: 二つの語を符号つきに読んだ組 @test(the_shift_reads_both_words)
#[must_use]
pub fn shift(packed: u32) -> Point<i32> {
    let [a, b, c, d] = packed.to_le_bytes();
    Point { x: i32::from(i16::from_le_bytes([a, b])), y: i32::from(i16::from_le_bytes([c, d])) }
}

/// 仕切り線の二行 (ウィンドウの左上からの矩形): 上が影の色、下が明るい色。
///
/// # 契約
/// - 後: 幅 `width` の高さ 1 の矩形が上から二つ @test(the_divider_is_two_rows)
#[must_use]
pub const fn divider(width: i32) -> [Rect<i32>; 2] {
    [Rect { left: 0, top: 0, right: width, bottom: 1 }, Rect { left: 0, top: 1, right: width, bottom: 2 }]
}

/// ずれを戻すずれ。
///
/// # 契約
/// - 後: 二つの成分の符号を反した組 (あふれは折り返す) @test(going_back_undoes_the_shift)
#[must_use]
pub const fn reversed(by: Point<i32>) -> Point<i32> {
    Point { x: by.x.wrapping_neg(), y: by.y.wrapping_neg() }
}

/// 作業のブロックの中で、バッファの DC のハンドルを受ける番地 (四角の後)。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: ブロックの 16 バイト目 @test(the_slot_follows_the_rectangle)
#[must_use]
pub const fn slot(block: u32) -> Option<u32> {
    block.checked_add(16)
}
