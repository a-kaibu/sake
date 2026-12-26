//! ウィンドウ全体の面 (GetWindowDC) の、枠の層。
//!
//! クライアントの中の画素はクライアントの面にあり、外 (枠) の画素はこの層にある。描くときは二つを一枚に合わせ、描いた後で分け戻す。
//! 層の描いていない画素は [`BLANK`]: GDI は 32 ビットの画素の四つ目のバイトに 0 を書くので、描いた画素はこれと違う。

use sake::win::geom::Rect;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::PIXEL;

/// 描いていない画素。
pub(super) const BLANK: [u8; PIXEL] = [0, 0, 0, 0xFF];

/// 一つのウィンドウの枠の層。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct FrameLayer {
    /// 画面の座標のウィンドウの長方形。
    #[save(1)]
    pub(super) rect: Rect<i32>,
    /// ウィンドウの大きさの画素 (上から下への 32 ビットの行)。クライアントの中の画素は使わない。
    #[save(2)]
    pixels: Vec<u8>,
    /// 前にホストへ見せてから、見せる画素か場所が変わった。
    #[save(3, absent = false)]
    unshown: bool,
}

/// 大きさ `(width, height)` の面の画素の数。
fn count((width, height): (u32, u32)) -> usize {
    sake::guest::host_len(width).saturating_mul(sake::guest::host_len(height))
}

/// 面 `(width, _)` の `at` 番目の画素が、左上 `offset`・大きさ `size` の長方形の中なら、その長方形の中の番号。
fn inside(at: usize, width: u32, offset: (i64, i64), size: (u32, u32)) -> Option<usize> {
    let width = sake::guest::host_len(width).max(1);
    let x = i64::try_from(at.checked_rem(width)?).ok()?.checked_sub(offset.0)?;
    let y = i64::try_from(at.checked_div(width)?).ok()?.checked_sub(offset.1)?;
    let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
    (x < size.0 && y < size.1).then(|| sake::guest::host_len(y).saturating_mul(sake::guest::host_len(size.0)).saturating_add(sake::guest::host_len(x)))
}

impl FrameLayer {
    /// ウィンドウの長方形 `rect` の、何も描いていない層。
    pub(super) fn new(rect: Rect<i32>) -> FrameLayer {
        FrameLayer { rect, pixels: BLANK.repeat(count(rect.size())), unshown: false }
    }

    /// ウィンドウの長方形を `rect` にする。大きさが変われば枠は描き直されるので、描いた画素を捨てる。描いた画素があれば、
    /// 次に見せるときに新しい場所 (大きさが変われば何も描いていない枠) を見せる。
    pub(super) fn place(&mut self, rect: Rect<i32>) {
        if rect == self.rect {
            return;
        }
        let drawn = self.drawn();
        if rect.size() == self.rect.size() {
            self.rect = rect;
        } else {
            *self = FrameLayer::new(rect);
        }
        self.unshown |= drawn;
    }

    /// 枠に描いた画素があるか。
    fn drawn(&self) -> bool {
        self.pixels.as_chunks::<PIXEL>().0.iter().any(|pixel| *pixel != BLANK)
    }

    /// 描いた画素があれば、場所が変わったので次にもう一度見せる印を付ける。
    pub(super) fn show_again(&mut self) {
        self.unshown |= self.drawn();
    }

    /// 前に見せてから変わったかの印。
    pub(super) const fn unshown(&self) -> bool {
        self.unshown
    }

    /// 印を `unshown` にする。
    pub(super) const fn mark(&mut self, unshown: bool) {
        self.unshown = unshown;
    }

    /// 前に見せてから変わっていれば、ホストへ見せる画素 (四つ目のバイトは描いた画素が 255、他が 0 で色も 0) を渡して印を消す。
    pub(super) fn take_unshown(&mut self) -> Option<Vec<u8>> {
        core::mem::take(&mut self.unshown).then(|| {
            let shown = self.pixels.as_chunks::<PIXEL>().0.iter().map(|&[blue, green, red, mark]| if [blue, green, red, mark] == BLANK { [0; PIXEL] } else { [blue, green, red, 0xFF] });
            shown.collect::<Vec<_>>().concat()
        })
    }

    /// クライアント (長方形 `client`、画素 `canvas`) と枠の層を合わせたウィンドウの大きさの一枚の、バイトの範囲 `range`。
    /// 全体の外と、まだ描いていないクライアントの画素は 0。
    ///
    /// 手間は範囲の長さに比例する (全体を作らない)。
    pub(super) fn read(&self, client: Rect<i32>, canvas: &[u8], range: core::ops::Range<usize>) -> Vec<u8> {
        let (offset, size, width) = (self.offset(client), client.size(), self.rect.size().0);
        let pixel = |at: usize| {
            let (from, index) = match inside(at, width, offset, size) {
                Some(inner) => (canvas, inner),
                None => (self.pixels.as_slice(), at),
            };
            from.as_chunks::<PIXEL>().0.get(index).copied().absent(Absent::Unset, [0; PIXEL])
        };
        let mut out = vec![0; range.len()];
        for (to, at) in out.as_chunks_mut::<PIXEL>().0.iter_mut().zip(range.start / PIXEL..) {
            *to = pixel(at);
        }
        out
    }

    /// 合わせた一枚のバイトの範囲 `start..` に `bytes` を書き、クライアントの画素 `canvas` と枠の層に分ける。範囲が画素の
    /// 境目でないか全体の外なら何も書かず `None`。
    ///
    /// 手間は `bytes` の長さに比例する。
    pub(super) fn write(&mut self, client: Rect<i32>, canvas: &mut [u8], start: usize, bytes: &[u8]) -> Option<()> {
        let (offset, size, width) = (self.offset(client), client.size(), self.rect.size().0);
        let (pixels, rest) = bytes.as_chunks::<PIXEL>();
        let end = start.checked_add(bytes.len())?;
        if !start.is_multiple_of(PIXEL) || !rest.is_empty() || end > self.pixels.len() {
            return None;
        }
        let mut changed = false;
        for (at, pixel) in (start / PIXEL..).zip(pixels) {
            if let Some(inner) = inside(at, width, offset, size) {
                if let Some(to) = canvas.as_chunks_mut::<PIXEL>().0.get_mut(inner) {
                    *to = *pixel;
                }
            } else if let Some(frame) = self.pixels.as_chunks_mut::<PIXEL>().0.get_mut(at) {
                changed |= *frame != *pixel;
                *frame = *pixel;
            }
        }
        self.unshown |= changed;
        Some(())
    }

    /// ウィンドウの左上からクライアントの左上まで (横、縦)。
    fn offset(&self, client: Rect<i32>) -> (i64, i64) {
        (i64::from(client.left).saturating_sub(i64::from(self.rect.left)), i64::from(client.top).saturating_sub(i64::from(self.rect.top)))
    }
}

#[cfg(test)]
mod tests;
