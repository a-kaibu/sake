//! 描く図形の一画素ずつの色。

use super::*;

/// 筆の色と、コントラストで決まる表。
#[derive(Clone, Copy, Debug)]
pub(super) struct Pigment {
    /// 筆の色の青・緑・赤。
    pub(super) color: [u8; 3],
    /// 筆の不透明度。
    pub(super) alpha: u8,
    /// 塗る標本の数ごとの不透明度。
    pub(super) inks: &'static [u8; 17],
    /// 色の値の光の強さ。
    pub(super) linear: &'static [u8; 256],
    /// 光の強さの色の値。
    pub(super) curved: &'static [u8; 256],
}

/// 並び `format` の画素 `value` を読んで、何も重ねずに書き戻した値。
///
/// # 契約
/// - 後: Argb32 は、不透明度を掛けて戻した値。他は変わらない @test(sake::guests gdipink::the_default_host_matches_windows)
pub(super) fn returned(format: PixelFormat, value: u64) -> u64 {
    if format == PixelFormat::Argb32 { recast(PixelFormat::Pargb32, format, recast(format, PixelFormat::Pargb32, value)) } else { value }
}

impl Pigment {
    /// 色 `color` の、コントラスト `contrast` の描き方。
    pub(super) fn of(color: u32, contrast: u32) -> Option<Pigment> {
        let at = host_len(contrast);
        let [blue, green, red, alpha] = color.to_le_bytes();
        Some(Pigment { color: [blue, green, red], alpha, inks: INKS.get(at)?, linear: LINEAR.get(at)?, curved: CURVED.get(at)? })
    }

    /// 不透明度を掛けた色 `color` の筆の描き方。表は同じ。
    pub(super) fn recolored(&self, color: u32) -> Pigment {
        let [blue, green, red, alpha] = low_word(recast(PixelFormat::Pargb32, PixelFormat::Argb32, u64::from(color))).to_le_bytes();
        Pigment { color: [blue, green, red], alpha, ..*self }
    }

    /// 画素の色 `shade` (不透明度を掛けた値) の筆は色に、無ければ一色の筆を、不透明度 `ink` で薄めた色。
    pub(super) fn inked(&self, shade: Option<u32>, ink: u8) -> u32 {
        match shade {
            Some(shade) => u32::from_le_bytes(shade.to_le_bytes().map(|value| premultiplied(value, Alpha(ink)))),
            None => self.thinned(ink),
        }
    }

    /// 不透明度 `ink` で薄めた、不透明度を掛けた筆の色。
    ///
    /// # 契約
    /// - 後: 不透明度の積を丸めてから色に掛けた値 @kani(gdiplus_printed_inks)
    pub(super) fn thinned(&self, ink: u8) -> u32 {
        let alpha = premultiplied(self.alpha, Alpha(ink));
        let [blue, green, red] = self.color.map(|value| premultiplied(value, Alpha(alpha)));
        u32::from_le_bytes([blue, green, red, alpha])
    }

    /// 並び `format` の画素 `value` に、三色の濃さ `levels` (赤・緑・青) で重ねた値。
    ///
    /// # 契約
    /// - 後: 三色とも 0 か、透明な筆なら [`returned`]。他は、不透明度を掛けた色に [`Pigment::blended`] で混ぜた不透明な色で、全て塗る不透明な筆は筆の色 @test(sake::guests gdipstr::the_default_host_matches_windows)
    pub(super) fn tinted(&self, format: PixelFormat, value: u64, [red, green, blue]: [u8; 3]) -> u64 {
        let levels = [blue, green, red];
        if levels == [0; 3] || self.alpha == 0 {
            return returned(format, value);
        }
        let under = if format == PixelFormat::Rgb32 { value } else { recast(format, PixelFormat::Pargb32, value) };
        let mut mixed = [0; 3];
        if levels == [FULL; 3] && self.alpha == u8::MAX {
            mixed = self.color;
        } else {
            for (((to, ink), under), level) in mixed.iter_mut().zip(self.color).zip(low_word(under).to_le_bytes()).zip(levels) {
                *to = Tones { linear: self.linear, curved: self.curved, alpha: self.alpha }.blended(Blend { ink, under, level });
            }
        }
        let [blue, green, red] = mixed;
        u64::from(u32::from_le_bytes([blue, green, red, u8::MAX]))
    }

    /// 16 ビットの色の並び `format` の行 `row` に、濃さ `depths` の筆の色を散らして書く。行の始めの画素の番地は `address`、位置は `corner`。
    ///
    /// # 契約
    /// - 拒む: 行が短ければ `None`
    /// - 後: SourceCopy なら塗る画素だけを置き換える [`scatter_copy`]、他は重ねる [`scatter_row`] の値 @test(sake::guests gdiptf::the_default_host_matches_windows)
    /// - 失敗: 変えうる row — 短い行の終わりまで書く
    pub(super) fn scatter(&self, format: PixelFormat, copy: bool, row: &mut [u8], (depths, blanks, shades): (&[Depth], bool, &[u32]), (address, (column, line)): (u32, (u32, u32))) -> Option<()> {
        let mut colors = Vec::with_capacity(depths.len());
        let mut counts = Vec::with_capacity(depths.len());
        for (index, depth) in depths.iter().enumerate() {
            let shade = shades.get(index).copied();
            let (color, count) = match depth {
                Depth::Whole => (self.inked(shade, u8::MAX), 1),
                Depth::Of16(0) => (0, u32::from(blanks)),
                Depth::Of16(count) => (self.inked(shade, self.inks.get(usize::from(*count)).copied()?), 1),
                Depth::Each(_) => return None,
            };
            colors.push(color);
            counts.push(count);
        }
        // 一色でない筆は、塗らない画素を元のまま残す (guest/gdippt.golden)
        let held = if shades.is_empty() { Vec::new() } else { row.to_vec() };
        let scattered = if copy {
            scatter_copy(format, row, (&colors, &Strip { first: 0, counts }), Scattered { origin: [0, 0], column, line })
        } else {
            scatter_row(format, false, row, &colors, (address, Scattered { origin: [0, 0], column, line }))
        };
        for ((pixel, was), depth) in row.as_chunks_mut::<2>().0.iter_mut().zip(held.as_chunks::<2>().0).zip(depths) {
            if matches!(depth, Depth::Of16(0)) {
                *pixel = *was;
            }
        }
        scattered
    }

    /// 画素の並び `row` の始めの画素から、濃さ `depths` を順に重ねる。
    ///
    /// # 契約
    /// - 拒む: 行が短ければ `None`
    /// - 後: 塗らない画素は [`returned`] @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
    #[flux_rs::spec(fn(&Self, PixelFormat, &mut Mixer, &mut [u8], (&[Depth], bool, &[u32])) -> Option<()>)]
    pub(super) fn lay(&self, format: PixelFormat, mixer: &mut Mixer<'_>, row: &mut [u8], (depths, blanks, shades): (&[Depth], bool, &[u32])) -> Option<()> {
        // 48 ビットの色の絵は描く前に全体を直してあり、塗らない画素はもう直さない
        // 一色でない筆は、塗らない画素を直さない (guest/gdippt.golden)
        let settled = format == PixelFormat::Rgb48 || !shades.is_empty();
        let kept = |mixer: &Mixer<'_>, value| if settled || mixer.copies() { value } else { returned(format, value) };
        for (index, depth) in (0_u32..).zip(depths) {
            let value = pixel(format, row, index)?;
            let shade = shades.get(host_len(index)).copied();
            let laid = match depth {
                Depth::Whole => mixer.over(Some(self.inked(shade, u8::MAX)), value)?,
                Depth::Of16(0) if blanks => mixer.over(Some(0), value)?,
                Depth::Of16(0) => kept(mixer, value),
                Depth::Of16(count) => mixer.over(Some(self.inked(shade, self.inks.get(usize::from(*count)).copied()?)), value)?,
                Depth::Each(levels) => {
                    let pigment = match shade {
                        Some(shade) => self.recolored(shade),
                        None => *self,
                    };
                    pigment.tinted(format, value, *levels)
                }
            };
            set_pixel(format, row, index, laid)?;
        }
        Some(())
    }
}
