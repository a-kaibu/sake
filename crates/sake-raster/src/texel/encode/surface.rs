//! 塗りつぶしの色と深度のバイト列。

use super::*;

/// DXGI_FORMAT_R9G9B9E5_SHAREDEXP。
pub(in crate::texel) const SHARED: u32 = 0x43;

/// 色 `color` (赤・緑・青・アルファの語) の、形 `format` の一画素。
///
/// # 契約
/// - 拒む: 色の画素の形でなければ `None`
/// - 後: 画素のバイト列 @test(sake::guests d3d11clears::the_default_host_matches_windows)
#[must_use]
pub fn color(format: u32, color: [u32; 4]) -> Option<Vec<u8>> {
    let [r, g, b, _] = color;
    if format == SHARED {
        return Some(shared([r, g, b]).to_le_bytes().to_vec());
    }
    let code = |field: &Field| coded(field, field.channel.of(color));
    let fields = fields(format)?;
    let codes: Vec<(u32, u32)> = fields.iter().map(|field| (code(field), field.width)).collect();
    Some(packed(&codes, super::super::bytes(fields)))
}

/// 欄 `field` の、値の語 `bits` の値。
///
/// # 契約
/// - 後: 欄の書き方の値 @test(sake::guests d3d11clears::the_default_host_matches_windows)
fn coded(field: &Field, bits: u32) -> u32 {
    match field.coding {
        Coding::Single => single(bits),
        Coding::Half => half(bits),
        Coding::Small => small(bits, field.width),
        Coding::Unorm => unorm(bits, ones(field.width), Tie::Even),
        Coding::Srgb => srgb(bits, Tie::Up),
        Coding::Snorm => snorm(bits, field.width),
        Coding::Uint => uint(bits, field.width),
        Coding::Sint => sint(bits, field.width),
        Coding::Unused => 0,
    }
}

/// 描くときの欄の値。単精度はビットのまま、半精度は [`drawn_half`]、sRGB の真ん中の値は偶数へ丸める。
///
/// # 契約
/// - 後: 欄の書き方の値 @test(sake::guests d3d11writes::the_default_host_matches_windows)
fn drawing(field: &Field, bits: u32) -> u32 {
    match field.coding {
        Coding::Single => bits,
        Coding::Half => drawn_half(bits),
        Coding::Srgb => srgb(bits, Tie::Even),
        _ => coded(field, bits),
    }
}

/// DXGI_FORMAT_B8G8R8X8_UNORM。
const IGNORED_ALPHA: u32 = 0x58;

/// 画素のシェーダーが出した色 `source` を、形 `format` の画素 `line` の書く要素 `mask` の欄へ書く。
///
/// # 契約
/// - 後: 書かない要素の欄は変わらない。色の画素の形でなければ何も変えない @test(sake::guests d3d11writes::the_default_host_matches_windows)
pub fn drawn(format: u32, source: [u32; 4], mask: [bool; 4], line: &mut [u8]) {
    let Some(fields) = fields(format) else { return };
    let size = super::super::bytes(fields);
    let mut word = line.iter().take(size).rev().fold(0u128, |word, byte| word << 8 | u128::from(*byte));
    let mut at = 0u32;
    for field in fields {
        if field.channel.of(mask.map(u32::from)) != 0 {
            let room = u128::from(ones(field.width)).unbounded_shl(at);
            // 使わないアルファの欄には 0 を書く。
            let code = if format == IGNORED_ALPHA && field.channel == Channel::Alpha { 0 } else { drawing(field, field.channel.of(source)) };
            word = word & !room | u128::from(code).unbounded_shl(at);
        }
        at = at.saturating_add(field.width);
    }
    line.iter_mut().zip(word.to_le_bytes()).take(size).for_each(|(old, new)| *old = new);
}

/// 整数 `values` (赤・緑・青・アルファの語) の下の桁を、そのまま欄に置いた、形 `format` の一画素。
///
/// # 契約
/// - 拒む: 色の画素の形でなければ `None`
/// - 後: 画素のバイト列。R9G9B9E5_SHAREDEXP は 0 @test(sake::guests d3d11clears::the_default_host_matches_windows)
#[must_use]
pub fn raw(format: u32, values: [u32; 4]) -> Option<Vec<u8>> {
    if format == SHARED {
        return Some(vec![0; 4]);
    }
    let fields = fields(format)?;
    let codes: Vec<(u32, u32)> = fields.iter().map(|field| (field.channel.of(values) & ones(field.width), field.width)).collect();
    Some(packed(&codes, super::super::bytes(fields)))
}

/// ClearView の値の語を、ステンシルの 8 ビットの値にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、255 以上は 255、他は最も近い整数 (真ん中なら偶数) @test(sake::guests d3d11rects::the_default_host_matches_windows) @kani(d3d11_stencil_is_nearest)
#[must_use]
pub const fn stencil(bits: u32) -> u32 {
    /// 255.0 の語。
    const MOST: u32 = 0x437F_0000;
    if bits & SIGN != 0 || bits > INFINITY {
        return 0;
    }
    if bits >= MOST {
        return 255;
    }
    let (fraction, power) = parts(bits);
    if power >= 63 {
        return 0;
    }
    let [low, ..] = rounded(fraction, power, Tie::Even).to_le_bytes();
    u32::from_le_bytes([low, 0, 0, 0])
}

/// 塗りつぶせる深さの値か。
///
/// # 契約
/// - 後: 0 から 1 (負の 0 を含む) なら真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[must_use]
pub const fn depth_range(bits: u32) -> bool {
    bits <= ONE || bits == SIGN
}

/// 深さとステンシルの面を塗る値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cleared {
    /// 塗る方 (1 は深さ、2 はステンシル)。
    pub flags: u32,
    /// 深さの値の語。
    pub depth: u32,
    /// ステンシルの値。
    pub stencil: u32,
}

/// 塗る値 `Cleared` の、形 `format` の一画素と、書くビットの覆い。
///
/// # 契約
/// - 拒む: 深さの形でなければ `None`
/// - 後: 画素のバイト列と、書くビットが 1 の覆い @test(sake::guests d3d11use::the_default_host_matches_windows)
#[must_use]
pub fn depth(format: u32, Cleared { flags, depth: value, stencil }: Cleared) -> Option<(Vec<u8>, Vec<u8>)> {
    let stencil = stencil & 0xFF;
    let (near, far) = (if flags & 1 == 0 { 0 } else { u32::MAX }, if flags & 2 == 0 { 0 } else { u32::MAX });
    let pair = |a: u32, b: u32| a.to_le_bytes().into_iter().chain(b.to_le_bytes()).collect::<Vec<u8>>();
    Some(match format {
        0x14 => (pair(single(value), stencil), pair(near, far)),
        0x28 => (single(value).to_le_bytes().to_vec(), near.to_le_bytes().to_vec()),
        0x2D => (packed(&[(unorm(value, 0xFF_FFFF, Tie::Even), 24), (stencil, 8)], 4), packed(&[(near & 0xFF_FFFF, 24), (far & 0xFF, 8)], 4)),
        0x37 => (packed(&[(unorm(value, 0xFFFF, Tie::Even), 16)], 2), packed(&[(near, 16)], 2)),
        _ => return None,
    })
}
