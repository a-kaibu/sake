//! 画素の出口: アルファテスト・深度テスト・ブレンド・ディザと、面の形式への詰め込み (Direct3D 7 までのソフトウェアの装置)。
//!
//! レンダーステートの番号は読まない。呼び出し側が型に直した設定を受け取る。

use crate::pixels::Channels;
use crate::fixed3d::{Compare, Stencil};
use crate::surface::blit::Masked;
use crate::pixels::{Masks, Widen};
use crate::surface::plane::{Format, Plane};

use super::float::truncate;
use super::texture::expand;
use sake_num::{Absent, Clamped, OrAbsent as _};

/// ブレンドの因子 (D3DBLEND の 1 から 11)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    /// 0。
    Zero,
    /// 素通し。256 として掛かる (実機: d3d7blend.golden の satdst。255 だと最下位ビットが落ちる)。
    One,
    /// 元の色のチャンネル。
    SourceColor,
    /// 255 から元の色のチャンネルを引いた値。
    InverseSourceColor,
    /// 元のアルファ。
    SourceAlpha,
    /// 255 から元のアルファを引いた値。
    InverseSourceAlpha,
    /// 描画先のアルファ (565 には無いので 255)。
    TargetAlpha,
    /// 255 から描画先のアルファを引いた値。
    InverseTargetAlpha,
    /// 描画先の色のチャンネル。
    TargetColor,
    /// 255 から描画先の色のチャンネルを引いた値。
    InverseTargetColor,
    /// 元のアルファと、255 から描画先のアルファを引いた値の小さい方。
    Saturated,
}

impl Factor {
    /// 番号 `code` (D3DBLEND) の因子。1 から 11 の外は `None`。
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Factor::Zero,
            2 => Factor::One,
            3 => Factor::SourceColor,
            4 => Factor::InverseSourceColor,
            5 => Factor::SourceAlpha,
            6 => Factor::InverseSourceAlpha,
            7 => Factor::TargetAlpha,
            8 => Factor::InverseTargetAlpha,
            9 => Factor::TargetColor,
            10 => Factor::InverseTargetColor,
            11 => Factor::Saturated,
            _ => return None,
        })
    }

    /// 0 から 256 の重み。
    const fn weight(self, source_alpha: u32, target_alpha: u32, source: u32, target: u32) -> u32 {
        match self {
            Factor::Zero => 0,
            Factor::One => 256,
            Factor::SourceColor => source,
            Factor::InverseSourceColor => 255u32.saturating_sub(source),
            Factor::SourceAlpha => source_alpha,
            Factor::InverseSourceAlpha => 255u32.saturating_sub(source_alpha),
            Factor::TargetAlpha => target_alpha,
            Factor::InverseTargetAlpha => 255u32.saturating_sub(target_alpha),
            Factor::TargetColor => target,
            Factor::InverseTargetColor => 255u32.saturating_sub(target),
            Factor::Saturated => {
                let room = 255u32.saturating_sub(target_alpha);
                if source_alpha < room { source_alpha } else { room }
            }
        }
    }
}

/// 描画先との混ぜ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    /// 元の因子。
    pub source: Factor,
    /// 描画先の因子。
    pub target: Factor,
}

/// アルファテスト。アルファは小数部ごと比べる (kikizake D3D7.ALPHATEST)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlphaTest {
    /// 比べ方。
    pub compare: Compare,
    /// 比べる値。255 に切り詰めない (実機: d3d7atest.golden の ref256)。
    pub reference: u32,
}

impl AlphaTest {
    /// 8.8 のアルファの画素を描くなら真。
    #[must_use]
    pub fn passes(self, alpha: u16) -> bool {
        self.compare.holds(u32::from(alpha), self.reference.saturating_mul(256))
    }
}

/// 深度の面の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deep {
    /// 16 ビット。
    Sixteen,
    /// 32 ビット。
    ThirtyTwo,
    /// 上の 24 ビットが深度で、下の 8 ビットがステンシル。
    Stenciled,
}

impl Deep {
    /// Clear の書く深度。
    ///
    /// 最も大きい値を掛け (単精度)、1/2 を足して切り捨てた値。最も大きい値を超えない (kikizake D3D7.CLEAR.Z)。
    #[must_use]
    pub fn cleared(self, z: f32) -> u32 {
        let (scale, most) = match self {
            Deep::Sixteen => (65_535.0f32, 0xffff),
            Deep::ThirtyTwo | Deep::Stenciled => (4_294_967_296.0, u32::MAX),
        };
        let scaled = z * scale;
        trunc_u32(scaled).saturating_add(u32::from(scaled - scaled.trunc() >= 0.5)).min(most)
    }

    /// Clear が画素に書く値と桁。`z` は深度、`stencil` はステンシルの値で、消さない方は `None`。
    ///
    /// # 契約
    /// - 後: 消さない方の桁は入らない。ステンシル付きの深度は上の 24 ビット (kikizake D3D7.CLEAR.Z) @test(sake::guests ddzdraw::the_default_host_matches_windows) @kani(d3d7_clears_keep_the_other_part)
    #[must_use]
    pub fn clearing(self, z: Option<f32>, stencil: Option<u8>) -> Masked {
        let depth_mask = match self {
            Deep::Sixteen => 0xffff,
            Deep::ThirtyTwo => u32::MAX,
            Deep::Stenciled => 0xffff_ff00,
        };
        let (value, mask) = z.map(|z| (self.cleared(z) & depth_mask, depth_mask)).absent(Absent::Omitted, (0, 0));
        match (self, stencil) {
            (Deep::Stenciled, Some(stencil)) => Masked { value: value | u32::from(stencil), mask: mask | 0xff },
            (Deep::Sixteen | Deep::ThirtyTwo | Deep::Stenciled, _) => Masked { value, mask },
        }
    }

    /// 画素の 32 ビットの深度 `depth` を、比べて書く値にする。
    ///
    /// 16 ビットなら上の 16 ビット。32 ビットなら、前の値 `stored` の下のバイトの立っているビットを合わせた値 (kikizake D3D7.ZTEST)。
    #[must_use]
    pub(super) const fn stored(self, depth: u32, stored: u32) -> u32 {
        match self {
            Deep::Sixteen => depth >> 16,
            Deep::ThirtyTwo | Deep::Stenciled => depth | (stored & 0xff),
        }
    }
}

/// 深度のテストの設定とバッファ。
pub struct Depth<'a> {
    /// 形式。
    pub format: Deep,
    /// 深度の面の画素。
    pub bytes: &'a mut [u8],
    /// 深度の面の並び。
    pub plane: Plane,
    /// 通った画素の深度を書くか。
    pub write: bool,
    /// 比較の関数。
    pub compare: Compare,
    /// ステンシルの試験 ([`Deep::Stenciled`] の面だけ)。
    pub stencil: Option<Stencil>,
}

impl Depth<'_> {
    /// 深度の面の値が `stored` の画素に、深度 `new` の画素を描くか (一つ目) と、深度の面に書く値 (二つ目)。
    ///
    /// ステンシルは試験に落ちた画素でも書く。ステンシルがあれば、深度の下の 8 ビットは書かない (guest/ddzdraw.golden)。
    ///
    /// # 契約
    /// - 後: ステンシルが無ければ、通った画素だけが深度を書く @test(sake::guests ddzdraw::the_default_host_matches_windows)
    pub(super) fn tested(&self, new: u32, stored: u32) -> (bool, Option<u32>) {
        let value = self.format.stored(new, stored);
        let near = self.compare.holds(value, stored);
        let Some(stencil) = self.stencil else { return (near, (near && self.write).then_some(value)) };
        let [old, ..] = stored.to_le_bytes();
        let (passed, made) = stencil.applied(old, near);
        let depth = if passed && self.write { value } else { stored };
        (passed, Some((depth & !0xff) | u32::from(made)))
    }
}

/// 0 以上の単精度の整数部 (切り捨て)。0 以下と数でない値は 0、32 ビットに収まらない値は最大。
fn trunc_u32(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    truncate(value).map(u32::clamped).absent(Absent::OutOfRange, u32::MAX)
}

/// チャンネルをひとつ混ぜる: (src×fs + dst×fd) >> 8 で、255 に飽和する
/// (実機: d3d7blend.golden — zero-alpha でも描画先は 1 暗くなる。加算は切り詰めず飽和)。
fn blend_channel(src: u32, fs: u32, dst: u32, fd: u32) -> u32 {
    let mixed = src.saturating_mul(fs).saturating_add(dst.saturating_mul(fd)) >> 8;
    mixed.min(255)
}

/// ブレンドの有効な画素の書き戻し: 描画先を読み、形式の桁を左に詰めて広げ、チャンネルごとに
/// 混ぜて、上のビットを取る切り捨てで書き戻す。
fn blend_pixel(raw: u32, format: Format, blend: Blend, (r, g, b): (u32, u32, u32), a: u32) -> Option<u32> {
    let [dr, dg, db, _] = expand(format, raw)?;
    // 描画先のアルファは 255 とする (実機: d3d7blend.golden の destalpha — 565 の描画先で測定)
    let da = 255;
    // 色の因子 (SRCCOLOR・DESTCOLOR 系) はチャンネルごとに値が違う (d3d7blend.golden の srccolor)
    let (or, og, ob) = (
        blend_channel(r, blend.source.weight(a, da, r, dr), dr, blend.target.weight(a, da, r, dr)),
        blend_channel(g, blend.source.weight(a, da, g, dg), dg, blend.target.weight(a, da, g, dg)),
        blend_channel(b, blend.source.weight(a, da, b, db), db, blend.target.weight(a, da, b, db)),
    );
    pack(format, or, og, ob)
}

/// 8 ビットのチャンネルを面の形式の生の値に収める。桁は上のビットを取る (切り捨て)。
fn pack(format: Format, r: u32, g: u32, b: u32) -> Option<u32> {
    Some(format.masks()?.pack(Channels { red: r, green: g, blue: b }))
}

/// Clear の色 (0xAARRGGBB) を面の形式の生の値に直す。アルファは落ちる。
///
/// 実機 (d3d7blend.golden の r63dump で決定的): 565 では桁の上のビットを取る切り捨て — クリアした
/// (240,18,90) は 30/4/11 で入る (四捨五入なら赤は 29、桁の丸めなら緑は 5)。d3d7draw の測定値
/// (赤 8→1、緑 4→1、青 16→2) は切り捨てでも同じ。32 ビットでは桁はそのまま (kikizake color-7-rgb-32)。
#[must_use]
pub fn clear_raw(format: Format, color: u32) -> Option<u32> {
    // 桁の上のビットを取る切り捨て (実機: d3d7blend.golden — クリアした (240,18,90) は
    // 30/4/11 で入る。四捨五入なら赤は 29、桁の丸めなら緑は 5 になる)
    let [r, g, b] = Masks::RGB888.unpack(color, Widen::Zero);
    pack(format, u32::from(r), u32::from(g), u32::from(b))
}

/// 実機のソフトウェアラスタライザのディザの行列 (kikizake D3D7.DITHER)。
const DITHER: [[u32; 4]; 4] = [[15, 3, 12, 0], [7, 11, 4, 8], [13, 1, 14, 2], [5, 9, 6, 10]];

/// ディザの行列の、画素 `(x, y)` の値。
pub(super) const fn entry_of([x, y]: [u32; 2]) -> u32 {
    let [row0, row1, row2, row3] = DITHER;
    let [e0, e1, e2, e3] = match y & 3 {
        0 => row0,
        1 => row1,
        2 => row2,
        _ => row3,
    };
    match x & 3 {
        0 => e0,
        1 => e1,
        2 => e2,
        _ => e3,
    }
}

/// 8.8 のチャンネルを上限 `limit` の幅へ、画素の位置のディザで落とす。
fn dithered(word: u16, limit: u32, at: [u32; 2]) -> u32 {
    let scaled = u32::from(word).saturating_mul(limit.saturating_add(1));
    let bias = entry_of(at).saturating_mul(16).saturating_add(15).saturating_mul(256);
    (scaled.saturating_add(bias) >> 16).min(limit)
}

/// 画素の経路を通った色を、面の生の値にする。`dither` はディザを掛けるときの画素の位置。
pub(super) fn packed(format: Format, blend: Option<Blend>, old: u32, words: [u16; 4], dither: Option<[u32; 2]>) -> Option<u32> {
    let [b, g, r, a] = words.map(|word| u32::from(word >> 8));
    if let Some(blend) = blend {
        return blend_pixel(old, format, blend, (r, g, b), a);
    }
    let Some(at) = dither.filter(|_| format.bytes() == 2) else { return pack(format, r, g, b) };
    let [blue, green, red, _] = words;
    let masks = format.masks()?;
    let [top_red, top_green, top_blue] = masks.limits();
    Some(masks.join(Channels { red: dithered(red, top_red, at), green: dithered(green, top_green, at), blue: dithered(blue, top_blue, at) }))
}
