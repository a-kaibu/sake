//! テクスチャの標本: 座標の外の扱い、点と線形の混ぜ。細長い足跡の混ぜは [`super::aniso`]。
//!
//! 節: D3D9.TEX.ADDRESS、D3D9.TEX.POINT (座標を 1/64 テクセルへ丸めてから切り捨てる)、D3D9.TEX.LINEAR (0.5 を引いた座標の端数を 1/32 へ切り捨てた
//! 重み。8 ビットの形式の和は 255 分の一へ切り捨てる)、D3D9.TEX.MAGONLY (段が一つのテクスチャは縮めても MAGFILTER で読む)、
//! D3D9.TEX.FILTEROTHER。

use super::aniso::{Footprint, spread};
use super::color::{Rgba, share};
use super::format::Format;
use crate::guest::host_len;
use crate::win::single::floor_i32;

/// 線形の混ぜの、1 テクセルの分け方。
const STEPS: i32 = 32;
/// 線形の混ぜの、四つの重みの和。
pub(super) const WHOLE: u32 = 1024;

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Address {
    /// 繰り返す。
    Wrap,
    /// 裏返して繰り返す。
    Mirror,
    /// 端のテクセルで止める。
    Clamp,
    /// 縁の色を読む。
    Border,
    /// 一度だけ裏返して、端で止める。
    MirrorOnce,
}

impl Address {
    /// 番号 `code` (D3DTEXTUREADDRESS) の扱い。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None` (x86 の実行系は描くと落ちる: D3D9.TEX.ADDRESSX86)
    /// - 後: 番号の扱い @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Address::Wrap,
            2 => Address::Mirror,
            3 => Address::Clamp,
            4 => Address::Border,
            5 => Address::MirrorOnce,
            _ => return None,
        })
    }

    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 拒む: 縁の色を読む番号なら `None`
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_addresses)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(Self, i32, i32) -> Option<i32>)]
    pub(super) fn index(self, index: i32, len: i32) -> Option<i32> {
        if (0..len).contains(&index) {
            return Some(index);
        }
        let last = len.saturating_sub(1).max(0);
        // 裏返しは -1 を 0 に、-2 を 1 に写す。
        let folded = if index < 0 { !index } else { index };
        Some(match self {
            Address::Wrap => index.checked_rem_euclid(len).unwrap_or(0),
            Address::Mirror => {
                let at = folded.checked_rem_euclid(len.saturating_mul(2)).unwrap_or(0);
                if at < len { at } else { last.saturating_sub(at.saturating_sub(len)) }
            }
            Address::Clamp => index.clamp(0, last),
            Address::Border => return None,
            Address::MirrorOnce => folded.min(last),
        })
    }
}

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
    /// 足跡の長い方に並べた線形の標本の平均。中は D3DTSS_MAXANISOTROPY。
    Anisotropic(u32),
}

impl Filter {
    /// Direct3D 8 の D3DTSS_MAGFILTER `mag` と D3DTSS_MINFILTER `min` の、段が一つのテクスチャの取り方。
    ///
    /// # 契約
    /// - 後: `min` が異方性なら異方性、点と線形でなければ点。残りは `mag` で決まり、点・線形・異方性でなければ点 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(u32, u32, u32) -> Self)]
    pub(in crate::win) const fn eight(mag: u32, min: u32, most: u32) -> Self {
        match (mag, min) {
            (_, 3) | (3, 1 | 2) => Filter::Anisotropic(most),
            (2, 1 | 2) => Filter::Linear,
            _ => Filter::Point,
        }
    }
}

/// 標本するテクスチャの段。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) struct Texture<'a> {
    /// 幅。
    pub(in crate::win) width: u16,
    /// 高さ。
    pub(in crate::win) height: u16,
    /// 一行 (塊の形式では塊の一行) のバイト数。
    pub(in crate::win) pitch: usize,
    /// 形式。
    pub(in crate::win) format: Format,
    /// 上の行からの画素。
    pub(in crate::win) texels: &'a [u8],
    /// 今のパレット (赤・緑・青・アルファ)。
    pub(in crate::win) palette: &'a [[u8; 4]],
    /// 横と縦の外の扱い。
    pub(in crate::win) address: [Address; 2],
    /// 縁の色 (D3DCOLOR)。
    pub(in crate::win) border: u32,
    /// 標本の取り方。
    pub(in crate::win) filter: Filter,
}

/// 線形の混ぜの重みの和。
#[derive(Clone, Copy, Debug)]
pub(super) enum Weighted {
    /// 8 ビットの形式: 255 が全ての値の [`WHOLE`] 倍。
    Whole(Rgba<u32>),
    /// 他の形式: 割合。
    Real(Rgba),
}

/// 線形の標本の座標 `at` (テクセルの単位) の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
///
/// # 契約
/// - 後: 0.5 を引いて切り捨てた番号と、その端数を 1/[`STEPS`] へ切り捨てた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f64) -> (i32, i32))]
fn step(at: f64) -> (i32, i32) {
    if crate::k(34) { let a = at as f32 - 0.5; let w = a.floor(); return (w as i32, ((a - w) * STEPS as f32) as i32); }
    if crate::k(35) { let a = (at * f64::from(STEPS)).round() as i32 - STEPS / 2; return (a.div_euclid(STEPS), a.rem_euclid(STEPS)); }
    let at = at - 0.5;
    let whole = at.floor();
    (floor_i32(whole), floor_i32((at - whole) * f64::from(STEPS)))
}

impl Texture<'_> {
    /// 番号 (`column`, `row`) の、テクスチャの中のテクセルのバイトと、塊の中の番号。
    ///
    /// # 契約
    /// - 拒む: 縁の色を読む番号か、画素のバイトが足りなければ `None`
    /// - 後: 外の番号は [`Address::index`] で内へ写したテクセル @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, i32, i32) -> Option<(&[u8], u32)>)]
    fn raw(&self, column: i32, row: i32) -> Option<(&[u8], u32)> {
        let [across, down] = self.address;
        let column = host_len(across.index(column, i32::from(self.width))?.unsigned_abs());
        let row = host_len(down.index(row, i32::from(self.height))?.unsigned_abs());
        let (side, bytes) = (self.format.side(), self.format.bytes());
        let (left, x) = (column.checked_div(side)?, column.checked_rem(side)?);
        let (top, y) = (row.checked_div(side)?, row.checked_rem(side)?);
        let start = top.checked_mul(self.pitch)?.checked_add(left.checked_mul(bytes)?)?;
        let at = u32::try_from(y.checked_mul(side)?.checked_add(x)?).ok()?;
        Some((self.texels.get(start..start.checked_add(bytes)?)?, at))
    }

    /// 番号 (`column`, `row`) のテクセルの、8 ビットの値。
    ///
    /// # 契約
    /// - 前: [`Format::is_whole`] の形式 @caller
    /// - 後: 縁の外なら縁の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, i32, i32) -> [u8; _])]
    fn whole(&self, column: i32, row: i32) -> Rgba<u8> {
        self.raw(column, row).map_or_else(|| super::color::bytes(self.border), |(raw, _)| self.format.whole(raw, self.palette))
    }

    /// 番号 (`column`, `row`) のテクセルの割合。
    ///
    /// # 契約
    /// - 後: 縁の外なら縁の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, i32, i32) -> [f32; _])]
    fn real(&self, column: i32, row: i32) -> Rgba {
        self.raw(column, row).map_or_else(|| super::color::color(self.border), |(raw, at)| self.format.real(raw, at, self.palette))
    }

    /// テクセルの単位の座標 (`x`, `y`) の、隣り合う四つのテクセルの重みの和。
    ///
    /// # 契約
    /// - 後: 重みを掛けて足した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, f64, f64) -> Weighted)]
    pub(super) fn weighted(&self, x: f64, y: f64) -> Weighted {
        let ((left, far), (top, below)) = (step(x), step(y));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        let [near, far, above, below] = [STEPS.saturating_sub(far), far, STEPS.saturating_sub(below), below].map(i32::unsigned_abs);
        let parts = [
            (left, top, near.saturating_mul(above)),
            (right, top, far.saturating_mul(above)),
            (left, bottom, near.saturating_mul(below)),
            (right, bottom, far.saturating_mul(below)),
        ];
        if self.format.is_whole() && !(crate::k(133) && (self.address.contains(&Address::Border) || !(self.format.mixes_whole() || self.format.is_indexed()))) {
            let mut sums = [0u32; 4];
            for (column, row, weight) in parts {
                if weight != 0 {
                    for (sum, value) in sums.iter_mut().zip(self.whole(column, row)) {
                        *sum = sum.saturating_add(weight.saturating_mul(u32::from(value)));
                    }
                }
            }
            return Weighted::Whole(sums);
        }
        if crate::k(134) && self.format.side() == 4 && !self.address.contains(&Address::Border) {
            let mut sums = [0u32; 4];
            for (column, row, weight) in parts {
                if weight != 0 {
                    for (sum, value) in sums.iter_mut().zip(self.real(column, row)) {
                        *sum = sum.saturating_add(weight.saturating_mul((value * 255.0).round_ties_even() as u32));
                    }
                }
            }
            return Weighted::Whole(sums);
        }
        if let Some(m) = (140..152).find(|m| crate::k(*m)) {
            let t = [far, below].map(|w| small(w) / STEPS as f32);
            let [a, b, c, d] = parts.map(|(x, y, _)| self.real(x, y));
            let l = |a: f32, b: f32, t: f32| match (m - 140) % 4 { 0 => a + (b - a) * t, 1 => a * (1.0 - t) + b * t, 2 => (b - a).mul_add(t, a), _ => b * t + a * (1.0 - t) };
            let mut out = [0.0; 4];
            for i in 0..4 { out[i] = if m < 144 { l(l(a[i], b[i], t[0]), l(c[i], d[i], t[0]), t[1]) } else if m < 148 { l(l(a[i], c[i], t[1]), l(b[i], d[i], t[1]), t[0]) } else {
                let w = parts.map(|(_, _, w)| small(w) / small(WHOLE));
                match m { 148 => (a[i] * w[0] + b[i] * w[1]) + (c[i] * w[2] + d[i] * w[3]), 149 => (a[i] * w[0] + c[i] * w[2]) + (b[i] * w[1] + d[i] * w[3]), 150 => d[i] * w[3] + (c[i] * w[2] + (b[i] * w[1] + a[i] * w[0])), _ => ((d[i] * w[3] + c[i] * w[2]) + b[i] * w[1]) + a[i] * w[0] } } }
            return Weighted::Real(out);
        }
        let mut sums = [0.0; 4];
        for (column, row, weight) in parts {
            let weight = small(weight) / small(WHOLE);
            for (sum, value) in sums.iter_mut().zip(self.real(column, row)) {
                *sum += value * weight;
            }
        }
        Weighted::Real(sums)
    }

    /// 座標 (`u`, `v`) (1 が幅と高さ) の標本。`footprint` は画素の足跡。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, [f64; _], F) -> [f32; _])]
    pub(super) fn sample<F: Fn() -> Footprint>(&self, [u, v]: [f64; 2], footprint: F) -> Rgba {
        let [u, v] = [u, v].map(|a| if crate::k(31) { a + 1e-7 } else if crate::k(32) { a - 1e-7 } else if crate::k(33) { f64::from(a as f32) } else if crate::k(36) { a + 1e-5 } else if crate::k(37) { a - 1e-5 } else { a });
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        match self.filter {
            Filter::Point => {
                let nearest = |at: f64| floor_i32((at * 64.0).round() / 64.0);
                let (column, row) = (nearest(u * width), nearest(v * height));
                if self.format.is_whole() { self.whole(column, row).map(share) } else { self.real(column, row) }
            }
            Filter::Linear => match self.weighted(u * width, v * height) {
                Weighted::Whole(sums) => {
                    let [a, b] = footprint().squares(f32::from(self.width), f32::from(self.height));
                    if crate::k(1000) { eprintln!("L {a} {b} {:?} at {:.4} {:.4}", sums.map(|s| s as f32 / WHOLE as f32), u*width*256.0, v*height*256.0); }
                    let add = if crate::k(130) && a.max(b) > 1.0 { WHOLE / 2 } else if crate::k(131) && a.max(b) > 1.0 { WHOLE - 1 } else if crate::k(132) { WHOLE / 2 } else { 0 };
                    if crate::k(160) && !crate::plain() { return sums.map(|sum| sum as f32 / WHOLE as f32 / 255.0) }
                    sums.map(|sum| small((sum + add).checked_div(WHOLE).unwrap_or(0)) / 255.0)
                }
                Weighted::Real(sums) => { if crate::k(1000) { eprintln!("R {:?} at {:.6} {:.6}", sums.map(|s| s * 255.0), u * width * 256.0, v * height * 256.0); } sums }
            },
            Filter::Anisotropic(most) => match spread(self, [u, v], footprint(), most) {
                Some(color) => color,
                None => Texture { filter: Filter::Linear, ..*self }.sample([u, v], footprint),
            },
        }
    }
}

/// 16 ビットに収まる整数の単精度の値。
///
/// # 契約
/// - 前: 65535 以下 @caller
/// - 後: 同じ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は重みと 8 ビットの値だけ
#[flux_rs::spec(fn(u32) -> f32)]
pub(super) fn small(value: u32) -> f32 {
    let [low, high, ..] = value.to_le_bytes();
    f32::from(u16::from_le_bytes([low, high]))
}
