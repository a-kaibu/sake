//! 三角形の走査変換 — IDirect3DDevice7::DrawPrimitive のラスタライザ。
//!
//! 画素の中心で標本を取り、中心が三角形の中か境界の上なら灯す (実機: d3d7tri.golden)。
//! 色の内挿は辺の関数の比を WEIGHT_BITS の固定小数点へ量子化した重みで混ぜる
//! (実機の固定小数点の振る舞い — 全画素で一致)。
use crate::win::division::{ceil_div, floor_div};

use super::blit::{Format, Plane};
use crate::win::pixels::{Masks, Widen};
use super::desc::{Layout, Tlvertex};

/// 座標の固定小数点: 値 × 2^32 を i128 で。f32 の座標は仮数 24 ビットなので正確に入る。
const SHIFT: u32 = 32;

/// f32 のビットから固定小数点 (値 × 2^32) へ。仮数の切り捨てが要るほど小さい値は丸める (実用の座標では起きない)。
///
/// # 契約
/// - 拒む: 失敗しない (NaN・無限なら `None`)
/// - 後: 値 × 2^32
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<i128>)]
pub(super) fn fixed(bits: u32) -> Option<i128> {
    let sign = bits >> 31;
    let exp = (bits >> 23) & 0xff;
    let frac = bits & 0x7f_ffff;
    if exp == 0xff {
        return None;
    }
    if exp == 0 && frac == 0 {
        return Some(0);
    }
    let (mantissa, base) = if exp == 0 { (i128::from(frac), -149i32) } else { (i128::from((1u32 << 23) | frac), i32::try_from(exp).ok()?.checked_sub(150)?) };
    let shift = base.checked_add(i32::try_from(SHIFT).ok()?)?;
    let magnitude = if shift >= 0 {
        mantissa.checked_shl(u32::try_from(shift).ok()?)?
    } else {
        let drop = u32::try_from(shift.checked_neg()?).ok()?;
        // 桁落ちする分は切り捨てる (座標の絶対値が十分大きければ正確)
        mantissa.checked_shr(drop)?
    };
    Some(if sign == 0 { magnitude } else { magnitude.checked_neg()? })
}

/// D3DFVF_TLVERTEX の頂点ひとつ (32 バイト): sx sy sz rhw color specular tu tv。
/// z・rhw・specular・uv は今のところ読まない (z の面は付かず、テクスチャも無い)。
#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub x: i128,
    pub y: i128,
    pub z: i128,
    /// z の単精度のビット (フォグの係数を頂点ごとに計算するため)。
    pub zbits: u32,
    pub color: u32,
    /// 頂点フォグの係数 (specular の alpha。0 が霧いっぱい、255 が素通し)。
    pub fog: u32,
    pub tu: i128,
    pub tv: i128,
}

/// 頂点の 32 バイトから読む。
///
/// # 契約
/// - 拒む: 失敗しない (32 バイトに足りないか NaN・無限の座標なら `None`)
/// - 後: 固定小数点の座標と色
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vertex>)]
pub(super) fn vertex(bytes: &[u8]) -> Option<Vertex> {
    let raw = Tlvertex::read(bytes).ok()?;
    Some(Vertex { x: fixed(raw.sx)?, y: fixed(raw.sy)?, z: fixed(raw.sz).unwrap_or(0), zbits: raw.sz, color: raw.color, fog: raw.specular.checked_shr(24).unwrap_or(0) & 0xff, tu: fixed(raw.tu)?, tv: fixed(raw.tv)? })
}

/// 辺の関数: 頂点 a・b の結ぶ線と点 (px, py) の、符号付きの面積の二倍 (値 × 2^64)。
///
/// # 契約
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: (ax-px)(by-py) - (bx-px)(ay-py)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[Vertex; 3], usize, usize, i128, i128) -> Option<i128>)]
fn edge(v: &[Vertex; 3], a: usize, b: usize, px: i128, py: i128) -> Option<i128> {
    let (va, vb) = (v.get(a)?, v.get(b)?);
    let first = va.x.checked_sub(px)?.checked_mul(vb.y.checked_sub(py)?)?;
    let second = vb.x.checked_sub(px)?.checked_mul(va.y.checked_sub(py)?)?;
    first.checked_sub(second)
}

/// 正の rational n/d を半分は下へ丸める (実機: d3d7tri.golden — 10.5 は 10、15.5 は 15)。
///
/// # 契約
/// - 前: n >= 0, d > 0
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: n/d の四捨五入 (ちょうど半分なら小さい方)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i128, i128) -> Option<u32>)]
fn round_half_down(n: i128, d: i128) -> Option<u32> {
    let twice = n.checked_mul(2)?.checked_add(d)?.checked_sub(1)?;
    u32::try_from(twice.checked_div(d.checked_mul(2)?)?).ok()
}

/// 正の rational n/d を半分は上へ丸める (重みの量子化 — 実機: d3d7tri.golden の gouraud)。
///
/// # 契約
/// - 前: n >= 0, d > 0
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: n/d の四捨五入 (ちょうど半分なら大きい方)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> Option<i128>)]
fn round_half_up(n: i128, d: i128) -> Option<i128> {
    let twice = n.checked_mul(2)?.checked_add(d)?;
    twice.checked_div(d.checked_mul(2)?)
}

/// 色の内挿の重みの桁数。実機の固定小数点を真似る — 重みは辺の関数の比をこの桁へ
/// 半分は上で丸めてから混ぜる。奇数であることが要る (d3d7tri.golden の gouraud: 重み 5/6 は
/// 切り上がって緑が 52 ではなく 53 に入る)。この桁数では測定の全 28 画素に一致する。
const WEIGHT_BITS: u32 = 15;

/// 画素での重み — 辺の関数の比を WEIGHT_BITS の固定小数点へ半分は上で量子化したもの。
///
/// # 契約
/// - 前: edges は点での辺の関数 3 つ、area は三角形の面積
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: 正にそろえた重み 3 つ (2^WEIGHT_BITS で 1)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (重みを計算するだけ)
#[flux_rs::spec(fn([i128; 3], i128) -> Option<[i128; 3]>)]
fn weights_of(edges: [i128; 3], area: i128) -> Option<[i128; 3]> {
    // edge と area は同じ 2^64 のスケールなので比は無次元。中か境界では符号はそろっている — 正に直す
    let mut weights: [i128; 3] = [0; 3];
    for (slot, e) in weights.iter_mut().zip(edges.iter()) {
        let (num, den) = if area < 0 { (e.checked_neg()?, area.checked_neg()?) } else { (*e, area) };
        *slot = round_half_up(num.checked_shl(WEIGHT_BITS)?, den)?;
    }
    Some(weights)
}

/// 3 頂点の色を画素で内挿し、面の形式の生の値にする。重みは辺の関数の比を WEIGHT_BITS の
/// 固定小数点へ半分は上で量子化し、8 ビットの桁を混ぜて幅へ半分は下で丸める
/// (実機: d3d7tri.golden の gouraud — 全 28 画素で一致)。
///
/// # 契約
/// - 前: edges は点での辺の関数 3 つ、area は三角形の面積。両方とも同じ符号にそろっている
/// - 拒む: 失敗しない (対応しない形式か溢れれば `None`)
/// - 後: 形式に収まる生の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, &[Vertex; 3], [i128; 3], i128) -> Option<u32>)]
fn shade(format: Format, v: &[Vertex; 3], edges: [i128; 3], area: i128) -> Option<u32> {
    let weights = weights_of(edges, area)?;
    let mut parts: [(i128, u32); 3] = [(0, 0); 3];
    for (slot, vert) in parts.iter_mut().zip(v.iter()) {
        slot.1 = vert.color;
    }
    for (slot, w) in parts.iter_mut().zip(weights.iter()) {
        slot.0 = *w;
    }
    blend(format, &parts)
}

/// 重みと色の対から画素の生の値を混ぜる。重みは WEIGHT_BITS の固定小数点 (2^WEIGHT_BITS で 1)。
/// 8 ビットの桁を重みで混ぜて、形式の幅へ半分は下で丸める (実機: d3d7tri.golden の gouraud)。
///
/// # 契約
/// - 前: 重みは 0 以上
/// - 拒む: 失敗しない (対応しない形式か溢れれば `None`)
/// - 後: 形式に収まる生の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, &[(i128, u32)]) -> Option<u32>)]
fn blend(format: Format, parts: &[(i128, u32)]) -> Option<u32> {
    let mix = |shift: u32, max: i128| {
        let numerator = mixed_numerator(parts, shift)?;
        // 混ぜた値は 8 ビット × 2^WEIGHT_BITS のスケール — 幅へ: numerator×max/(255×2^WEIGHT_BITS)、半分は下
        round_half_down(numerator.checked_mul(max)?, 255i128.checked_shl(WEIGHT_BITS)?)
    };
    let masks = format.masks()?;
    let [red, green, blue] = masks.limits();
    Some(masks.join(mix(16, i128::from(red))?, mix(8, i128::from(green))?, mix(0, i128::from(blue))?))
}

/// 重みと色の対から、チャンネルの混合の分子 (重み × チャンネルの和。8 ビット × 2^WEIGHT_BITS の
/// スケール) を計算する。
///
/// # 契約
/// - 前: 重みは 0 以上
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: 混合の分子
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[(i128, u32)], u32) -> Option<i128>)]
fn mixed_numerator(parts: &[(i128, u32)], shift: u32) -> Option<i128> {
    let mut numerator: i128 = 0;
    for (weight, color) in parts {
        let channel = i128::from((color >> shift) & 0xff);
        numerator = numerator.checked_add(weight.checked_mul(channel)?)?;
    }
    Some(numerator)
}

/// 重み付けられた 8 ビットのチャンネルを混ぜる。重みは WEIGHT_BITS の固定小数点。
///
/// # 契約
/// - 前: 重みは 0 以上
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: 0 から 255 の混ざった値 (半分は下で丸める)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[(i128, u32)], u32) -> Option<u32>)]
fn mix8(parts: &[(i128, u32)], shift: u32) -> Option<u32> {
    round_half_down(mixed_numerator(parts, shift)?, 1i128.checked_shl(WEIGHT_BITS)?)
}

/// テクスチャの面の見え — 画素のバイトと配置と形式。
pub(super) struct Texture<'a> {
    pub bytes: &'a [u8],
    pub plane: Plane,
    pub format: Format,
    /// 色の演算 — COLOROP (1 は DISABLE・2 は SELECTARG1・3 は SELECTARG2・4 は MODULATE・
    /// 5 は MODULATE2X・7 は ADD) と COLORARG1・COLORARG2 (0 は DIFFUSE・1 は CURRENT・2 は TEXTURE)。
    pub colorop: (u32, u32, u32),
    /// アルファの演算 — ALPHAOP と ALPHAARG1・ALPHAARG2。画素のアルファはここから来る
    /// (実機: d3d7tex32.golden — 既定の SELECTARG1 ではテクスチャのアルファ)。
    pub alphaop: (u32, u32, u32),
    /// アドレッシング — ADDRESSU・ADDRESSV (1 は WRAP・2 は MIRROR・3 は CLAMP)。
    pub address: (u32, u32),
    /// MAGFILTER が線形 (2) なら true。
    pub linear: bool,
    /// カラーキー — COLORKEYENABLE (ステート 41) が立っていて面にキーがあればその値。
    /// 生のテクセルがこの値と一致すれば画素を描かない (実機: d3d7ckey.golden —
    /// key.low との完全一致でのみ透け、high は見ない)。線形フィルタのタップでは未測定。
    pub key: Option<u32>,
}

/// 面の形式の生の値を 8 ビットのチャンネルへ広げる。565 は桁を左に詰めるだけ
/// (下の桁は埋めない — 実機: d3d7tex.golden で白い頂点色との変調が最下位ビットを落とす)。
///
/// # 契約
/// - 拒む: 失敗しない (対応しない形式なら `None`)
/// - 後: (赤, 緑, 青) の 8 ビット
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, u32) -> Option<(u32, u32, u32, u32)>)]
fn expand(format: Format, raw: u32) -> Option<(u32, u32, u32, u32)> {
    let [r, g, b] = format.masks()?.unpack(raw, Widen::Zero);
    let alpha = match format {
        // 565 にアルファは無い — 不透明 (255)
        Format::Rgb565 => 255,
        Format::Rgb32 => raw >> 24,
        Format::Indexed8 => return None,
    };
    Some((u32::from(r), u32::from(g), u32::from(b), alpha))
}

/// uv をアドレッシングの規則で写す (2^32 の固定小数点のまま)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: WRAP (1) は小数部、MIRROR (2) は周期 2 の三角波、CLAMP (3) は 0 から 1 に止めた値
///   (実機: d3d7tss.golden — 既定は WRAP、負の uv も切り上げ方向へ巻く)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, i128) -> i128)]
fn address_uv(mode: u32, u: i128) -> i128 {
    const ONE: i128 = 1i128 << 32;
    match mode {
        2 => {
            // MIRROR: 周期 2 の三角波 — 負は正に写ってから反射する
            let t = u.rem_euclid(ONE.checked_mul(2).unwrap_or(ONE));
            if t >= ONE { ONE.checked_mul(2).unwrap_or(ONE).saturating_sub(t) } else { t }
        }
        3 => u.clamp(0, ONE),
        // WRAP (既定) とそれ以外: 小数部だけ残す — rem_euclid で負も 0 以上に
        _ => u.rem_euclid(ONE),
    }
}

/// テクセルをひとつ読む。
///
/// # 契約
/// - 前: 座標はテクスチャの中
/// - 拒む: 失敗しない (対応しない形式なら `None`)
/// - 後: テクセルの (赤, 緑, 青) の 8 ビット
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Texture, u32, u32) -> Option<(u32, u32, u32, u32)>)]
fn texel_at(texture: &Texture<'_>, x: u32, y: u32) -> Option<(u32, u32, u32, u32)> {
    let raw = texture.plane.get(texture.bytes, x, y)?;
    expand(texture.format, raw)
}

/// テクスチャを重みで標本化する。uv は頂点の値を重みで混ぜ、テクセルの番号は
/// u×幅の切り捨て (実機: d3d7tex.golden — 中心への最近ではなく切り捨て)。
///
/// # 契約
/// - 前: 重みは 0 以上 (2^WEIGHT_BITS で 1)
/// - 拒む: 失敗しない (溢れるか対応しない形式なら `None`)
/// - 後: テクセルの (赤, 緑, 青) の 8 ビット
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Texture, &[Vertex; 3], [i128; 3]) -> Option<(u32, u32, u32, u32)>)]
fn sample(texture: &Texture<'_>, v: &[Vertex; 3], weights: [i128; 3]) -> Option<(u32, u32, u32, u32)> {
    // tu・tv は 2^32 の固定小数点、重みは 2^15 — 積を足して 2^15 で割り 2^32 のスケールに戻す
    let (mut u_acc, mut v_acc): (i128, i128) = (0, 0);
    for (vert, w) in v.iter().zip(weights.iter()) {
        u_acc = u_acc.checked_add(w.checked_mul(vert.tu)?)?;
        v_acc = v_acc.checked_add(w.checked_mul(vert.tv)?)?;
    }
    let u = address_uv(texture.address.0, u_acc.checked_shr(WEIGHT_BITS)?);
    let vv = address_uv(texture.address.1, v_acc.checked_shr(WEIGHT_BITS)?);
    let wide = i128::from(texture.plane.width());
    let high = i128::from(texture.plane.height());
    // テクセルの番号は u×幅の切り捨て (実機: d3d7tex.golden — 中心への最近ではなく切り捨て)。
    // ちょうど整数の境界では下のテクセルに倒れる (d3d7tss.golden の filter-point-half —
    // 内挿の量子化がわずかに下に出るためと思われる。1 ulp 引いて再現する)
    if !texture.linear {
        let biased = u.checked_sub(1)?;
        let biasedv = vv.checked_sub(1)?;
        let tx = biased.checked_mul(wide)?.checked_shr(32)?.clamp(0, wide.saturating_sub(1));
        let ty = biasedv.checked_mul(high)?.checked_shr(32)?.clamp(0, high.saturating_sub(1));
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
    let mut acc = (0u32, 0u32, 0u32, 0u32);
    let mut total = 0i128;
    for (tx, wx) in [(xu, ONE_DIV.checked_sub(fu)?), (x1, fu)] {
        for (ty, wy) in [(yv, ONE_DIV.checked_sub(fv)?), (y1, fv)] {
            let w = wx.checked_mul(wy)?.checked_shr(32)?;
            if w == 0 {
                continue;
            }
            let (x, y) = (u32::try_from(tx).ok()?, u32::try_from(ty).ok()?);
            let (r, g, b, a) = texel_at(texture, x, y)?;
            for (channel, part) in [(r, &mut acc.0), (g, &mut acc.1), (b, &mut acc.2), (a, &mut acc.3)] {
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

/// 8 ビットのチャンネルを面の形式の生の値に収める。桁は上のビットを取る (切り捨て)。
///
/// # 契約
/// - 拒む: 失敗しない (対応しない形式なら `None`)
/// - 後: 形式に収まる生の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, u32, u32, u32) -> Option<u32>)]
fn pack(format: Format, r: u32, g: u32, b: u32) -> Option<u32> {
    Some(format.masks()?.pack(r, g, b))
}

/// テクスチャのステージの色の演算 (D3DTOP)。拡散色とテクセルから最後の 8 ビットの
/// チャンネルを作る。MODULATE (4) は (a×b)>>8、MODULATE2X (5) はその二倍 (飽和)、
/// ADD (7) は飽和の和、SELECTARG1 (2)・SELECTARG2 (3) は引数の片方、DISABLE (1) は
/// 拡散色そのまま (実機: d3d7tss.golden)。引数の選択は DIFFUSE (0) と CURRENT (1) を
/// 同じ拡散色、TEXTURE (2) をテクセルとみなす (段 0 では CURRENT は DIFFUSE に等しい)。
///
/// # 契約
/// - 拒む: 失敗しない — 未知の演算は変調に倒す
/// - 後: 0 から 255 のチャンネル
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn((u32, u32, u32), (u32, u32, u32), (u32, u32, u32)) -> (u32, u32, u32))]
pub(super) fn combine(colorop: (u32, u32, u32), diffuse: (u32, u32, u32), texel: (u32, u32, u32)) -> (u32, u32, u32) {
    let (op, arg1, arg2) = colorop;
    let pick = |sel: u32| if sel == 2 { texel } else { diffuse };
    match op {
        1 => diffuse,
        2 => pick(arg1),
        3 => pick(arg2),
        5 => {
            let m = |a: u32, b: u32| (a.checked_mul(b).unwrap_or(0) >> 8).checked_mul(2).unwrap_or(255).min(255);
            (m(diffuse.0, texel.0), m(diffuse.1, texel.1), m(diffuse.2, texel.2))
        }
        7 => {
            let a = |x: u32, y: u32| x.checked_add(y).unwrap_or(255).min(255);
            (a(diffuse.0, texel.0), a(diffuse.1, texel.1), a(diffuse.2, texel.2))
        }
        // MODULATE (4) と未知: チャンネルごと (a×b)>>8
        _ => {
            let m = |a: u32, b: u32| a.checked_mul(b).unwrap_or(0) >> 8;
            (m(diffuse.0, texel.0), m(diffuse.1, texel.1), m(diffuse.2, texel.2))
        }
    }
}

/// 画素のアルファ — ALPHAOP で拡散色とテクスチャのアルファから作る。
/// SELECTARG1 (2) はテクスチャ (既定 — d3d7tex32.golden)、SELECTARG2 (3) は拡散色、
/// MODULATE (4) は (ta×da)>>8、DISABLE (1) は拡散色。引数の選択は色と同じ。
///
/// # 契約
/// - 拒む: 失敗しない — 未知の演算はテクスチャのアルファに倒す (既定と同じ)
/// - 後: 0 から 255 のアルファ
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn((u32, u32, u32), u32, u32) -> u32)]
pub(super) fn alpha_out(alphaop: (u32, u32, u32), diffuse_alpha: u32, tex_alpha: u32) -> u32 {
    let (op, arg1, arg2) = alphaop;
    let pick = |sel: u32| if sel == 2 { tex_alpha } else { diffuse_alpha };
    match op {
        1 => diffuse_alpha,
        3 => pick(arg2),
        4 => tex_alpha.checked_mul(diffuse_alpha).unwrap_or(0) >> 8,
        // SELECTARG1 (2) と未知
        _ => pick(arg1),
    }
}

/// 拡散色とテクセルを変調して面の形式の生の値にする。チャンネルごとに (a×b)>>8 で
/// 暗くなり (実機: d3d7tex.golden — 白同士でも最下位ビットが落ちる)、形式の桁は上の
/// ビットを取る (切り捨て)。
///
/// # 契約
/// - 拒む: 失敗しない (対応しない形式なら `None`)
/// - 後: 形式に収まる生の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, (u32, u32, u32), (u32, u32, u32), (u32, u32, u32)) -> Option<u32>)]
fn modulated(format: Format, colorop: (u32, u32, u32), diffuse: (u32, u32, u32), texel: (u32, u32, u32)) -> Option<u32> {
    let (r, g, b) = combine(colorop, diffuse, texel);
    pack(format, r, g, b)
}

/// アルファブレンドの設定 — レンダーステート 27 (有効か)・19 (ソースの因子)・20 (描画先の因子)。
#[derive(Clone, Copy)]
pub(super) struct Blend {
    pub enable: bool,
    pub src: u32,
    pub dst: u32,
    /// アルファテスト — ステート 15 (有効か)・25 (比較)・24 (参照)。
    pub atest: (bool, u32, u32),
}

/// 画素の拡散色のチャンネル — 平たんなら頂点のそのまま、グーローなら重みで混合する。
///
/// # 契約
/// - 前: 画素は走査の途中 (edges はその画素の辺の関数)
/// - 拒む: 失敗しない — None は読めない画素の印
/// - 後: (赤, 緑, 青, アルファ) の 8 ビットか None
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[Vertex; 3], bool, [i128; 3], i128) -> Option<(u32, u32, u32, u32)>)]
fn diffuse_channels(v: &[Vertex; 3], flatc: bool, edges: [i128; 3], area: i128) -> Option<(u32, u32, u32, u32)> {
    if flatc {
        let c = v[0].color;
        return Some(((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff, (c >> 24) & 0xff));
    }
    let weights = weights_of(edges, area)?;
    let parts = [(weights[0], v[0].color), (weights[1], v[1].color), (weights[2], v[2].color)];
    match (mix8(&parts, 16), mix8(&parts, 8), mix8(&parts, 0), mix8(&parts, 24)) {
        (Some(r), Some(g), Some(b), Some(a)) => Some((r, g, b, a)),
        _ => None,
    }
}

/// アルファテストの比較 (D3DCMP)。1 は NEVER、2 は LESS、3 は EQUAL、4 は LESSEQUAL、
/// 5 は GREATER、6 は NOTEQUAL、7 は GREATEREQUAL、8 は ALWAYS。参照は 255 に切り詰めない
/// (実機: d3d7atest.golden の ref256 — 255 でも 256 以上には届かない)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 画素を書くなら true
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> bool)]
fn alpha_passes(func: u32, alpha: u32, reference: u32) -> bool {
    match func {
        1 => false,
        2 => alpha < reference,
        3 => alpha == reference,
        4 => alpha <= reference,
        5 => alpha > reference,
        6 => alpha != reference,
        7 => alpha >= reference,
        _ => true,
    }
}

/// ブレンドの因子の重み (0 から 255)。ZERO (1) は 0、ONE (2) は 255、SRCCOLOR (3) と
/// INVSRCCOLOR (4) はソースのチャンネル、SRCALPHA (5) と INVSRCALPHA (6) はソースのアルファ、
/// DESTALPHA (7) と INVDESTALPHA (8) は描画先のアルファ (565 には無いので 255)、DESTCOLOR (9) と
/// INVDESTCOLOR (10) は描画先のチャンネル。それ以外 — 実機は不正な値を ONE と同じに振る舞わせる
/// (d3d7blend.golden の blend99draw)。14 は未測定。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 0 から 255 の重み
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32, u32) -> u32)]
fn factor(kind: u32, src_alpha: u32, dst_alpha: u32, src_channel: u32, dst_channel: u32) -> u32 {
    match kind {
        1 => 0,
        // ONE は 256 として掛かる — 正確な素通し (実機: d3d7blend.golden の satdst。
        // 255 だと最下位ビットが落ちるが、アルファの計算から来る 255 は落ちる)
        2 => 256,
        3 => src_channel,
        4 => 255u32.saturating_sub(src_channel),
        5 => src_alpha,
        6 => 255u32.saturating_sub(src_alpha),
        7 => dst_alpha,
        8 => 255u32.saturating_sub(dst_alpha),
        9 => dst_channel,
        10 => 255u32.saturating_sub(dst_channel),
        // SRCALPHASAT — min(ソースのアルファ, 255 - 描画先のアルファ)。565 の描画先では
        // アルファが 255 なので常に 0 (実機: d3d7blend.golden の satsrc・satdst)
        11 => src_alpha.min(255u32.saturating_sub(dst_alpha)),
        _ => 255,
    }
}

/// チャンネルをひとつ混ぜる: (src×fs + dst×fd) >> 8 で、255 に飽和する
/// (実機: d3d7blend.golden — zero-alpha でも描画先は 1 暗くなる。加算は切り詰めず飽和)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 0 から 255 の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> u32)]
fn blend_channel(src: u32, fs: u32, dst: u32, fd: u32) -> u32 {
    let mixed = src.checked_mul(fs).unwrap_or(0).checked_add(dst.checked_mul(fd).unwrap_or(0)).unwrap_or(0) >> 8;
    mixed.min(255)
}

/// ブレンドの有効な画素の書き戻し: 描画先を読み、形式の桁を左に詰めて広げ、チャンネルごとに
/// 混ぜて、上のビットを取る切り捨てで書き戻す。
///
/// # 契約
/// - 拒む: 失敗しない (読めなければ `None`)
/// - 後: 書き戻す生の値
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Plane, Format, Blend, (u32, u32), (u32, u32, u32, u32)) -> Option<u32>)]
fn blend_pixel(bytes: &[u8], plane: Plane, format: Format, blend: Blend, at: (u32, u32), channels: (u32, u32, u32, u32)) -> Option<u32> {
    let (x, y) = at;
    let (r, g, b, a) = channels;
    let raw = plane.get(bytes, x, y)?;
    let (dr, dg, db, _) = expand(format, raw)?;
    // 描画先のアルファは 255 とする (実機: d3d7blend.golden の destalpha — 565 の描画先で測定)
    let da = 255;
    // 色の因子 (SRCCOLOR・DESTCOLOR 系) はチャンネルごとに値が違う (d3d7blend.golden の srccolor)
    let (or, og, ob) = (
        blend_channel(r, factor(blend.src, a, da, r, dr), dr, factor(blend.dst, a, da, r, dr)),
        blend_channel(g, factor(blend.src, a, da, g, dg), dg, factor(blend.dst, a, da, g, dg)),
        blend_channel(b, factor(blend.src, a, da, b, db), db, factor(blend.dst, a, da, b, db)),
    );
    pack(format, or, og, ob)
}

/// 深度のテストの設定とバッファ — 面は 16 ビットの深度 (記憶は Rgb565 の並び)。
/// 深度は頂点の固定小数点を画素で内挿し、0 から 1 を 65536 倍して切り捨てた 16 ビットで比べる
/// (実機: d3d7zbuf.golden — zmem05 は 0x8000・zmem10 は 0xffff)。
pub(super) struct Depth<'a> {
    /// 深度の面の画素。
    pub bytes: &'a mut [u8],
    /// 深度の面の並び。
    pub plane: Plane,
    /// 書き込むか (ステート 14)。
    pub zwrite: bool,
    /// 比較の関数 (ステート 23 — 既定 4 の LESSEQUAL)。
    pub zfunc: u32,
}

/// フォグの設定 — レンダーステート 28 (有効か)・35 (表の様式)・34 (色)・36 (start)・37 (end)・38 (density)。
#[derive(Clone, Copy)]
pub(super) struct Fog {
    pub enable: bool,
    pub mode: u32,
    pub color: u32,
    pub start: u32,
    pub end: u32,
    pub density: u32,
}

/// 画素の経路の設定 — テクスチャとブレンドと深度とフォグの束 (引数の数を抑える)。
pub(super) struct Pipe<'a> {
    /// テクスチャ (段 0)。
    pub texture: Option<&'a Texture<'a>>,
    /// ブレンドとアルファテスト。
    pub blend: Blend,
    /// 深度のテスト。
    pub depth: Option<&'a mut Depth<'a>>,
    /// フォグ。
    pub fog: Fog,
}

/// 0 以上の単精度の整数部 (切り捨て)。f32 のビットを組み立て直して `as` を避ける。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 整数部。NaN・負は 0、大きすぎる値は u32::MAX
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32) -> u32)]
pub(super) fn trunc_u32(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let bits = value.to_bits();
    let exponent = i32::try_from((bits.checked_shr(23).unwrap_or(0)) & 0xff).unwrap_or(0).saturating_sub(127);
    if exponent < 0 {
        return 0;
    }
    if exponent >= 32 {
        return u32::MAX;
    }
    let mantissa = (bits & 0x7f_ffff) | 0x80_0000;
    if exponent >= 23 {
        let shift = u32::try_from(exponent.saturating_sub(23)).unwrap_or(31);
        mantissa.checked_shl(shift).unwrap_or(u32::MAX)
    } else {
        let shift = u32::try_from(23i32.saturating_sub(exponent)).unwrap_or(31);
        mantissa.checked_shr(shift).unwrap_or(0)
    }
}

/// 0 から 255 の小さい整数を単精度に。キャストを避ける。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 値の等しい f32
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> f32)]
fn small_f32(value: u32) -> f32 {
    f32::from(u16::try_from(value).unwrap_or(0))
}

/// 画素の頂点フォグか表フォグの係数。1 が元の色のまま、0 がフォグの色。
///
/// # 契約
/// - 前: 画素は走査の途中。表フォグの z は投影後の値 (測定は恒等変換)
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: 0 から 1 の係数
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Fog, &[Vertex; 3], [i128; 3], i128) -> Option<f32>)]
fn fog_factor(fog: Fog, v: &[Vertex; 3], edges: [i128; 3], area: i128) -> Option<f32> {
    let weights = weights_of(edges, area)?;
    if fog.mode == 0 {
        let mut sum = 0i128;
        for (vert, weight) in v.iter().zip(weights.iter()) {
            sum = sum.checked_add(weight.checked_mul(i128::from(vert.fog))?)?;
        }
        let numerator = sum.checked_shr(WEIGHT_BITS)?;
        let value = u32::try_from(numerator.clamp(0, 255)).unwrap_or(0);
        return Some(small_f32(value) / 255.0);
    }
    // 表フォグの係数は画素の z に関数を被せるのではなく、頂点ごとに計算して三角形の中で
    // 補間する (実機: d3d7fog.golden の tes-0-1 — exp の傾斜は頂点補間の値になる)。
    let start = f32::from_bits(fog.start);
    let end = f32::from_bits(fog.end);
    let density = f32::from_bits(fog.density);
    let table = |vert: &Vertex| {
        let z = f32::from_bits(vert.zbits);
        match fog.mode {
            1 => (-density * z).exp(),
            2 => (-(density * z) * (density * z)).exp(),
            3 => {
                if end == start { 1.0 } else { (end - z) / (end - start) }
            }
            _ => 1.0,
        }
        .clamp(0.0, 1.0)
    };
    let mut factor = 0.0f32;
    for (vert, weight) in v.iter().zip(weights.iter()) {
        factor += table(vert) * small_f32(u32::try_from(*weight).unwrap_or(0)) / 32_768.0;
    }
    Some(factor.clamp(0.0, 1.0))
}

/// 色をフォグで混ぜる。実機の 565 の測定では各チャンネルを切り捨ててから形式へ収める
/// (d3d7fog.golden — alpha 0x80 の緑フォグは 128 でなく 127 に落ちる)。
///
/// # 契約
/// - 前: factor は 0 から 1
/// - 拒む: 失敗しない
/// - 後: フォグを混ぜた (赤, 緑, 青)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Fog, (u32, u32, u32), f32) -> (u32, u32, u32))]
fn apply_fog(fog: Fog, channels: (u32, u32, u32), factor: f32) -> (u32, u32, u32) {
    let one = |channel: u32, shift: u32| {
        let fog_channel = small_f32(fog.color.checked_shr(shift).unwrap_or(0) & 0xff);
        trunc_u32(small_f32(channel) * factor + fog_channel * (1.0 - factor))
    };
    (one(channels.0, 16), one(channels.1, 8), one(channels.2, 0))
}

/// 三角形ひとつを画素の経路 (色・テクスチャ・ブレンド・深度) で帯へ走査する。
///
/// # 契約
/// - 前: 帯は描画先の全体 (ずらし無し)。area は 0 でない
/// - 拒む: 失敗しない — 面の外はクリップし、溢れる計算は画素を省く
/// - 後: 色の条件と深度の比較を通る画素を書き、深度が有効で書き込みなら深度も書く
/// - 変える: bytes
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, Format, &[Vertex; 3], i128, Pipe))]
pub(super) fn rasterize(bytes: &mut [u8], plane: Plane, format: Format, v: &[Vertex; 3], area: i128, mut pipe: Pipe<'_>) {
    let unit = 1i128.checked_shl(SHIFT).unwrap_or(0);
    let width = i128::from(plane.width());
    let height = i128::from(plane.height());
    let [v0, v1, v2] = *v;
    let (xs, ys) = ([v0.x, v1.x, v2.x], [v0.y, v1.y, v2.y]);
    let (min_x, max_x) = (*xs.iter().min().unwrap_or(&0), *xs.iter().max().unwrap_or(&0));
    let (min_y, max_y) = (*ys.iter().min().unwrap_or(&0), *ys.iter().max().unwrap_or(&0));
    // 画素の中心は整数。端は切り上げ・切り捨てで候補を絞り、面で切り詰める
    let ceil_div = |value: i128| value.checked_add(unit).and_then(|a| a.checked_sub(1)).and_then(|a| a.checked_div(unit)).unwrap_or(0);
    let floor_div = |value: i128| value.checked_div(unit).unwrap_or(0);
    let low_x = ceil_div(min_x).max(0);
    let high_x = floor_div(max_x).min(width.saturating_sub(1));
    let low_y = ceil_div(min_y).max(0);
    let high_y = floor_div(max_y).min(height.saturating_sub(1));
    let flatc = v0.color == v1.color && v1.color == v2.color;
    let flat = if flatc { flat_raw(format, v0.color) } else { None };
    for cy in low_y..=high_y {
        for at_x in low_x..=high_x {
            let (px, py) = match (at_x.checked_mul(unit), cy.checked_mul(unit)) {
                (Some(px), Some(py)) => (px, py),
                _ => continue,
            };
            let edges = match (edge(v, 1, 2, px, py), edge(v, 2, 0, px, py), edge(v, 0, 1, px, py)) {
                (Some(e0), Some(e1), Some(e2)) => [e0, e1, e2],
                _ => continue,
            };
            // 面積と同じ符号か 0 なら中か境界の上
            let inside = edges.iter().all(|&e| e == 0 || (e > 0) == (area > 0));
            if !inside {
                continue;
            }
            // テクスチャは一度だけ標本化する — アルファテストにも色にも同じテクセルが要る
            let texel: Option<(u32, u32, u32, u32)> = match pipe.texture {
                Some(tex) => {
                    let weights = match weights_of(edges, area) {
                        Some(weights) => weights,
                        None => continue,
                    };
                    match sample(tex, v, weights) {
                        Some(texel) => Some(texel),
                        None => continue,
                    }
                }
                None => None,
            };
            // 拡散色のチャンネル — テクスチャがあっても ALPHAOP・COLOROP の入力になる
            let (dr, dg, db, diffuse_alpha) = match diffuse_channels(v, flatc, edges, area) {
                Some(channels) => channels,
                None => continue,
            };
            // 画素のアルファ — テクスチャがあるときは ALPHAOP で作る (d3d7tex32.golden)
            let alpha = match (pipe.texture, texel) {
                (Some(tex), Some(tx)) => alpha_out(tex.alphaop, diffuse_alpha, tx.3),
                _ => diffuse_alpha,
            };
            let (test_on, atest_func, atest_ref) = pipe.blend.atest;
            if test_on && !alpha_passes(atest_func, alpha, atest_ref) {
                // アルファテスト: 比較を通らなければ書かない (d3d7atest.golden)
                continue;
            }
            let raw = if pipe.fog.enable || pipe.blend.enable {
                // ブレンドかフォグが効くときは 8 ビットのチャンネルを計算する。フォグはテクスチャの後、
                // 描画先とのブレンドの前に掛かる (実機: d3d7fog.golden)
                let (mut r, mut g, mut b) = (dr, dg, db);
                if let (Some(tex), Some(tx)) = (pipe.texture, texel) {
                    (r, g, b) = combine(tex.colorop, (r, g, b), (tx.0, tx.1, tx.2));
                }
                if pipe.fog.enable {
                    let factor = match fog_factor(pipe.fog, v, edges, area) {
                        Some(factor) => factor,
                        None => continue,
                    };
                    (r, g, b) = apply_fog(pipe.fog, (r, g, b), factor);
                }
                if pipe.blend.enable {
                    let (x32, y32) = match (u32::try_from(at_x).ok(), u32::try_from(cy).ok()) {
                        (Some(x32), Some(y32)) => (x32, y32),
                        _ => continue,
                    };
                    match blend_pixel(bytes, plane, format, pipe.blend, (x32, y32), (r, g, b, alpha)) {
                        Some(raw) => raw,
                        None => continue,
                    }
                } else {
                    match pack(format, r, g, b) {
                        Some(raw) => raw,
                        None => continue,
                    }
                }
            } else {
                match (pipe.texture, texel) {
                    (Some(tex), Some(tx)) => {
                        let (r, g, b) = (dr, dg, db);
                        match modulated(format, tex.colorop, (r, g, b), (tx.0, tx.1, tx.2)) {
                            Some(raw) => raw,
                            None => continue,
                        }
                    }
                    _ => match flat {
                        Some(raw) => raw,
                        None => match shade(format, v, edges, area) {
                            Some(raw) => raw,
                            None => continue,
                        },
                    },
                }
            };
            if let (Ok(x), Ok(y)) = (u32::try_from(at_x), u32::try_from(cy)) {
                // 深度のテスト — 比較を通れば書き、zwrite なら深度も書く (d3d7zbuf.golden)
                if let Some(d) = pipe.depth.as_deref_mut() {
                    let weights = match weights_of(edges, area) {
                        Some(weights) => weights,
                        None => continue,
                    };
                    let zsum = match weights.iter().zip([v0.z, v1.z, v2.z].iter()).try_fold(0i128, |acc, (w, z)| w.checked_mul(*z).and_then(|term| acc.checked_add(term))) {
                        Some(zsum) => zsum,
                        None => continue,
                    };
                    let zfixed = zsum.checked_shr(WEIGHT_BITS).unwrap_or(0);
                    // z (値 × 2^SHIFT) を 16 ビットの深度に — 0 から 1 を 65536 倍の切り捨てで被る
                    let depth16 = if zfixed <= 0 {
                        0u32
                    } else {
                        let scaled = zfixed.checked_mul(0x1_0000).and_then(|n| n.checked_div(unit)).unwrap_or(i128::from(0x1_0000));
                        u32::try_from(scaled).unwrap_or(0xffff).min(0xffff)
                    };
                    let buf = d.plane.get(d.bytes, x, y).unwrap_or(0);
                    let pass = match d.zfunc {
                        1 => false,
                        2 => depth16 < buf,
                        3 => depth16 == buf,
                        5 => depth16 > buf,
                        6 => depth16 != buf,
                        7 => depth16 >= buf,
                        8 => true,
                        _ => depth16 <= buf,
                    };
                    if !pass {
                        continue;
                    }
                    plane.put(bytes, x, y, raw);
                    if d.zwrite {
                        d.plane.put(d.bytes, x, y, depth16);
                    }
                } else {
                    plane.put(bytes, x, y, raw);
                }
            }
        }
    }
}

/// 一色の三角形の色 (0xAARRGGBB) を面の形式の生の値に直す。アルファは落ちる。
///
/// Clear とは違い、ソフトウェアラスタライザの三角形の色は桁の上のビットを取る (切り捨て)。
/// 測定したプローブの一色は 0 か 255 なので丸め方は区別できないが、Gouraud の補間が
/// 一色の頂点に同じ値を返すようにこちらを使う。
///
/// # 契約
/// - 拒む: 失敗しない (対応しない形式は `None`)
/// - 後: 形式に収まる生の値。対応しない形式なら `None`
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, u32) -> Option<u32>)]
fn flat_raw(format: Format, color: u32) -> Option<u32> {
    clear_raw(format, color)
}

/// Clear の色 (0xAARRGGBB) を面の形式の生の値に直す。アルファは落ちる。
///
/// 実機 (d3d7blend.golden の r63dump で決定的): 565 では桁の上のビットを取る切り捨て — クリアした
/// (240,18,90) は 30/4/11 で入る (四捨五入なら赤は 29、桁の丸めなら緑は 5)。d3d7draw の測定値
/// (赤 8→1、緑 4→1、青 16→2) は切り捨てでも同じ。32 ビットでは桁はそのまま (kikizake color-7-rgb-32)。
///
/// # 契約
/// - 拒む: 失敗しない (対応しない形式は `None`)
/// - 後: 形式に収まる生の値。対応しない形式なら `None`
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, u32) -> Option<u32>)]
pub(super) fn clear_raw(format: Format, color: u32) -> Option<u32> {
    // 桁の上のビットを取る切り捨て (実機: d3d7blend.golden — クリアした (240,18,90) は
    // 30/4/11 で入る。四捨五入なら赤は 29、桁の丸めなら緑は 5 になる)
    let [r, g, b] = Masks::RGB888.unpack(color, Widen::Zero);
    pack(format, u32::from(r), u32::from(g), u32::from(b))
}

/// 正の denominator を持つ rational n/d を半分は下へ丸める (符号あり — 負の座標で使う)。
/// ちょうど半分なら小さい方 (負の無限大の側)。
///
/// # 契約
/// - 前: d > 0
/// - 拒む: 失敗しない (溢れれば `None`)
/// - 後: n/d の丸め
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> Option<i128>)]
fn round_half_down_signed(n: i128, d: i128) -> Option<i128> {
    let twice = n.checked_mul(2)?.checked_add(d)?.checked_sub(1)?;
    Some(floor_div(twice, d.checked_mul(2)?))
}

/// ライン 1 本を帯へラスタライズする。長い軸に沿って整数の位置を歩き、短い軸の座標を
/// 正確な rational の補間で求めて半分は下で丸める (実機: d3d7line.golden — 両端の画素は
/// 入り、端は ceil・floor の範囲。縮んだ線は何も描かない)。
///
/// # 契約
/// - 前: 帯は描画先の全体 (ずらし無し)
/// - 拒む: 失敗しない — 面の外はクリップし、溢れる計算は画素を省く
/// - 後: 灯る画素を書いた
/// - 変える: bytes
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, Format, &Vertex, &Vertex))]
pub(super) fn rasterize_line(bytes: &mut [u8], plane: Plane, format: Format, va: &Vertex, vb: &Vertex) {
    let unit = 1i128.checked_shl(SHIFT).unwrap_or(0);
    let dx = match vb.x.checked_sub(va.x) {
        Some(dx) => dx,
        None => return,
    };
    let dy = match vb.y.checked_sub(va.y) {
        Some(dy) => dy,
        None => return,
    };
    if dx == 0 && dy == 0 {
        // 実機: 縮んだ線は画素をひとつも灯さない (d3d7line.golden の lzero)
        return;
    }
    let x_major = dx.abs() >= dy.abs();
    // 長い軸が増える向きに端点をそろえる
    let backward = if x_major { dx < 0 } else { dy < 0 };
    let (a, b) = if backward { (vb, va) } else { (va, vb) };
    let (dx, dy) = if backward { (dx.checked_neg().unwrap_or(dx), dy.checked_neg().unwrap_or(dy)) } else { (dx, dy) };
    let _ = (dx, dy);
    let (a_major, a_minor, b_major, b_minor) = if x_major { (a.x, a.y, b.x, b.y) } else { (a.y, a.x, b.y, b.x) };
    let span = match b_major.checked_sub(a_major) {
        Some(span) if span > 0 => span,
        _ => return,
    };
    let lo = ceil_div(a_major, unit).max(0);
    let limit = if x_major { i128::from(plane.width()) } else { i128::from(plane.height()) };
    let hi = floor_div(b_major, unit).min(limit.saturating_sub(1));
    let flat = if a.color == b.color { flat_raw(format, a.color) } else { None };
    let minor_delta = match b_minor.checked_sub(a_minor) {
        Some(d) => d,
        None => return,
    };
    let other_limit = if x_major { i128::from(plane.height()) } else { i128::from(plane.width()) };
    for p in lo..=hi {
        let at_major = match p.checked_mul(unit) {
            Some(at) => at,
            None => continue,
        };
        let numer = match at_major.checked_sub(a_major) {
            Some(n) => n,
            None => continue,
        };
        // minor (画素) = (a_minor×span + numer×minor_delta) / (span×unit) — 半分は下で丸める
        let num = match a_minor.checked_mul(span).and_then(|base| numer.checked_mul(minor_delta).and_then(|part| base.checked_add(part))) {
            Some(n) => n,
            None => continue,
        };
        let den = match span.checked_mul(unit) {
            Some(d) => d,
            None => continue,
        };
        let minor_int = match round_half_down_signed(num, den) {
            Some(m) => m,
            None => continue,
        };
        if minor_int < 0 || minor_int >= other_limit {
            continue;
        }
        let (px, py) = if x_major { (p, minor_int) } else { (minor_int, p) };
        let raw = match flat {
            Some(raw) => raw,
            None => match shade_line(format, a, b, numer, span) {
                Some(raw) => raw,
                None => continue,
            },
        };
        if let (Ok(x), Ok(y)) = (u32::try_from(px), u32::try_from(py)) {
            let _ = plane.put(bytes, x, y, raw);
        }
    }
}

/// 線分上の色を内挿する。t = numer/span (0 から span) で、重みは span-numer と numer を
/// WEIGHT_BITS の固定小数点へ半分は上で量子化し、三角形と同じ二段階で幅へ丸める。
///
/// # 契約
/// - 前: 0 <= numer <= span、span > 0
/// - 拒む: 失敗しない (対応しない形式か溢れれば `None`)
/// - 後: 形式に収まる生の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Format, &Vertex, &Vertex, i128, i128) -> Option<u32>)]
fn shade_line(format: Format, a: &Vertex, b: &Vertex, numer: i128, span: i128) -> Option<u32> {
    let weight_b = round_half_up(numer.checked_shl(WEIGHT_BITS)?, span)?;
    let weight_a = round_half_up(span.checked_sub(numer)?.checked_shl(WEIGHT_BITS)?, span)?;
    blend(format, &[(weight_a, a.color), (weight_b, b.color)])
}
