//! Direct3D 9 の三角形の画素。装置にも状態にも依らない規則だけを持つ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9draw.golden の面の全体のハッシュと一致):
//! - 頂点の位置は 1/256 画素へ、半分は偶数へ丸める。画素の中心は整数の位置で、辺の上の中心は上の辺か左の辺だけが持つ。
//! - 色は 1 を全てとする単精度で、三頂点の平面 ([`Plane`])、テクスチャの標本 ([`super::sample`]) からの変調、混ぜの順に求め、最後に
//!   一度だけ 8 ビットへ、半分は偶数へ丸める。描いた画素の X のバイトは 0 になり、アルファのある面の混ぜは [`whole::layered`]
//!   (guest/d3d9shade.golden)。

use self::columns::Columns;
pub(in crate::win) use self::mesh::{Mesh, Triangle};
use self::pieces::{Piece, Spot};
use super::sample::{Plane, Sheet, Texture};
use crate::guest::host_len;
use crate::win::division::{ceil_div, floor_div};
use crate::win::geom::{Rect, edge};
use crate::win::single::nearest_f32;

/// 位置の端数の細かさ (1 画素の分け方)。
const GRID: i64 = 256;

/// 画素の四つの値 (青・緑・赤・アルファの順、面の並びと同じ)。
pub(in crate::win) type Channels<T> = [T; 4];

/// 描く先に置いた頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Corner {
    /// 横の位置 (1/[`GRID`] 画素)。
    pub(in crate::win) x: i64,
    /// 縦の位置 (1/[`GRID`] 画素)。
    pub(in crate::win) y: i64,
    /// 丸める前の位置。
    pub(in crate::win) place: [f32; 2],
    /// 色。
    pub(in crate::win) color: Channels<u8>,
    /// 混ぜる前に足す色 (アルファは使わない)。
    pub(in crate::win) glow: Channels<u8>,
    /// テクスチャの座標。
    pub(in crate::win) uv: [f32; 2],
}

/// 画素の元の色。
#[derive(Clone, Debug)]
pub(in crate::win) enum Shade {
    /// 頂点の色を三頂点の平面で補間したもの。
    Diffuse,
    /// 一つの色。
    Flat(Channels<u8>),
    /// テクスチャの標本に頂点の色を掛けたもの。
    Texture {
        /// 標本するテクスチャ。
        sheet: Sheet,
        /// 標本に掛ける頂点の色。
        dye: Dye,
    },
}

/// テクスチャの標本に掛ける、どの頂点も同じ頂点の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Dye {
    /// 掛ける値 (掛けないなら 255、テクスチャの値を使わないなら 0)。
    pub(in crate::win) tint: Channels<u8>,
    /// 掛けた後に足す値 (足さないなら 0)。
    pub(in crate::win) glow: Channels<u8>,
}

impl Dye {
    /// 標本 `sample` に掛けた色 (1 が全て)。
    ///
    /// # 契約
    /// - 後: 四つの値とも、掛けてから足して 1 で止めた値 @test(sake::guests d3d9alpha::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn(Self, [f32; _]) -> [f32; _])]
    fn on(self, [blue, green, red, alpha]: Channels<f32>) -> Channels<f32> {
        let [tint_blue, tint_green, tint_red, _] = shares(self.tint);
        let [glow_blue, glow_green, glow_red, _] = shares(self.glow);
        let lit = |value: f32, tint: f32, glow: f32| (value * tint + glow).min(1.0);
        [lit(blue, tint_blue, glow_blue), lit(green, tint_green, glow_green), lit(red, tint_red, glow_red), self.opacity(alpha)]
    }

    /// 標本のアルファ `alpha` (1 が全て) から求めるアルファ。
    ///
    /// # 契約
    /// - 後: 掛ける値と足す値のアルファを、掛けてから足して 1 で止めた値 @test(tested_texels_match_the_single_precision_alphas) @test(sake::guests d3d9alpha::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn(Self, f32) -> f32)]
    fn opacity(self, alpha: f32) -> f32 {
        let ([_, _, _, kept], [_, _, _, own]) = (self.tint, self.glow);
        (alpha * share(kept) + share(own)).min(1.0)
    }

    /// 四つ目のバイトを使わないテクセルに掛ける値。
    ///
    /// # 契約
    /// - 後: アルファはどのテクセルでも、255 のテクセルの値 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれも 8 ビット
    #[flux_rs::spec(fn(Self) -> Self)]
    const fn opaque(self) -> Self {
        let ([tint_blue, tint_green, tint_red, kept], [glow_blue, glow_green, glow_red, own]) = (self.tint, self.glow);
        Dye { tint: [tint_blue, tint_green, tint_red, 0], glow: [glow_blue, glow_green, glow_red, kept.saturating_add(own)] }
    }
}

/// 元のアルファ `alpha` (1 が全て) が、アルファの試験の下限 `floor` に足りるか。
///
/// # 契約
/// - 後: 試験が無いか、8 ビットへ丸める前の `alpha` が下限の [`share`] 以上なら真 @test(sake::guests d3d9pal::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (比べるだけ)
#[flux_rs::spec(fn(f32, Option<u8>) -> bool)]
fn enough(alpha: f32, floor: Option<u8>) -> bool {
    floor.is_none_or(|floor| alpha >= share(floor))
}

/// 色 `dye` を掛けたテクセルのアルファが、下限 `floor` の試験に足りるか ([`enough`]) を、テクセルのアルファの値の番号で引く表。
///
/// # 契約
/// - 後: 番号の値をアルファに持つテクセルの [`Dye::on`] のアルファの [`enough`] @test(tested_texels_match_the_single_precision_alphas)
///
/// 篩型で絞らない: 色はどの値でも (掛けて比べるだけ)
#[flux_rs::spec(fn(Dye, u8) -> [bool; _])]
fn passing(dye: Dye, floor: u8) -> [bool; 256] {
    let mut table = [false; 256];
    for (value, drawn) in (0..=u8::MAX).zip(&mut table) {
        *drawn = enough(dye.opacity(share(value)), Some(floor));
    }
    table
}

/// 8 ビットの値の、1 を全てとする単精度の割合。
///
/// # 契約
/// - 後: 255 で割った最も近い単精度の値 @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(u8) -> f32)]
fn share(value: u8) -> f32 {
    f32::from(value) / 255.0
}

/// 四つの値の [`share`]。
///
/// # 契約
/// - 後: 一つずつの [`share`] @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn([u8; _]) -> [f32; _])]
pub(super) fn shares(color: Channels<u8>) -> Channels<f32> {
    color.map(share)
}

/// 色 `source` (1 が全て) を、先の画素 `under` に `blend` で混ぜた四つの値。
///
/// # 契約
/// - 後: 単精度で混ぜて 255 を掛け、最も近い整数 (二つあれば偶数) へ丸めて 0 から 255 で止めた値 @test(sake::guests d3d9shade::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (0 から 255 で止まる)
#[flux_rs::spec(fn([f32; _], Blend, [u8; _]) -> [u8; _])]
fn blended(source: Channels<f32>, blend: Blend, under: Channels<u8>) -> Channels<u8> {
    let [_, _, _, alpha] = source;
    let mut made = [0; 4];
    for ((made, value), below) in made.iter_mut().zip(source).zip(shares(under)) {
        *made = nearest_byte(blend_share(blend, value, alpha, below));
    }
    made
}

/// 元の値 `value` をアルファ `alpha` で先の値 `below` に `blend` で混ぜた値 (どれも 1 が全て)。
///
/// # 契約
/// - 後: 単精度の積と和 @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (掛けて足すだけ)
#[flux_rs::spec(fn(Blend, f32, f32, f32) -> f32)]
fn blend_share(blend: Blend, value: f32, alpha: f32, below: f32) -> f32 {
    match blend {
        Blend::Replace => value,
        Blend::Sum => value + below,
        Blend::Over => value * alpha + below * (1.0 - alpha),
        Blend::Glow => value * alpha + below,
        Blend::Veil => value * (1.0 - alpha) + below * alpha,
    }
}

/// 割合 `share` (1 が全て) の 8 ビットの値。
///
/// # 契約
/// - 後: 255 を掛けて 0 から 255 で止め、最も近い整数 (二つあれば偶数) へ丸めた値 @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (0 から 255 で止まる)
#[flux_rs::spec(fn(f32) -> u8)]
fn nearest_byte(share: f32) -> u8 {
    // 2^23 を足すと小数部が最も近い整数 (半分は偶数) へ丸まり、仮数の下の 8 ビットが答えになる。
    ((share * 255.0).clamp(0.0, 255.0) + 8_388_608.0).to_bits().to_le_bytes()[0]
}

/// 描く先との混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Blend {
    /// 元の色で置き換える。
    Replace,
    /// 元の色と先の色の和 (ONE, ONE)。
    Sum,
    /// 元の色をアルファの割合だけ重ねる (SRCALPHA, INVSRCALPHA)。
    Over,
    /// 元の色のアルファ倍と先の色の和 (SRCALPHA, ONE)。
    Glow,
    /// 先の色を元のアルファの割合だけ残す (INVSRCALPHA, SRCALPHA)。
    Veil,
}

/// 一つの三角形の、画素ごとの色の求め方。三角形の中で変わらない平面を先に求めておく。
#[derive(Debug)]
enum Source<'a> {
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
    ///
    /// 篩型で絞らない: 幅はどの値でも (列の数)
    #[flux_rs::spec(fn(&Shade, &Piece, u16) -> Self)]
    fn of(shade: &'a Shade, triangle: &Piece, width: u16) -> Self {
        match shade {
            Shade::Diffuse => Source::Diffuse(triangle.colors()),
            Shade::Flat(color) => Source::Flat(shares(*color)),
            Shade::Texture { sheet, dye } => {
                let texture = sheet.texture();
                let [across, down] = triangle.coordinates([texture.width, texture.height]);
                let columns = Columns::of(host_range(triangle.columns(i64::from(width))), width, |x| texture.column(across.column(x)?));
                let dye = if texture.alpha { *dye } else { dye.opaque() };
                Source::Texture { texture, dye, across, down, columns }
            }
        }
    }

    /// 行 `y` の画素が、列ごとに一つのテクセルだけを読むなら、その行のテクセル。
    ///
    /// # 契約
    /// - 拒む: テクスチャでないか、座標が斜めに変わるか、隣の行を混ぜるなら `None`
    /// - 後: 列の番号で引くテクセルの行 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行はどの値でも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, u16) -> Option<Line>)]
    fn line(&self, y: u16) -> Option<Line<'_>> {
        match self {
            Source::Texture { texture, dye, down, columns, .. } => Some(Line { texture, dye: *dye, texels: texture.line(down.row(y)?)?, columns }),
            Source::Diffuse(_) | Source::Flat(_) => None,
        }
    }

    /// 画素 (`x`, `y`) の色 (1 が全て)。
    ///
    /// # 契約
    /// - 後: 求め方の画素での色 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素の位置はどの値でも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, u16, u16) -> [f32; _])]
    fn at(&self, x: u16, y: u16) -> Channels<f32> {
        match self {
            Source::Diffuse(planes) => planes.map(|plane| plane.at(x, y)),
            Source::Flat(color) => *color,
            Source::Texture { texture, dye, across, down, .. } => dye.on(texture.sample(across.at(x, y), down.at(x, y))),
        }
    }
}

/// 一つの行の、列ごとに一つのテクセルだけを読む画素の色の元。
#[derive(Clone, Copy, Debug)]
struct Line<'a> {
    /// テクスチャ。
    texture: &'a Texture<'a>,
    /// 掛ける頂点の色。
    dye: Dye,
    /// 読む行の全てのテクセル。
    texels: &'a [Channels<u8>],
    /// 列ごとの、読むテクセルの列。
    columns: &'a Columns,
}

impl Line<'_> {
    /// 列 `x` のテクセルの色。
    ///
    /// # 契約
    /// - 拒む: 隣の列を混ぜる列なら `None`
    /// - 後: [`Texture::sample`] の端数の無い色 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Option<[u8; _]>)]
    fn texel(&self, x: u16) -> Option<Channels<u8>> {
        let (column, _) = *self.columns.from(usize::from(x)).first()?;
        self.texels.get(column?).map(|texel| self.texture.color(*texel))
    }

    /// 面の行の画素 `pixels` (初めは列 `start`) の初めから、隣の列を混ぜない列の続く所までを `blend` で混ぜる。
    /// `drawn` が在れば、アルファの足りないテクセル ([`passing`]) の画素は変えない。
    ///
    /// # 契約
    /// - 後: 進んだ画素の数を返す。進んだ画素は [`whole::row`] か [`whole::tested`] の値 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    /// - 変える: pixels
    ///
    /// 篩型で絞らない: 列はどの値でも (並びの中だけを読み書きする)
    #[flux_rs::spec(fn(&Self, usize, Blend, bool, Option<&[bool; _]>, &mut [[u8; _]]) -> usize)]
    fn paint(&self, start: usize, blend: Blend, alpha: bool, drawn: Option<&[bool; 256]>, pixels: &mut [Channels<u8>]) -> usize {
        let mut done = 0usize;
        while let Some(rest) = pixels.get_mut(done..).filter(|rest| !rest.is_empty()) {
            let reads = self.columns.from(start.saturating_add(done));
            let Some(&(Some(column), run)) = reads.first() else { break };
            let mut picked = [[0; 4]; whole::RUN];
            // 等倍の所はテクセルの並びのまま、他は一つずつ集めて混ぜる。
            let straight = self.texels.get(column..).and_then(|texels| texels.get(..run.min(rest.len()))).filter(|texels| texels.len() >= whole::RUN.min(rest.len()));
            let texels = straight.unwrap_or_else(|| {
                let found = reads.iter().map_while(|(column, _)| self.texels.get((*column)?));
                let mut read = 0usize;
                for (to, texel) in picked.iter_mut().zip(found).take(rest.len()) {
                    *to = *texel;
                    read = read.saturating_add(1);
                }
                picked.get(..read).unwrap_or_default()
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

/// 描く先の画素 (行の詰まった青・緑・赤・X かアルファの並び)。
#[derive(Debug)]
pub(super) struct Canvas<'a> {
    /// 幅。
    pub(super) width: u16,
    /// 高さ。
    pub(super) height: u16,
    /// 四つ目のバイトがアルファか (A8R8G8B8)。
    pub(super) alpha: bool,
    /// 全ての画素。
    pub(super) pixels: &'a mut [Channels<u8>],
}

impl Canvas<'_> {
    /// 矩形 `part` を画素 `color` で塗る。
    ///
    /// # 契約
    /// - 後: 面の中の、矩形の中の画素は `color`、外は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 色はどの値でも (書くだけ)
    #[flux_rs::spec(fn(&mut Self, Rect<u32>, [u8; _]))]
    pub(super) fn fill(&mut self, part: Rect<u32>, color: Channels<u8>) {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲と下限のアルファはどの値でも (面の中だけを描き、比べるだけ)
    #[flux_rs::spec(fn(&mut Self, &Triangle, &Shade, Blend, Option<u8>, Rect<u32>))]
    pub(super) fn paint(&mut self, triangle: &Triangle, shade: &Shade, blend: Blend, floor: Option<u8>, clip: Rect<u32>) {
        for piece in pieces::pieces(triangle) {
            self.cover(&piece, shade, blend, floor, clip);
        }
    }

    /// 切り分けた三角形 `triangle` の、範囲 `clip` の中の画素を色 `shade` で描き、`blend` で混ぜる。
    ///
    /// # 契約
    /// - 前: `floor` が在るのはアルファのある面だけ @caller
    /// - 後: [`Canvas::paint`] の、`triangle` の覆う画素の分 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲と下限のアルファはどの値でも (面の中だけを描き、比べるだけ)
    #[flux_rs::spec(fn(&mut Self, &Piece, &Shade, Blend, Option<u8>, Rect<u32>))]
    fn cover(&mut self, triangle: &Piece, shade: &Shade, blend: Blend, floor: Option<u8>, clip: Rect<u32>) {
        let source = Source::of(shade, triangle, self.width);
        let drawn = match (&source, floor) {
            (Source::Texture { dye, .. }, Some(floor)) => Some(passing(*dye, floor)),
            (Source::Texture { .. } | Source::Diffuse(_) | Source::Flat(_), _) => None,
        };
        let rows = inside(triangle.rows(i64::from(self.height)), clip.top, clip.bottom);
        let stride = host_len(u32::from(self.width));
        let lines = self.pixels.chunks_mut(stride.max(1)).zip(0..self.height);
        for (line, y) in lines.skip(rows.start).take(rows.len()) {
            let span = inside(triangle.span(i64::from(y), i64::from(self.width)), clip.left, clip.right);
            let texels = source.line(y);
            // 端数の無いテクセルだけの初めの所は、まとめて混ぜる。
            let whole = texels.zip(line.get_mut(span.clone())).map_or(0, |(texels, pixels)| texels.paint(span.start, blend, self.alpha, drawn.as_ref(), pixels));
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

impl Triangle {
    /// 範囲 `clip` の中の、覆う画素の数。
    ///
    /// # 契約
    /// - 前: `clip` は面の中なので、右と下は 16 ビットに収まる @caller
    /// - 後: [`Canvas::paint`] が下限のアルファ無しで描く画素の数 @test(sake::guests d3d9query::the_default_host_matches_windows) @test(counted_pixels_are_the_painted_ones)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (重なりだけを数える)
    #[flux_rs::spec(fn(&Self, Rect<u32>) -> u64)]
    pub(in crate::win) fn pixels(&self, clip: Rect<u32>) -> u64 {
        let Rect { left, top, right, bottom } = clip;
        let mut count = 0u64;
        for piece in pieces::pieces(self) {
            let rows = piece.rows(i64::from(bottom));
            for y in rows.start.max(i64::from(top))..rows.end {
                let span = piece.span(y, i64::from(right));
                count = count.saturating_add(span.end.saturating_sub(span.start.max(i64::from(left))).max(0).unsigned_abs());
            }
        }
        count
    }
}

/// 範囲 `range` と、`low` から `high` までの重なりの、並びの番号。
///
/// # 契約
/// - 前: 端は 65535 を超えない @caller
/// - 後: 両方にある番号の範囲。重ならなければ空 @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 端はどの値でも (狭めるだけ)
#[flux_rs::spec(fn(std::ops::Range<i64>, u32, u32) -> std::ops::Range<usize>)]
fn inside(range: std::ops::Range<i64>, low: u32, high: u32) -> std::ops::Range<usize> {
    host_range(range.start.max(i64::from(low))..range.end.min(i64::from(high)))
}

/// 面の中の範囲 `range` を並びの番号にしたもの。
///
/// # 契約
/// - 前: 面の幅と高さは 16 ビットなので、端は 65535 を超えない @caller
/// - 後: 0 より前を除いた同じ範囲。逆さなら空 @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 端はどの値でも (面の中へ切ってある)
#[flux_rs::spec(fn(std::ops::Range<i64>) -> std::ops::Range<usize>)]
fn host_range(range: std::ops::Range<i64>) -> std::ops::Range<usize> {
    let [start, end] = [range.start, range.end].map(|at| {
        let [low, high, ..] = at.clamp(0, 65_535).to_le_bytes();
        usize::from(u16::from_le_bytes([low, high]))
    });
    start..end.max(start)
}

/// 三頂点の位置 `places` (1/[`GRID`] 画素) の間の、`len` 個の画素の中の番号。
///
/// # 契約
/// - 後: 一番小さい位置から一番大きい位置までの画素と、0 から `len` までの重なり @test(neighbours_share_every_pixel_exactly_once)
///
/// 篩型で絞らない: 位置はどの値でも (範囲を狭めるだけ)
#[flux_rs::spec(fn([i64; _], i64) -> std::ops::Range<i64>)]
fn reach(places: [i64; 3], len: i64) -> std::ops::Range<i64> {
    let least = places.iter().copied().min().unwrap_or(0);
    let most = places.iter().copied().max().unwrap_or(0);
    let start = ceil_div(least, GRID).clamp(0, len);
    start..floor_div(most, GRID).saturating_add(1).clamp(start, len)
}

impl Piece {
    /// 縦の位置 `row` の行の、幅 `width` の面の中の覆う画素。
    ///
    /// # 契約
    /// - 後: 中心が三角形の内か、上の辺か左の辺の上にある画素の列の範囲 @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(neighbours_share_every_pixel_exactly_once)
    ///
    /// 篩型で絞らない: 位置は [`crate::win::d3d9`] が 2^24 より小さくしている
    #[flux_rs::spec(fn(&Self, i64, i64) -> std::ops::Range<i64>)]
    fn span(&self, row: i64, width: i64) -> std::ops::Range<i64> {
        let (mut start, mut end) = (0, width);
        let y = row.saturating_mul(GRID);
        let [a, b, c] = self.spots.map(|spot| spot.at);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let ([from_x, from_y], [to_x, to_y]) = (from, to);
            let (run, rise) = (to_x.saturating_sub(from_x), to_y.saturating_sub(from_y));
            let owned = rise < 0 || (rise == 0 && run > 0);
            // 値は x について 1 画素ごとに -rise × GRID だけ変わる。覆うのは値が least 以上の画素。
            let least = i64::from(!owned);
            let need = least.saturating_sub(edge(from, to, [0, y]));
            let step = rise.saturating_neg().saturating_mul(GRID);
            match step.cmp(&0) {
                std::cmp::Ordering::Greater => start = start.max(ceil_div(need, step)),
                std::cmp::Ordering::Less => end = end.min(floor_div(need, step).saturating_add(1)),
                std::cmp::Ordering::Equal if need > 0 => end = 0,
                std::cmp::Ordering::Equal => {}
            }
        }
        start..end.max(start)
    }

    /// 高さ `height` の面の中の、三角形の掛かりうる行。
    ///
    /// # 契約
    /// - 後: 一番上の頂点から一番下の頂点までの行と面の重なり
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を狭めるだけ)
    #[flux_rs::spec(fn(&Self, i64) -> std::ops::Range<i64>)]
    fn rows(&self, height: i64) -> std::ops::Range<i64> {
        reach(self.spots.map(|Spot { at: [_, y], .. }| y), height)
    }

    /// 幅 `width` の面の中の、三角形の掛かりうる列。
    ///
    /// # 契約
    /// - 後: 一番左の頂点から一番右の頂点までの列と面の重なり ([`Triangle::span`] はどの行でもこの中) @test(neighbours_share_every_pixel_exactly_once)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を狭めるだけ)
    #[flux_rs::spec(fn(&Self, i64) -> std::ops::Range<i64>)]
    fn columns(&self, width: i64) -> std::ops::Range<i64> {
        reach(self.spots.map(|Spot { at: [x, _], .. }| x), width)
    }

    /// 値 `values` の平面。
    ///
    /// # 契約
    /// - 後: 頂点の位置の [`Plane::new`] @test(sake::guests d3d9coord::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn(&Self, [f32; _]) -> Plane)]
    fn plane(&self, values: [f32; 3]) -> Plane {
        let [a, b, c] = self.spots.map(|spot| spot.at);
        // 面積の 2 倍は、1/GRID 画素の二乗の数。
        Plane::new(self.spots.map(|spot| spot.place), nearest_f32(edge(a, b, c)) / 65536.0, values)
    }

    /// 頂点の色の平面 (青・緑・赤・アルファ、1 が全て)。
    ///
    /// # 契約
    /// - 後: 四つの値ずつの平面 @test(sake::guests d3d9shade::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn(&Self) -> [Plane; _])]
    fn colors(&self) -> [Plane; 4] {
        let of = |pick: fn(Channels<f32>) -> f32| self.plane(self.spots.map(|spot| pick(spot.color)));
        [of(|[blue, _, _, _]| blue), of(|[_, green, _, _]| green), of(|[_, _, red, _]| red), of(|[_, _, _, alpha]| alpha)]
    }

    /// 大きさ `size` のテクスチャの、テクセルの単位の座標の平面 (横と縦)。
    ///
    /// # 契約
    /// - 後: 頂点の座標に `size` を掛けた値の平面 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (掛けるだけ)
    #[flux_rs::spec(fn(&Self, [u16; _]) -> [Plane; _])]
    fn coordinates(&self, [width, height]: [u16; 2]) -> [Plane; 2] {
        let across = self.spots.map(|Spot { uv: [u, _], .. }| u * f32::from(width));
        let down = self.spots.map(|Spot { uv: [_, v], .. }| v * f32::from(height));
        [self.plane(across), self.plane(down)]
    }
}

mod columns;
mod mesh;
mod pieces;
mod whole;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::pieces::Spot;
    use super::{Blend, Channels, Dye, Piece, blended, enough, passing, shares, whole};

    /// 端数の無いテクセルの整数の計算は、単精度の計算と同じ値。
    #[test]
    fn whole_texels_match_the_single_precision_colors() {
        let every: Vec<u8> = (0..=u8::MAX).collect();
        for blend in [Blend::Replace, Blend::Sum, Blend::Over, Blend::Glow, Blend::Veil] {
            for alpha in every.iter().copied() {
                for (index, value) in every.iter().copied().enumerate().skip(usize::from(alpha % 5)).step_by(5) {
                    // テクスチャのアルファだけ・頂点のアルファだけ・和・積。
                    let (kept, own) = [(u8::MAX, 0), (0, alpha), (u8::MAX, value.rotate_left(5)), (value.rotate_left(3), 0)].get(index % 4).copied().unwrap_or_default();
                    let glow: Channels<u8> = [0, alpha.rotate_left(3), value.reverse_bits(), own];
                    // 三つに二つは色を掛ける。
                    let tint = if index % 3 == 0 { [u8::MAX, u8::MAX, u8::MAX, kept] } else { [value.rotate_left(1), !alpha, u8::MAX, kept] };
                    let dye = Dye { tint, glow };
                    let texel = [value, value, value, alpha];
                    for low in (value % 7..=u8::MAX).step_by(7) {
                        let under = [low, low.reverse_bits(), !low, alpha];
                        let [blue, green, red, _] = blended(dye.on(shares(texel)), blend, under);
                        let mut pixels = [under; 2];
                        whole::row(dye, blend, false, &[texel], &mut pixels);
                        assert_eq!(pixels, [[blue, green, red, 0], under], "{dye:?} {texel:?} {blend:?} {under:?}");
                        // アルファのある面は、先に 8 ビットへ丸めた色を混ぜる。
                        let mut pixels = [under];
                        whole::row(dye, blend, true, &[texel; 2], &mut pixels);
                        assert_eq!(pixels, [whole::layered(blended(dye.on(shares(texel)), Blend::Replace, under), blend, under)], "{dye:?} {texel:?} {blend:?} {under:?}");
                    }
                }
            }
        }
    }

    /// アルファの試験をする並びは、丸める前のアルファの足りる画素だけを、試験の無い並びと同じ値にする。
    #[test]
    fn tested_texels_match_the_single_precision_alphas() {
        let texels: Vec<Channels<u8>> = (0..=u8::MAX).map(|value| [value, value.reverse_bits(), !value, value.rotate_left(5)]).collect();
        let under = [7, 90, 200, 33];
        for seed in 0..=u8::MAX {
            let mixed = [seed, seed.rotate_left(3), !seed, seed.reverse_bits()];
            let [blue, green, red, _] = mixed;
            for (tint, glow) in [(mixed, [0; 4]), ([u8::MAX; 4], [seed, 9, 0, 0]), ([blue, green, red, 0], [blue, green, red, seed]), ([u8::MAX; 4], mixed)] {
                let dye = Dye { tint, glow };
                let floor = seed.rotate_left(1);
                let mut all = vec![under; texels.len()];
                let mut tested = all.clone();
                whole::row(dye, Blend::Over, true, &texels, &mut all);
                whole::tested(dye, Blend::Over, true, &passing(dye, floor), &texels, &mut tested);
                for ((texel, made), all) in texels.iter().zip(tested).zip(all) {
                    let [_, _, _, own] = dye.on(shares(*texel));
                    assert_eq!(made, if enough(own, Some(floor)) { all } else { under }, "{dye:?} {floor} {texel:?}");
                }
            }
        }
    }

    /// アルファのある面の混ぜは、正確な値との差が 1 より小さい。
    #[test]
    fn layered_values_stay_next_to_the_exact_ones() {
        for alpha in 0..=u8::MAX {
            for source in (alpha % 3..=u8::MAX).step_by(3) {
                for under in (source % 5..=u8::MAX).step_by(5) {
                    let [value, below, share] = [source, under, alpha].map(u32::from);
                    let over = value * share + below * (255 - share);
                    assert!((u32::from(whole::layer(source, under, alpha, true)) * 255).abs_diff(over) < 255, "{source} {under} {alpha}");
                    let glow = (value * share + below * 255).min(255 * 255);
                    assert!((u32::from(whole::layer(source, under, alpha, false)) * 255).abs_diff(glow) < 255, "{source} {under} {alpha}");
                }
            }
        }
    }

    /// 位置 (`x`, `y`) (1/256 画素) の頂点。
    fn spot((x, y): (i64, i64)) -> Spot {
        Spot { at: [x, y], place: [0.0; 2], color: [0.0; 4], uv: [0.0; 2] }
    }

    /// 四角形を二通りの対角線で分けた三角形の組は、どちらも同じ画素を一度ずつ覆う。
    #[test]
    fn neighbours_share_every_pixel_exactly_once() {
        let places = [-300i64, -128, 0, 77, 128, 256, 640, 1000, 1280];
        let mut covered = 0usize;
        for (index, left) in places.iter().enumerate() {
            for right in places.iter().skip(index + 1) {
                for lean in [-200i64, 0, 131, 256] {
                    let quad = [(*left, 64), (*right + lean, 64 - lean), (*right, 1100), (*left - lean, 900)].map(spot);
                    let [a, b, c, d] = quad;
                    let count = |pair: [[Spot; 3]; 2], x: i64, y: i64| {
                        pair.iter().filter_map(|[a, b, c]| Piece::new(*a, *b, *c)).filter(|triangle| triangle.rows(6).contains(&y) && triangle.span(y, 6).contains(&x)).count()
                    };
                    // 行の覆う画素は、三角形の列の中にある。
                    for triangle in [[a, b, c], [a, c, d], [a, b, d], [b, c, d]].into_iter().filter_map(|[a, b, c]| Piece::new(a, b, c)) {
                        let columns = triangle.columns(6);
                        assert!((0..6).all(|y| triangle.span(y, 6).all(|x| columns.contains(&x))), "{triangle:?}");
                    }
                    for y in 0..6 {
                        for x in 0..6 {
                            let (one, other) = (count([[a, b, c], [a, c, d]], x, y), count([[a, b, d], [b, c, d]], x, y));
                            assert!(one <= 1, "({x}, {y}) を二度描く");
                            assert_eq!(one, other, "({x}, {y})");
                            covered += one;
                        }
                    }
                }
            }
        }
        assert!(covered > 100);
    }
}
