//! 塗りの元と、一行ぶんの塗り。

use super::*;

/// 一つの三角形の、画素ごとの色の求め方。三角形の中で変わらない平面を先に求めておく。
#[derive(Debug)]
pub(super) enum Source<'a> {
    /// 三頂点の色の平面 (青・緑・赤・アルファ、1 が全て)。
    Diffuse([Plane; 4]),
    /// 一つの色 (1 が全て)。
    Flat(Channels<f32>),
    /// テクスチャの標本に色を掛けたもの。
    Texture {
        /// テクスチャ。
        texture: Texture<'a>,
        /// 掛ける頂点の色。
        dye: Dye,
        /// テクセルの単位の横の座標。
        across: Plane,
        /// テクセルの単位の縦の座標。
        down: Plane,
        /// 三角形の列の、読むテクセルの列。座標が行ごとに変わるなら空。
        columns: Columns,
    },
}

impl<'a> Source<'a> {
    /// 幅 `width` の面での、三角形 `triangle` の色 `shade` の求め方。
    ///
    /// # 契約
    /// - 後: `shade` と同じ種類で、テクスチャなら `triangle` の座標の平面を持つ @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub(super) fn of(shade: &'a Shade, triangle: &Piece, width: u16) -> Self {
        match shade {
            Shade::Diffuse => Source::Diffuse(triangle.colors()),
            Shade::Flat(color) => Source::Flat(shares(*color)),
            Shade::Texture { sheet, dye } => {
                let texture = sheet.texture();
                let [across, down] = triangle.coordinates([texture.width, texture.height]);
                let columns = Columns::of(host_range(triangle.outline().columns(i64::from(width))), width, |x| texture.column(across.column(x)?));
                let dye = if texture.alpha { *dye } else { dye.opaque() };
                Source::Texture { texture, dye, across, down, columns }
            }
        }
    }

    /// テクスチャの色をそのまま不透明に置く塗りなら、そのテクスチャと座標。
    ///
    /// # 契約
    /// - 拒む: テクスチャの色を変える頂点の色か、元の色で置き換えない混ぜ方か、アルファのある描く先なら `None`
    /// - 後: 画素がテクスチャの標本の青・緑・赤だけで決まるときの塗り方 @test(an_opaque_texture_paints_what_the_general_path_paints)
    pub(super) fn opaque(&self, blend: Blend, alpha: bool) -> Option<Opaque<'a>> {
        let Source::Texture { texture, dye, across, down, .. } = self else { return None };
        // 掛ける値が 1、足す色が 0 で、アルファは 1。
        let unchanged = *dye == Dye { tint: [u8::MAX, u8::MAX, u8::MAX, 0], glow: [0, 0, 0, u8::MAX] };
        // アルファ 1 の Over は元の色そのもの。
        (unchanged && !alpha && matches!(blend, Blend::Over | Blend::Replace)).then_some(Opaque { texture: *texture, across: *across, down: *down })
    }

    /// 行 `y` の画素が、列ごとに一つのテクセルだけを読むなら、その行のテクセル。
    ///
    /// # 契約
    /// - 拒む: テクスチャでないか、座標が斜めに変わるか、隣の行を混ぜるなら `None`
    /// - 後: 列の番号で引くテクセルの行 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn line(&self, y: u16) -> Option<Line<'_>> {
        match self {
            Source::Texture { texture, dye, down, columns, .. } => Some(Line { texture, dye: *dye, texels: texture.line(down.row(y)?)?, columns }),
            Source::Diffuse(_) | Source::Flat(_) => None,
        }
    }

    /// 画素 (`x`, `y`) の色 (1 が全て)。
    ///
    /// # 契約
    /// - 後: 求め方の画素での色 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    pub(super) fn at(&self, x: u16, y: u16) -> Channels<f32> {
        match self {
            Source::Diffuse(planes) => planes.map(|plane| plane.at(x, y)),
            Source::Flat(color) => *color,
            Source::Texture { texture, dye, across, down, .. } => dye.on(texture.sample(across.at(x, y), down.at(x, y))),
        }
    }
}

/// 一つの行の、列ごとに一つのテクセルだけを読む画素の色の元。
#[derive(Clone, Copy, Debug)]
pub(super) struct Line<'a> {
    /// テクスチャ。
    pub(super) texture: &'a Texture<'a>,
    /// 掛ける頂点の色。
    pub(super) dye: Dye,
    /// 読む行の全てのテクセル。
    pub(super) texels: &'a [Channels<u8>],
    /// 列ごとの、読むテクセルの列。
    pub(super) columns: &'a Columns,
}

impl Line<'_> {
    /// 列 `x` のテクセルの色。
    ///
    /// # 契約
    /// - 拒む: 隣の列を混ぜる列なら `None`
    /// - 後: [`Texture::sample`] の端数の無い色 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn texel(&self, x: u16) -> Option<Channels<u8>> {
        let (column, _) = *self.columns.from(usize::from(x)).first()?;
        self.texels.get(column?).map(|texel| self.texture.color(*texel))
    }

    /// 面の行の画素 `pixels` (初めは列 `start`) の初めから、隣の列を混ぜない列の続く所までを `blend` で混ぜる。
    /// `drawn` が在れば、アルファの足りないテクセル ([`passing`]) の画素は変えない。
    ///
    /// # 契約
    /// - 後: 進んだ画素の数を返す。進んだ画素は [`whole::row`] か [`whole::tested`] の値 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize, Blend, bool, Option<&[bool; _]>, &mut [[u8; _]]) -> usize)]
    pub(super) fn paint(&self, start: usize, blend: Blend, alpha: bool, drawn: Option<&[bool; 256]>, pixels: &mut [Channels<u8>]) -> usize {
        let mut done = 0usize;
        while let Some(rest) = pixels.get_mut(done..).filter(|rest| !rest.is_empty()) {
            let reads = self.columns.from(start.saturating_add(done));
            let Some(&(Some(column), run)) = reads.first() else { break };
            let mut picked = [[0; 4]; whole::RUN];
            // 等倍の所はテクセルの並びのまま、他は一つずつ集めて混ぜる。
            let straight = self.texels.get(column..).and_then(|texels| texels.get(..run.min(rest.len()))).filter(|texels| texels.len() >= whole::RUN.min(rest.len()));
            let texels = straight.absent_with(Absent::Omitted, || {
                let found = reads.iter().map_while(|(column, _)| self.texels.get((*column)?));
                let mut read = 0usize;
                for (to, texel) in picked.iter_mut().zip(found).take(rest.len()) {
                    *to = *texel;
                    read = read.saturating_add(1);
                }
                picked.get(..read).absent_default(Absent::PastEnd)
            });
            if texels.is_empty() {
                break;
            }
            match drawn {
                Some(drawn) => whole::tested(self.dye, blend, alpha, drawn, texels, rest),
                None => whole::row(self.dye, blend, alpha, texels, rest),
            }
            done = done.saturating_add(texels.len());
        }
        done
    }
}

/// テクスチャの色をそのまま不透明に置く塗り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Opaque<'a> {
    /// テクスチャ。
    texture: Texture<'a>,
    /// テクセルの単位の横の座標。
    across: Plane,
    /// テクセルの単位の縦の座標。
    down: Plane,
}

impl Opaque<'_> {
    /// 行 `y` の、列 `start` からの画素 `pixels` を塗る。塗れない行は `false`。
    ///
    /// # 契約
    /// - 後: 塗った画素は一般の経路の値。縦の座標が列で変わる行と、行を読めない行は何も変えない @test(an_opaque_texture_paints_what_the_general_path_paints)
    pub(super) fn paint(&self, y: u16, start: usize, pixels: &mut [Channels<u8>]) -> bool {
        let Some(row) = self.down.row(y).and_then(|v| self.texture.row(v)) else { return false };
        for (x, pixel) in (u16::clamped(start)..).zip(pixels) {
            *pixel = row.pixel(self.across.at(x, y));
        }
        true
    }
}

#[cfg(test)]
mod tests;
