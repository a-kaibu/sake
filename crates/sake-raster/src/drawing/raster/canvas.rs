//! 描く先の面への三角形の塗り。

use super::*;

/// 描く先の画素 (行の詰まった青・緑・赤・X かアルファの並び)。
#[derive(Debug)]
pub(in crate::drawing) struct Canvas<'a> {
    /// 幅。
    pub(in crate::drawing) width: u16,
    /// 高さ。
    pub(in crate::drawing) height: u16,
    /// 四つ目のバイトがアルファか (A8R8G8B8)。
    pub(in crate::drawing) alpha: bool,
    /// 全ての画素。
    pub(in crate::drawing) pixels: &'a mut [Channels<u8>],
}

impl Canvas<'_> {
    /// 矩形 `part` を画素 `color` で塗る。
    ///
    /// # 契約
    /// - 後: 面の中の、矩形の中の画素は `color`、外は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Rect<u32>, [u8; _]))]
    pub(in crate::drawing) fn fill(&mut self, part: Rect<u32>, color: Channels<u8>) {
        let [left, top, width, height] = [part.left, part.top, part.right.saturating_sub(part.left), part.bottom.saturating_sub(part.top)].map(host_len);
        for line in self.pixels.chunks_mut(host_len(u32::from(self.width)).max(1)).skip(top).take(height) {
            for pixel in line.iter_mut().skip(left).take(width) {
                *pixel = color;
            }
        }
    }

    /// 三角形 `triangle` の、範囲 `clip` の中の画素を色 `shade` で描き、`blend` で混ぜる。`floor` が在れば、元のアルファの足りない画素は描かない ([`enough`])。
    ///
    /// # 契約
    /// - 前: `floor` が在るのはアルファのある面だけ @caller
    /// - 後: 覆う画素のうち `clip` の中でアルファの足りるものだけが、元の色と前の画素を混ぜた値になる。アルファの無い面の X のバイトは 0、アルファのある面は [`whole::layered`] の値 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Triangle, &Shade, Blend, Option<u8>, Rect<u32>))]
    pub(in crate::drawing) fn paint(&mut self, triangle: &Triangle, shade: &Shade, blend: Blend, floor: Option<u8>, clip: Rect<u32>) {
        for piece in pieces::pieces(triangle) {
            self.cover(&piece, shade, blend, floor, clip);
        }
    }

    /// 切り分けた三角形 `triangle` の、範囲 `clip` の中の画素を色 `shade` で描き、`blend` で混ぜる。
    ///
    /// # 契約
    /// - 前: `floor` が在るのはアルファのある面だけ @caller
    /// - 後: [`Canvas::paint`] の、`triangle` の覆う画素の分 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Piece, &Shade, Blend, Option<u8>, Rect<u32>))]
    pub(super) fn cover(&mut self, triangle: &Piece, shade: &Shade, blend: Blend, floor: Option<u8>, clip: Rect<u32>) {
        let source = Source::of(shade, triangle, self.width);
        let drawn = match (&source, floor) {
            (Source::Texture { dye, .. }, Some(floor)) => Some(passing(*dye, floor)),
            (Source::Texture { .. } | Source::Diffuse(_) | Source::Flat(_), _) => None,
        };
        let opaque = source.opaque(blend, self.alpha);
        let rows = inside(triangle.outline().rows(i64::from(self.height)), clip.top, clip.bottom);
        let stride = host_len(u32::from(self.width));
        let lines = self.pixels.chunks_mut(stride.max(1)).zip(0..self.height);
        for (line, y) in lines.skip(rows.start).take(rows.len()) {
            let span = inside(triangle.outline().span(i64::from(y), i64::from(self.width)), clip.left, clip.right);
            let texels = source.line(y);
            if texels.is_none() && let (Some(opaque), Some(pixels)) = (opaque, line.get_mut(span.clone())) && opaque.paint(y, span.start, pixels) {
                continue;
            }
            // 端数の無いテクセルだけの初めの所は、まとめて混ぜる。
            let whole = texels.zip(line.get_mut(span.clone())).map(|(texels, pixels)| texels.paint(span.start, blend, self.alpha, drawn.as_ref(), pixels)).absent(Absent::NotFound, 0);
            // アルファのある描く先は、元の色を先に 8 ビットにする。
            let first = if self.alpha { Blend::Replace } else { blend };
            for (x, pixel) in (0..self.width).zip(line).skip(span.start).take(span.len()).skip(whole) {
                let under = *pixel;
                let color = match texels.and_then(|line| Some((line.dye, line.texel(x)?))) {
                    Some((dye, texel)) => dye.on(shares(texel)),
                    None => source.at(x, y),
                };
                let [_, _, _, alpha] = color;
                if !enough(alpha, floor) {
                    continue;
                }
                let made = blended(color, first, under);
                *pixel = if self.alpha {
                    whole::layered(made, blend, under)
                } else {
                    let [blue, green, red, _] = made;
                    [blue, green, red, 0]
                };
            }
        }
    }
}
