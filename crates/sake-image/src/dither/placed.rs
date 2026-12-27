//! 位置で決まる閾値で色を選ぶ。

use super::*;

/// 位置によって答えの変わる変換。
#[derive(Clone, Debug, Save)]
pub(super) struct Placed {
    #[save(1)]
    pub(super) read: Read,
    #[save(2)]
    pub(super) style: Style,
    /// 透明にする画素の透明度の上限 (含まない) と、その値。
    #[save(3)]
    pub(super) clear: Option<(u8, u8)>,
}

impl Placed {
    /// 位置によって変わる変換を作る。画素だけで決まるなら `None`。
    ///
    /// # 契約
    /// - 拒む: 模様を受けない形式とパレットは `Refused::Pattern`、要るパレットが無ければその拒み。ディザもしきい値も効かない変換は `None`
    /// - 後: 読み方と値の決め方 @test(dithers_work_only_on_coarse_formats)
    pub(super) fn new(order: Order<'_>) -> Result<Option<Placed>, Refused> {
        let Order { from, source, to, target, dither, clear } = order;
        let (depth, gray) = match to {
            Format::BlackWhite => (Depth::One, Some(Predefined::BlackWhite)),
            Format::Gray2 => (Depth::Two, Some(Predefined::Gray4)),
            Format::Gray4 => (Depth::Four, Some(Predefined::Gray16)),
            Format::Index(depth) => (depth, None),
            Format::Bgr555 | Format::Bgr565 => {
                if dither != Dither::Ordered(Pattern::Bayer4) {
                    return Ok(None);
                }
                let style = Style::Packed(Write::new(to, None)?);
                return Ok(Some(Placed { read: Read::new(from, source)?, style, clear: None }));
            }
            Format::Gray8
            | Format::Gray16
            | Format::Bgr24
            | Format::Rgb24
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Rgb48
            | Format::Rgba64
            | Format::Cmyk32
            | Format::Alpha8 => return Ok(None),
        };
        // 源の値がそのまま番目になるなら、どのディザでも写すだけ。
        if target.is_some_and(|palette| palette.names(from, to)) {
            return Ok(None);
        }
        let grays = gray.map(|kind| Palette::predefined(kind, false));
        let (palette, curve) = match &grays {
            Some(palette) => (palette, Some(Box::new(Curve::new()))),
            None => (target.ok_or(Refused::TargetPalette)?, None),
        };
        let index = if gray.is_some() { 0 } else { clearest(palette, depth) };
        let clear = (clear > 0).then_some((clear, index));
        let style = match dither {
            Dither::None if clear.is_none() => return Ok(None),
            Dither::None => Style::Plain(Write::new(to, target)?),
            Dither::Ordered(pattern) => {
                let cube = if to == Format::Index(Depth::Eight) { palette.kind().and_then(Cube::of) } else { None };
                Style::Cube(pattern, cube.ok_or(Refused::Pattern)?)
            }
            Dither::Spread => Style::Spread(depth, Box::new(Spreading { nearest: Nearest::new(palette, depth), colors: palette.pixels(), gray: curve })),
        };
        Ok(Some(Placed { read: Read::new(from, source)?, style, clear }))
    }

    /// `at` (列と行) から始まる一行を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。最後のバイトの端数のビットは変えない @test(errors_spread_as_measured) @test(patterns_follow_the_place)
    #[flux_rs::spec(fn(&Self, &mut Errors, Run, &[u8], &mut [u8]))]
    pub(super) fn row(&self, errors: &mut Errors, run: Run, source: &[u8], target: &mut [u8]) {
        let Run { x, y, width } = run;
        let mut pixels = vec![BLACK; index(width)];
        self.read.row(source, &mut pixels);
        let (depth, mut values) = match &self.style {
            Style::Packed(write) => {
                for (pixel, step) in pixels.iter_mut().zip(0_u32..) {
                    // 幅が奇数の矩形の最後の画素は、矩形の三列目の模様を使う。
                    let lone = width & 1 == 1 && step.wrapping_add(1) == width;
                    let column = x.wrapping_add(if lone { 2 } else { step });
                    *pixel = packed_offset(*pixel, column, y, write.has_wide_green());
                }
                write.row(&pixels, target);
                return;
            }
            Style::Plain(Write::Small(depth, value)) => {
                let mut values = Vec::with_capacity(pixels.len());
                for pixel in &pixels {
                    values.push(value.of(*pixel));
                }
                (*depth, values)
            }
            Style::Plain(write) => {
                write.row(&pixels, target);
                return;
            }
            Style::Cube(pattern, cube) => {
                let mut values = Vec::with_capacity(pixels.len());
                for (pixel, step) in pixels.iter().zip(0_u32..) {
                    values.push(cube.index(*pattern, x.wrapping_add(step), y, *pixel));
                }
                (Depth::Eight, values)
            }
            Style::Spread(depth, spreading) => {
                if errors.next != Some(y) {
                    errors.cells.clear();
                }
                let values = spreading.row(&mut errors.cells, &pixels, y & 1 == 0);
                errors.next = y.checked_add(1);
                (*depth, values)
            }
        };
        if let Some((below, index)) = self.clear {
            for (value, &[_, _, _, alpha]) in values.iter_mut().zip(&pixels) {
                if alpha < below {
                    *value = index;
                }
            }
        }
        pack(depth, &values, target);
    }
}
