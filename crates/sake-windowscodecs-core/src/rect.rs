//! ゲストの矩形の語の受け方・切り詰め方・向きの変え方。

use sake_image::{Rect, Size, Turn};

use super::refusal::Refusal;

#[cfg(test)]
mod tests;

/// ゲストの WICRect の四つの語 (X・Y・Width・Height)。
pub type Words = [i32; 4];

/// 絵の中の矩形。負の値はどれも桁あふれとして断る (ビットマップ)。
///
/// # 契約
/// - 拒む: 負の値があれば `ValueOverflow`、空か絵からはみ出せば `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 絵に収まる空でない矩形 @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub fn inside(words: Words, size: Size) -> Result<Rect, Refusal> {
    let [x, y, width, height] = words;
    let (Ok(x), Ok(y), Ok(width), Ok(height)) = (u32::try_from(x), u32::try_from(y), u32::try_from(width), u32::try_from(height)) else {
        return Err(Refusal::ValueOverflow);
    };
    let rect = Rect { x, y, size: Size { width, height } };
    if width == 0 || height == 0 || !size.holds(rect) { Err(Refusal::InvalidArgument) } else { Ok(rect) }
}

/// 絵の中の矩形。負の値も E_INVALIDARG で断る (切り抜き)。
///
/// # 契約
/// - 拒む: 負の値があるか、空か、絵からはみ出せば `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 絵に収まる空でない矩形 @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub fn clipped(words: Words, size: Size) -> Result<Rect, Refusal> {
    inside(words, size).map_err(|_| Refusal::InvalidArgument)
}

/// 負の幅と高さだけを断る (変換器と向きの変換は、源を読む前にこれと大きさを見る)。
///
/// # 契約
/// - 拒む: 負の幅か高さは `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 幅と高さ @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub fn extent(words: Words) -> Result<Size, Refusal> {
    let [_, _, width, height] = words;
    match (u32::try_from(width), u32::try_from(height)) {
        (Ok(width), Ok(height)) => Ok(Size { width, height }),
        (Err(_), _) | (_, Err(_)) => Err(Refusal::InvalidArgument),
    }
}

/// 呼んだ側の頼んだ、一つの向きの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    /// 始まり。
    pub start: u32,
    /// 長さ。
    pub count: u32,
}

/// CreateBitmapFromSourceRect の一つの向きの範囲: 源の長さ `length` に切り詰めた始まりと長さ。始まりと長さは符号付きの語。
///
/// # 契約
/// - 拒む: 長さが正でない範囲・源の外だけの範囲は `InvalidArgument`、終わりが 0x7fffffff を超えれば `ValueOverflow` @kani(wic_ranges_are_cut)
/// - 後: 源に収まる空でない範囲。負の始まりは 0 に切り詰める @kani(wic_ranges_are_cut) @test(sake::guests wicguestbmp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub fn cut(wish: Wish, length: u32) -> Result<(u32, u32), Refusal> {
    let (first, count) = (wish.start.cast_signed(), wish.count.cast_signed());
    let end = i64::from(first).wrapping_add(i64::from(count));
    if count <= 0 || end <= 0 || i64::from(first.max(0)) >= i64::from(length) {
        return Err(Refusal::InvalidArgument);
    }
    if end > i64::from(i32::MAX) {
        return Err(Refusal::ValueOverflow);
    }
    let from = first.max(0).cast_unsigned();
    let to = u32::try_from(end).map_err(|_| Refusal::ValueOverflow)?.min(length);
    Ok((from, to.wrapping_sub(from)))
}

/// 向きを変えた絵の矩形の語を、大きさ `under` の元の絵の矩形の語にする。はみ出した矩形も、元の絵のはみ出した矩形になる。
///
/// # 契約
/// - 前: 幅と高さは負でない
/// - 後: 収まる矩形なら [`Turn::source`] の矩形。32 ビットに収まらない値は端に切り詰める @kani(wic_turned_words)
///
/// 篩型で絞らない: 語はどの値でも
#[must_use]
pub fn turned(words: Words, turn: Turn, under: Size) -> Words {
    let [x, y, width, height] = words;
    let (x, y, width, height) = if turn.swaps() { (y, x, height, width) } else { (x, y, width, height) };
    let flipped = |flip: bool, length: u32, start: i32, count: i32| {
        if !flip {
            return start;
        }
        let at = i64::from(length).wrapping_sub(i64::from(start)).wrapping_sub(i64::from(count));
        let [a, b, c, d, ..] = at.clamp(i64::from(i32::MIN), i64::from(i32::MAX)).to_le_bytes();
        i32::from_le_bytes([a, b, c, d])
    };
    [flipped(turn.across(), under.width, x, width), flipped(turn.down(), under.height, y, height), width, height]
}
