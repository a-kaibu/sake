//! BMP の RLE8 と RLE4 の画素 (guest/d3dxtexbmp.golden で測った物)。
//!
//! 流れが飛ばした画素は、d3dx が何で埋めるか決まらないので、全部の画素を書く流れだけを読む。

/// 画素を書いていく場所。
struct Canvas {
    pixels: Vec<Option<u8>>,
    width: usize,
    height: usize,
    x: usize,
    /// 下から数えた行。
    y: usize,
}

impl Canvas {
    /// 今の位置に索引を書いて右へ進む。画像の外なら `None`。
    fn put(&mut self, index: u8) -> Option<()> {
        if self.x >= self.width {
            return None;
        }
        let row = self.height.checked_sub(1)?.checked_sub(self.y)?;
        let at = row.checked_mul(self.width)?.checked_add(self.x)?;
        *self.pixels.get_mut(at)? = Some(index);
        self.x = self.x.checked_add(1)?;
        Some(())
    }
}

/// `place` 番目の画素の索引。4 ビットは上の桁から交互に読む。
fn nth(bytes: &[u8], place: usize, four: bool) -> Option<u8> {
    if !four {
        return bytes.get(place).copied();
    }
    let byte = *bytes.get(place >> 1)?;
    Some(if place & 1 == 0 { byte >> 4 } else { byte & 15 })
}

/// `stream` を解いた、上の行から並ぶ索引。`four` は RLE4。
///
/// # 契約
/// - 拒む: 画像の外に書くか、途中で切れるか、書かない画素が残れば `None`
/// - 後: 幅掛ける高さの索引 @test(encoded_rows_decode_back) @test(skipped_pixels_are_refused)
///
/// 篩型で絞らない: 流れも大きさもどの値でも (拒む)
#[must_use]
pub(super) fn decode(stream: &[u8], four: bool, width: usize, height: usize) -> Option<Vec<u8>> {
    let mut canvas = Canvas { pixels: vec![None; width.checked_mul(height)?], width, height, x: 0, y: 0 };
    let mut rest = stream;
    while let Some((&[count, value], after)) = rest.split_first_chunk::<2>() {
        rest = after;
        if count > 0 {
            let pair = [value];
            for place in 0..usize::from(count) {
                canvas.put(nth(&pair, if four { place & 1 } else { 0 }, four)?)?;
            }
            continue;
        }
        match value {
            0 => {
                canvas.x = 0;
                canvas.y = canvas.y.checked_add(1)?;
            }
            1 => break,
            2 => {
                let (&[right, up], after) = rest.split_first_chunk::<2>()?;
                rest = after;
                canvas.x = canvas.x.checked_add(usize::from(right))?;
                canvas.y = canvas.y.checked_add(usize::from(up))?;
            }
            count => {
                let pixels = usize::from(count);
                let bytes = if four { pixels.div_ceil(2) } else { pixels };
                let (run, after) = rest.split_at_checked(bytes)?;
                rest = after.get(bytes & 1..)?;
                for place in 0..pixels {
                    canvas.put(nth(run, place, four)?)?;
                }
            }
        }
    }
    canvas.pixels.into_iter().collect()
}

#[cfg(test)]
mod tests;
