//! ゲームの流れの絵の上の変換の写しの計算: 縮めた行と元の行の対応と、読めた行で作れる画素。

use sake_image::{Format, Rect, Scaler, Turn};
use sake_num::{Absent, OrAbsent as _};

use crate::grid::lines;
use crate::incoming::scan::Band;

#[cfg(test)]
mod tests;

/// 解読する絵の、元の高さと縮めた高さ。
#[derive(Clone, Copy, Debug)]
pub struct Heights {
    /// 元の高さ。
    pub whole: u32,
    /// 縮めた高さ。
    pub small: u32,
}

/// 縮めた行一つが使う元の行の数。
///
/// # 契約
/// - 後: 切り上げた比。`small` が 0 なら 1 @test(sake_windowscodecs_core::shrunk::tests::a_shrunk_row_covers_the_rows_it_was_made_from)
///
/// 篩型で絞らない: 高さはどの値でも
const fn step(Heights { whole, small }: Heights) -> u32 {
    match small {
        0 => 1,
        small => whole.div_ceil(small),
    }
}

/// 縮めた絵の矩形 `rect` を解読するのに読む、元の行。
///
/// # 契約
/// - 後: 矩形の行を作る元の行を全て含み、元の高さに収まる @test(sake_windowscodecs_core::shrunk::tests::a_shrunk_row_covers_the_rows_it_was_made_from)
///
/// 篩型で絞らない: 矩形はどの値でも
#[must_use]
pub fn band(rect: Rect, heights: Heights) -> Band {
    let (rows, by) = (lines(rect), step(heights));
    Band { top: rows.start.saturating_mul(by), bottom: rows.end.saturating_mul(by).min(heights.whole) }
}

/// 元の行が上から `ready` まで解読できるとき、矩形 `rect` のうち解読できる行。
///
/// # 契約
/// - 後: 矩形の行の初めからの並びで、全部解読できれば全部 @test(sake_windowscodecs_core::shrunk::tests::a_shrunk_row_covers_the_rows_it_was_made_from)
///
/// 篩型で絞らない: 行の数はどの値でも
#[must_use]
pub fn reached(rect: Rect, ready: u32, heights: Heights) -> Vec<u32> {
    let end = if ready >= heights.whole { heights.small } else { ready.checked_div(step(heights)).absent(Absent::Empty, 0) };
    lines(rect).take_while(|&row| row < end).collect()
}

/// 向きを変えるだけの写し: 源の矩形の画素を、向きと答えの形式に直す。
#[derive(Debug)]
pub struct Turned<'a> {
    /// 向き。
    pub turn: Turn,
    /// 源の形式。
    pub format: Format,
    /// 源の矩形。
    pub part: Rect,
    /// 答えの矩形。
    pub rect: Rect,
    /// 答えの形式に直す、大きさの変換。
    pub scaler: Option<&'a Scaler>,
}

/// 答えの一行。
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    /// 画素。
    pub bytes: Vec<u8>,
    /// バイトごとの、読めた画素から作ったか (0xff) どうか。
    pub mask: Vec<u8>,
}

impl Line {
    /// 置き場の今の行 `kept` に、作れた画素だけを重ねた行。
    ///
    /// # 契約
    /// - 後: 作れたバイトは画素、他は `kept` のまま @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[must_use]
    pub fn over(&self, kept: &[u8]) -> Vec<u8> {
        let mut merged = kept.to_vec();
        for ((kept, &made), &covered) in merged.iter_mut().zip(&self.bytes).zip(&self.mask) {
            if covered == 0xff {
                *kept = made;
            }
        }
        merged
    }

    /// 一つも作れていないか。
    ///
    /// # 契約
    /// - 後: 作れたバイトが無ければ真 @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[must_use]
    pub fn empty(&self) -> bool {
        self.mask.iter().all(|&byte| byte != 0xff)
    }

    /// 全部作れたか。
    ///
    /// # 契約
    /// - 後: 全てのバイトが作れていれば真 @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[must_use]
    pub fn full(&self) -> bool {
        self.mask.iter().all(|&byte| byte == 0xff)
    }
}

impl Turned<'_> {
    /// 源の矩形の上からの詰めた行 `read` (流れが途中で断れば足りない) から作る、答えの行。
    ///
    /// # 契約
    /// - 後: 答えの矩形の行の数の行で、読めた画素を写す所だけが作れた印を持つ @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
    ///
    /// 篩型で絞らない: 行の数はどれでも
    #[must_use]
    pub fn lines(&self, read: &[u8]) -> Vec<Line> {
        let size = self.part.size;
        let row = length(self.format, size.width);
        let total = row.saturating_mul(length_of(size.height));
        let mut whole = read.to_vec();
        whole.resize(total, 0);
        let mut mask = vec![0; total];
        for byte in mask.iter_mut().take(read.len()) {
            *byte = 0xff;
        }
        let (mut pixels, mut mask) = if self.turn.keeps() {
            (whole, mask)
        } else {
            (self.turn.pixels(self.format, size, &whole), self.turn.pixels(self.format, size, &mask))
        };
        let mut answered = self.format;
        if let Some(scaler) = self.scaler {
            // 形式だけを直す大きさの変換は向きを変えないので、読めた行は上からの行のまま。
            answered = scaler.format();
            let rows = read.len().checked_div(row).absent(Absent::Empty, 0);
            pixels = scaler.converted(self.rect.size.width, &pixels);
            mask = vec![0; pixels.len()];
            for byte in mask.iter_mut().take(rows.saturating_mul(length(answered, self.rect.size.width))) {
                *byte = 0xff;
            }
        }
        let row = length(answered, self.rect.size.width).max(1);
        pixels.chunks(row).zip(mask.chunks(row)).map(|(bytes, mask)| Line { bytes: bytes.to_vec(), mask: mask.to_vec() }).collect()
    }
}

/// 形式 `format` の幅 `width` の詰めた一行のバイト数。
///
/// # 契約
/// - 後: 番目に収まらなければ番目の最大 @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
///
/// 篩型で絞らない: 幅はどの値でも
fn length(format: Format, width: u32) -> usize {
    length_of(format.row_bytes(width))
}

/// 番目にする。
///
/// # 契約
/// - 後: 収まらなければ最大 @test(sake_windowscodecs_core::shrunk::tests::only_the_read_pixels_are_placed)
///
/// 篩型で絞らない: 値はどれでも
fn length_of<T: TryInto<usize, Error = core::num::TryFromIntError>>(value: T) -> usize {
    match value.try_into() {
        Ok(length) => length,
        Err(core::num::TryFromIntError { .. }) => usize::MAX,
    }
}
