//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) の説明の直し方。
//!
//! 実機 (guest/d3d11make.golden): 使わない欄は決まった値に直す。

use sake_num::{Absent, OrAbsent as _};
use super::describe::Refused;
use sake_save::Save;

/// 状態の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Class {
    /// ID3D11BlendState1。
    #[save(1)]
    Blend,
    /// ID3D11DepthStencilState。
    #[save(2)]
    Depth,
    /// ID3D11RasterizerState1。
    #[save(3)]
    Raster,
    /// ID3D11SamplerState。
    #[save(4)]
    Sampler,
}

/// 混ぜ方の一つの描く先 (D3D11_RENDER_TARGET_BLEND_DESC1 の語)。
type Target = [u32; 10];

/// D3D11_LOGIC_OP_NOOP。
const NOOP: u32 = 4;

/// D3D11_BLEND の番号か (`alpha` なら、色の係数を除く)。
///
/// # 契約
/// - 後: 1 から 19 のうち 12 と 13 を除いた番号なら真。アルファの欄は 3・4・9・10・16・17 も除く @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn factor(value: u32, alpha: bool) -> bool {
    matches!(value, 1..=11 | 14..=19) && !(alpha && matches!(value, 3 | 4 | 9 | 10 | 16 | 17))
}

/// 混ぜ方の一つの描く先を確かめて直す。
///
/// # 契約
/// - 拒む: 混ぜるときの誤った係数か演算、15 より大きい書く色と論理の演算、混ぜることと論理の演算の両方は `Bad`
/// - 後: 論理の演算をする描く先は係数を既定にした値で旗は 1 @test(sake::guests d3d11logic::the_default_host_matches_windows)
/// - 後: 混ぜない描く先は {0, 0, ONE, ZERO, ADD, ONE, ZERO, ADD, NOOP, 書く色}、混ぜる描く先は旗を 1 にした値 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
const fn target(desc: Target) -> Result<Target, Refused> {
    let [enable, logic, from, to, op, from_alpha, to_alpha, op_alpha, bitwise, mask] = desc;
    if mask > 15 {
        return Err(Refused::Bad);
    }
    if logic != 0 {
        return if enable != 0 || bitwise > 15 { Err(Refused::Bad) } else { Ok([0, 1, 2, 1, 1, 2, 1, 1, bitwise, mask]) };
    }
    if enable == 0 {
        return Ok([0, 0, 2, 1, 1, 2, 1, 1, NOOP, mask]);
    }
    let known = factor(from, false) && factor(to, false) && factor(from_alpha, true) && factor(to_alpha, true) && matches!(op, 1..=5) && matches!(op_alpha, 1..=5);
    if known { Ok([1, 0, from, to, op, from_alpha, to_alpha, op_alpha, NOOP, mask]) } else { Err(Refused::Bad) }
}

/// 混ぜ方の説明 (版 1 の 82 語) を直す。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、描く先ごとに分けるときの論理の演算は `Bad`
/// - 後: 二つの旗は 0 か 1。描く先ごとに分けないなら全ての描く先が一つ目と同じ @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn blended(coverage: u32, independent: u32, targets: &[Target; 8]) -> Result<Vec<u32>, Refused> {
    let apart = independent != 0;
    if apart && targets.iter().any(|[_, logic, ..]| *logic != 0) {
        return Err(Refused::Bad);
    }
    let mut desc = vec![u32::from(coverage != 0), u32::from(apart)];
    let [first, ..] = targets;
    for each in targets {
        desc.extend(target(if apart { *each } else { *first })?);
    }
    Ok(desc)
}

/// D3D11_COMPARISON_FUNC の番号か。
///
/// # 契約
/// - 後: 1 から 8 なら真 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn comparison(value: u32) -> bool {
    matches!(value, 1..=8)
}

/// 深さとステンシルの説明の 13 語を直す。
///
/// # 契約
/// - 拒む: 使う欄の誤った番号は `Bad`
/// - 後: 深さを使わなければ {0, 1, LESS} でステンシルの深さの失敗の操作は KEEP、ステンシルを使わなければ {0, 0xFFFF, KEEP・KEEP・KEEP・ALWAYS の二組} @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn depth(desc: [u32; 13]) -> Result<Vec<u32>, Refused> {
    let [enable, write, func, stencil, masks, a0, a1, a2, a3, b0, b1, b2, b3] = desc;
    let faces = [a0, a1, a2, a3, b0, b1, b2, b3];
    if enable != 0 && (write > 1 || !comparison(func)) {
        return Err(Refused::Bad);
    }
    if stencil != 0 && !faces.iter().all(|value| comparison(*value)) {
        return Err(Refused::Bad);
    }
    let mut words = if enable == 0 { vec![0, 1, 2] } else { vec![1, write, func] };
    if stencil == 0 {
        words.extend([0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8]);
    } else {
        // 深さを使わなければ、深さの失敗の時の操作は KEEP。
        let shallow = |[fail, depth_fail, pass, func]: [u32; 4]| [fail, if enable == 0 { 1 } else { depth_fail }, pass, func];
        words.extend([1, masks & 0xFFFF]);
        words.extend(shallow([a0, a1, a2, a3]));
        words.extend(shallow([b0, b1, b2, b3]));
    }
    Ok(words)
}

/// 塗り方の説明 (版 1 の 11 語) を直す。
///
/// # 契約
/// - 拒む: 誤った塗り方か裏の消し方か、0・1・4・8・16 でない強いる標本の数は `Bad`
/// - 後: 真偽の欄は 0 か 1 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn raster(desc: [u32; 11]) -> Result<Vec<u32>, Refused> {
    let [fill, cull, front, bias, clamp, slope, clip, scissor, multisample, line, forced] = desc;
    if !matches!(fill, 2 | 3) || !matches!(cull, 1..=3) {
        return Err(Refused::Bad);
    }
    if !matches!(forced, 0 | 1 | 4 | 8 | 16) {
        return Err(Refused::Bad);
    }
    let flag = |value: u32| u32::from(value != 0);
    Ok(vec![fill, cull, flag(front), bias, clamp, slope, flag(clip), flag(scissor), flag(multisample), flag(line), forced])
}

/// 塗り方の説明の 12 語 (版 2) を直す。保守的な塗り方 (最後の語) は 0 か 1 で、1 のときだけ後ろに持つ
/// (持たない状態は版 0・版 1 で作った物と同じ)。
///
/// # 契約
/// - 拒む: [`raster`] の拒むものと、0 か 1 でない保守的な塗り方
/// - 後: 直した 11 語で、保守的なら 12 語目が 1 @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn raster2(words: [u32; 12]) -> Result<Vec<u32>, Refused> {
    let [fill, cull, front, bias, clamp, slope, clip, scissor, multisample, line, forced, conservative] = words;
    let mut desc = raster([fill, cull, front, bias, clamp, slope, clip, scissor, multisample, line, forced])?;
    match conservative {
        0 => {}
        1 => desc.push(1),
        _ => return Err(Refused::Bad),
    }
    Ok(desc)
}

/// D3D11_FILTER の番号か。
///
/// # 契約
/// - 後: 点と線の 8 通りと非等方を、そのまま・比べる・最小・最大の 4 組に並べた番号なら真 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn filter(value: u32) -> bool {
    value < 0x200 && matches!(value & 0x7F, 0 | 1 | 4 | 5 | 0x10 | 0x11 | 0x14 | 0x15 | 0x55)
}

/// 標本の取り方の説明の 13 語を直す。
///
/// # 契約
/// - 拒む: 使う欄の誤った番号は `Bad`
/// - 後: 非等方でなければ非等方の度は 0、比べなければ比べ方は 1、縁を使わなければ縁の色は 0 @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn sampler(desc: [u32; 13]) -> Result<Vec<u32>, Refused> {
    let [kind, u, v, w, bias, anisotropy, func, r, g, b, a, least, most] = desc;
    let addresses = [u, v, w];
    let anisotropic = kind & 0x55 == 0x55;
    let compares = kind & 0x180 == 0x80;
    if !filter(kind) || !addresses.iter().all(|address| matches!(address, 1..=5)) || (anisotropic && !matches!(anisotropy, 1..=16)) || (compares && !comparison(func)) {
        return Err(Refused::Bad);
    }
    let [r, g, b, a] = if addresses.contains(&4) { [r, g, b, a] } else { [0; 4] };
    let anisotropy = if anisotropic { anisotropy } else { 0 };
    Ok(vec![kind, u, v, w, bias, anisotropy, if compares { func } else { 1 }, r, g, b, a, least, most])
}

/// 版 0 の描く先の 8 語を版 1 の 10 語にする。
///
/// # 契約
/// - 後: 論理の演算の無い、同じ混ぜ方 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べ替えるだけ)
const fn widened(desc: [u32; 8]) -> Target {
    let [enable, from, to, op, from_alpha, to_alpha, op_alpha, mask] = desc;
    [enable, 0, from, to, op, from_alpha, to_alpha, op_alpha, NOOP, mask]
}

/// `words` の `at` 番目の描く先の `N` 語。
fn slot<const N: usize>(words: &[u32], at: usize) -> [u32; N] {
    let start = at.saturating_mul(N).saturating_add(2);
    core::array::from_fn(|word| words.get(start.saturating_add(word)).copied().absent(Absent::PastEnd, 0))
}

/// 混ぜ方の書く色の語の、使う下のバイト (後ろの 3 バイトは詰め物)。
fn padded<const N: usize>(mut desc: [u32; N]) -> [u32; N] {
    if let Some(mask) = desc.last_mut() {
        *mask &= 0xFF;
    }
    desc
}

/// 混ぜ方の版 0 の説明 (D3D11_BLEND_DESC の 66 語) を、版 1 の 82 語に直す。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 論理の演算の無い [`blend1`] と同じ答え @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn blend(desc: &[u32; 66]) -> Result<Vec<u32>, Refused> {
    blended(desc[0], desc[1], &core::array::from_fn(|at| widened(padded(slot::<8>(desc, at)))))
}

/// 混ぜ方の版 1 の説明 (D3D11_BLEND_DESC1 の 82 語) を直す。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 二つの旗は 0 か 1。描く先ごとに分けないなら全ての描く先が一つ目と同じ @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn blend1(desc: &[u32; 82]) -> Result<Vec<u32>, Refused> {
    blended(desc[0], desc[1], &core::array::from_fn(|at| padded(slot::<10>(desc, at))))
}

/// D3D10_BLEND_DESC の 17 語 (被覆・描く先 8 個の有効・共通の混ぜ方 6 語・書く色 8 バイト) を、版 1 の 82 語に直す。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 有効か書く色が描く先で異なれば分ける。有効でない描く先は混ぜ方が決まった値 @test(sake::guests d3d10state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn blend10(desc: &[u32; 17]) -> Result<Vec<u32>, Refused> {
    let [coverage, e0, e1, e2, e3, e4, e5, e6, e7, from, to, op, from_alpha, to_alpha, op_alpha, low, high] = *desc;
    let masks = (u64::from(high) << 32) | u64::from(low);
    let mut targets: [Target; 8] = [[0; 10]; 8];
    for ((target, enable), mask) in targets.iter_mut().zip([e0, e1, e2, e3, e4, e5, e6, e7]).zip(masks.to_le_bytes()) {
        *target = [u32::from(enable != 0), 0, from, to, op, from_alpha, to_alpha, op_alpha, NOOP, u32::from(mask)];
    }
    let [first, ..] = targets;
    blended(coverage, u32::from(targets.iter().any(|each| *each != first)), &targets)
}

/// 版 1 の 82 語の説明の、D3D10_BLEND_DESC の 17 語。混ぜ方の 6 語は有効な最初の描く先のもの (どれも有効でなければ一つ目)。
///
/// # 契約
/// - 後: 書く色は描く先ごとの 1 バイト @test(sake::guests d3d10state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べ替えるだけ)
#[must_use]
pub fn described10(desc: &[u32]) -> [u32; 17] {
    let targets: [Target; 8] = core::array::from_fn(|at| slot::<10>(desc, at));
    let [first, ..] = targets;
    let [_, _, from, to, op, from_alpha, to_alpha, op_alpha, _, _] = targets.into_iter().find(|[enable, ..]| *enable != 0).absent(Absent::NotFound, first);
    let [e0, e1, e2, e3, e4, e5, e6, e7] = targets.map(|[enable, ..]| enable);
    let masks = targets.map(|[.., mask]| mask.to_le_bytes()[0]);
    let [m0, m1, m2, m3, m4, m5, m6, m7] = masks;
    let coverage = desc.first().copied().absent(Absent::PastEnd, 0);
    [coverage, e0, e1, e2, e3, e4, e5, e6, e7, from, to, op, from_alpha, to_alpha, op_alpha, u32::from_le_bytes([m0, m1, m2, m3]), u32::from_le_bytes([m4, m5, m6, m7])]
}

/// 版 1 の 82 語の説明の、D3D10_BLEND_DESC1 の 66 語 (論理の演算の 2 語を除く)。
///
/// # 契約
/// - 後: 描く先ごとに 8 語 @test(sake::guests d3d10state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べ替えるだけ)
#[must_use]
pub fn described101(desc: &[u32]) -> Vec<u32> {
    let [coverage, apart] = [0, 1].map(|at: usize| desc.get(at).copied().absent(Absent::PastEnd, 0));
    let mut words = vec![coverage, apart];
    for at in 0..8 {
        let [enable, _, from, to, op, from_alpha, to_alpha, op_alpha, _, mask] = slot::<10>(desc, at);
        words.extend([enable, from, to, op, from_alpha, to_alpha, op_alpha, mask]);
    }
    words
}

#[cfg(test)]
mod tests;
