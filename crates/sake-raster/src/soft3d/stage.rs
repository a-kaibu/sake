//! テクスチャの標本と、段 0 の色とアルファの演算。

use crate::division::floor_div;
use crate::pixels::Widen;
use crate::surface::plane::{Format, Plane};

/// 演算の引数 (D3DTA)。段 0 では CURRENT は DIFFUSE に等しい。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 頂点の色。
    Diffuse,
    /// テクセル。
    Texture,
}

impl Arg {
    /// 番号 `code` の引数。2 (TEXTURE) の外は拡散色。
    #[must_use]
    pub const fn of(code: u32) -> Self {
        if code == 2 { Arg::Texture } else { Arg::Diffuse }
    }

    const fn pick<T: Copy>(self, diffuse: T, texel: T) -> T {
        match self {
            Arg::Diffuse => diffuse,
            Arg::Texture => texel,
        }
    }
}

/// 色の演算 (D3DTOP)。実機: d3d7tss.golden。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorOp {
    /// 拡散色のまま。
    Disable,
    /// 第一の引数。
    First,
    /// 第二の引数。
    Second,
    /// (a×b)>>8。
    Modulate,
    /// (a×b)>>8 の二倍 (飽和)。
    Modulate2x,
    /// 飽和の和。
    Add,
}

impl ColorOp {
    /// 番号 `code` の色の演算。ほかの番号は MODULATE。
    #[must_use]
    pub const fn of(code: u32) -> Self {
        match code {
            1 => ColorOp::Disable,
            2 => ColorOp::First,
            3 => ColorOp::Second,
            5 => ColorOp::Modulate2x,
            7 => ColorOp::Add,
            _ => ColorOp::Modulate,
        }
    }
}

/// アルファの演算 (D3DTOP)。実機: d3d7tex32.golden。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphaOp {
    /// 拡散色のアルファ。
    Disable,
    /// 第一の引数。
    First,
    /// 第二の引数。
    Second,
    /// (ta×da)>>8。
    Modulate,
}

impl AlphaOp {
    /// 番号 `code` のアルファの演算。ほかの番号は SELECTARG1。
    #[must_use]
    pub const fn of(code: u32) -> Self {
        match code {
            1 => AlphaOp::Disable,
            3 => AlphaOp::Second,
            4 => AlphaOp::Modulate,
            _ => AlphaOp::First,
        }
    }
}

/// テクスチャの座標の範囲の外の扱い (D3DTADDRESS)。実機: d3d7tss.golden。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// 小数部だけを使う。
    Wrap,
    /// 周期 2 の三角波。
    Mirror,
    /// 0 から 1 に止める。
    Clamp,
}

impl Address {
    /// 番号 `code` の扱い。ほかの番号は WRAP。
    #[must_use]
    pub const fn of(code: u32) -> Self {
        match code {
            2 => Address::Mirror,
            3 => Address::Clamp,
            _ => Address::Wrap,
        }
    }
}

/// テクスチャの面の見え — 画素のバイトと配置と形式、段 0 の演算。
pub struct Texture<'a> {
    /// 画素のバイト。
    pub bytes: &'a [u8],
    /// 面の並び。
    pub plane: Plane,
    /// 画素の形式。
    pub format: Format,
    /// 色の演算と二つの引数。
    pub color: (ColorOp, Arg, Arg),
    /// アルファの演算と二つの引数。
    pub alpha: (AlphaOp, Arg, Arg),
    /// U と V の範囲の外の扱い。
    pub address: (Address, Address),
    /// 拡大で線形に補間するか。
    pub linear: bool,
    /// カラーキー。生のテクセルがこの値と一致すれば画素を描かない (実機: d3d7ckey.golden)。線形フィルタのタップでは未測定。
    pub key: Option<u32>,
}

/// 面の形式の生の値を 8 ビットのチャンネルへ広げる。565 は桁を左に詰めるだけ
/// (下の桁は埋めない — 実機: d3d7tex.golden で白い頂点色との変調が最下位ビットを落とす)。
pub(super) fn expand(format: Format, raw: u32) -> Option<[u32; 4]> {
    let [r, g, b] = format.masks()?.unpack(raw, Widen::Zero);
    let alpha = match format {
        // 16 ビットと 24 ビットにアルファは無い — 不透明 (255)
        Format::Rgb555 | Format::Rgb565 | Format::Rgb24 => 255,
        Format::Rgb32 | Format::Argb32 => raw >> 24,
        Format::Argb1555 | Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => return None,
    };
    Some([u32::from(r), u32::from(g), u32::from(b), alpha])
}

/// uv をアドレッシングの規則で写す (2^32 の固定小数点のまま)。
///
/// 実機: d3d7tss.golden — 既定は WRAP、負の uv も切り上げ方向へ巻く。
fn address_uv(mode: Address, u: i128) -> i128 {
    const ONE: i128 = 1i128 << 32;
    match mode {
        Address::Mirror => {
            // MIRROR: 周期 2 の三角波 — 負は正に写ってから反射する
            let t = u.rem_euclid(ONE.checked_mul(2).unwrap_or(ONE));
            if t >= ONE { ONE.checked_mul(2).unwrap_or(ONE).saturating_sub(t) } else { t }
        }
        Address::Clamp => u.clamp(0, ONE),
        // 小数部だけ残す — rem_euclid で負も 0 以上に
        Address::Wrap => u.rem_euclid(ONE),
    }
}

/// テクセルをひとつ読む。
fn texel_at(texture: &Texture<'_>, x: u32, y: u32) -> Option<[u32; 4]> {
    let raw = texture.plane.get(texture.bytes, x, y)?;
    expand(texture.format, raw)
}

/// テクスチャを座標 (2^36 を 1 とする) で標本化する。テクセルの番号は座標×幅の切り捨て (実機: d3d7tex.golden — 中心への最近ではなく切り捨て)。
pub(super) fn sample(texture: &Texture<'_>, [u, v]: [i64; 2]) -> Option<[u32; 4]> {
    let u = address_uv(texture.address.0, i128::from(u >> 4));
    let vv = address_uv(texture.address.1, i128::from(v >> 4));
    let wide = i128::from(texture.plane.width());
    let high = i128::from(texture.plane.height());
    if !texture.linear {
        let tx = u.checked_mul(wide)?.checked_shr(32)?.clamp(0, wide.saturating_sub(1));
        let ty = vv.checked_mul(high)?.checked_shr(32)?.clamp(0, high.saturating_sub(1));
        let (x, y) = (u32::try_from(tx).ok()?, u32::try_from(ty).ok()?);
        let raw = texture.plane.get(texture.bytes, x, y)?;
        // 実機: キーにちょうど合うテクセルは画素を灯さない (d3d7ckey.golden の keyon —
        // None は画素を描かない意味にそのままなる)
        if texture.key == Some(raw) {
            return None;
        }
        return expand(texture.format, raw);
    }
    // 線形: テクセルの中心は (i+0.5)/幅 — 間の位置で隣と混ぜる (実機: d3d7tss.golden の
    // filter-lin-half — 真ん中では半々)。端のテクセルの番号は端に止める。精密な丸めは未測定。
    const HALF: i128 = 1i128 << 31;
    let su = u.checked_mul(wide)?.checked_sub(HALF)?;
    let sv = vv.checked_mul(high)?.checked_sub(HALF)?;
    let tap = |s: i128, len: i128| -> Option<(i128, i128, i128)> {
        // 床への除法 (負も手前へ) — 分数は 0 以上 1 未満
        let base = floor_div(s, ONE_DIV);
        let frac = s.checked_rem_euclid(ONE_DIV)?;
        let last = len.saturating_sub(1);
        let t0 = base.clamp(0, last);
        let t1 = base.checked_add(1)?.clamp(0, last);
        Some((t0, t1, frac))
    };
    const ONE_DIV: i128 = 1i128 << 32;
    let (xu, x1, fu) = tap(su, wide)?;
    let (yv, y1, fv) = tap(sv, high)?;
    let mut acc = [0u32; 4];
    let mut total = 0i128;
    for (tx, wx) in [(xu, ONE_DIV.checked_sub(fu)?), (x1, fu)] {
        for (ty, wy) in [(yv, ONE_DIV.checked_sub(fv)?), (y1, fv)] {
            let w = wx.checked_mul(wy)?.checked_shr(32)?;
            if w == 0 {
                continue;
            }
            let (x, y) = (u32::try_from(tx).ok()?, u32::try_from(ty).ok()?);
            for (channel, part) in texel_at(texture, x, y)?.into_iter().zip(&mut acc) {
                *part = part.checked_add(u32::try_from(w.checked_mul(i128::from(channel))?.checked_shr(32)?).ok()?)?;
            }
            total = total.checked_add(w)?;
        }
    }
    if total == 0 {
        return None;
    }
    Some(acc)
}

/// 拡散色とテクセルから、画素の色 [R, G, B]。
pub(super) fn combine(texture: &Texture<'_>, diffuse: [u32; 3], texel: [u32; 3]) -> [u32; 3] {
    let (op, first, second) = texture.color;
    let both = |mix: fn(u32, u32) -> u32| {
        let ([r0, g0, b0], [r1, g1, b1]) = (diffuse, texel);
        [mix(r0, r1), mix(g0, g1), mix(b0, b1)]
    };
    match op {
        ColorOp::Disable => diffuse,
        ColorOp::First => first.pick(diffuse, texel),
        ColorOp::Second => second.pick(diffuse, texel),
        ColorOp::Modulate => both(|a, b| a.saturating_mul(b) >> 8),
        ColorOp::Modulate2x => both(|a, b| (a.saturating_mul(b) >> 8).saturating_mul(2).min(255)),
        ColorOp::Add => both(|a, b| a.saturating_add(b).min(255)),
    }
}

/// 拡散色のアルファとテクスチャのアルファから、画素のアルファ。
pub(super) const fn alpha_out(texture: &Texture<'_>, diffuse: u32, texel: u32) -> u32 {
    let (op, first, second) = texture.alpha;
    match op {
        AlphaOp::Disable => diffuse,
        AlphaOp::First => first.pick(diffuse, texel),
        AlphaOp::Second => second.pick(diffuse, texel),
        AlphaOp::Modulate => texel.saturating_mul(diffuse) >> 8,
    }
}
