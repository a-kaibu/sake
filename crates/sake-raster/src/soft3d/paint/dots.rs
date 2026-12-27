//! 線と点を塗る。

use super::*;

/// 線を画素の経路で面へ描く。
/// # Errors
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ [`Beyond`]。
pub fn rasterize_line(bytes: &mut [u8], plane: Plane, (ends, shading): ([Vertex; 2], Shading), view: Rect, pipe: &mut Pipe<'_>, last: bool) -> Result<(), Beyond> {
    if beside(&ends.map(|vertex| vertex.at), view) {
        return Ok(());
    }
    let ends = laid(pipe, ends);
    let scale = Scale::thin(nearest_of(ends.each_ref()));
    let tips = ends.map(|vertex| Tip { at: vertex.at, values: valued(&vertex, pipe.fog, scale) });
    stroke(bytes, plane, shading, view, pipe, (tips, Cut::Line, last))
}

/// 点を画素の経路で面へ描く。
/// # Errors
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ [`Beyond`]。
pub fn rasterize_point(bytes: &mut [u8], plane: Plane, (vertex, shading): (&Vertex, Shading), view: Rect, pipe: &mut Pipe<'_>) -> Result<(), Beyond> {
    let [x, y] = pixel_of(vertex.at)?;
    let [vertex] = laid(pipe, [*vertex]);
    band(bytes, plane, shading, view, pipe, Span { x, y, length: 1, back: false, start: valued(&vertex, pipe.fog, Scale::thin(vertex.rhw)), change: Values::ZERO, down: None })
}

/// 線の歩みの画素を書く。
pub(super) fn stroke(bytes: &mut [u8], plane: Plane, shading: Shading, view: Rect, pipe: &mut Pipe<'_>, (tips, cut, last): ([Tip; 2], Cut, bool)) -> Result<(), Beyond> {
    let Some(mut walk) = line::Walk::new(tips, view, cut, last)? else { return Ok(()) };
    while let Some(next) = walk.pixel() {
        band(bytes, plane, shading, view, pipe, next)?;
    }
    Ok(())
}

/// 全ての頂点が矩形の同じ側の外にあるか。
pub(super) fn beside(places: &[[f32; 2]], view: Rect) -> bool {
    let edge = |at: i32| f64::from(at);
    let [mut left, mut top, mut right, mut bottom] = [true; 4];
    for at in places {
        let [x, y] = at.map(f64::from);
        left &= x < edge(view.left);
        top &= y < edge(view.top);
        right &= x >= edge(view.right);
        bottom &= y >= edge(view.bottom);
    }
    left || top || right || bottom
}

/// 画素が矩形の中か。
pub(super) fn inside(rect: Rect, x: u32, y: u32) -> bool {
    let (x, y) = (i64::from(x), i64::from(y));
    x >= i64::from(rect.left) && x < i64::from(rect.right) && y >= i64::from(rect.top) && y < i64::from(rect.bottom)
}

/// 画素を一つ、画素の経路に通した結果。色と深度の面に書く値で、書かない方は `None`。
pub(super) fn dot(bytes: &[u8], plane: Plane, shading: Shading, pipe: &Pipe<'_>, at: [u32; 2], next: &Dot) -> Option<(Option<u32>, Option<u32>)> {
    let old = plane.beyond_right(bytes, at)?;
    let [mut blue, mut green, mut red, mut alpha] = next.words;
    if let Some(texture) = pipe.texture {
        let texel = texture.sample(next.texture, next.level)?;
        let [.., opacity] = texel;
        if texture.pierced(opacity, at) {
            return None;
        }
        let [r, g, b, a] = texture.stage.shaded(texel, [red, green, blue, alpha].map(|word| u32::from(word >> 8)));
        [blue, green, red, alpha] = [word_of(b)?, word_of(g)?, word_of(r)?, word_of(a)?];
    }
    if pipe.alpha_test.is_some_and(|test| !test.passes(alpha)) {
        return None;
    }
    let deep = match pipe.depth.as_deref() {
        Some(depth) => {
            let stored = depth.plane.beyond_right(depth.bytes, at)?;
            let (passed, written) = depth.tested(next.depth, stored);
            if !passed {
                return Some((None, written));
            }
            written
        }
        None => None,
    };
    if shading.specular {
        let [low, middle, high] = next.specular;
        (blue, green, red) = (blue.saturating_add(low), green.saturating_add(middle), red.saturating_add(high));
    }
    if let Some(fog) = pipe.fog {
        let [low, middle, high, _] = fog.color.to_le_bytes();
        let mixed = |word: u16, fog: u8| {
            let [_, value] = word.to_le_bytes();
            u16::from(next.fog.mixed(value, fog)) << 8
        };
        (blue, green, red) = (mixed(blue, low), mixed(green, middle), mixed(red, high));
    }
    let raw = output::packed(plane.format(), pipe.blend, old, [blue, green, red, alpha], shading.dither.then_some(at))?;
    Some((Some(raw), deep))
}

/// 整数のチャンネルの 8.8 の語。
pub(super) fn word_of(channel: u32) -> Option<u16> {
    Some(u16::from(u8::try_from(channel).ok()?) << 8)
}
