//! Direct3D 5・6 のビューポート・光のオブジェクトの計算: 視野の二つの形と、並びのたどり方、光の記述の受け付け。

use sake_num::Clamped;
use sake_save::Save;

/// ビューポートの視野。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Window {
    /// 描く範囲: 左・上・幅・高さ (画素)。
    #[save(1)]
    pub area: [u32; 4],
    /// 切り取る箱: 左・上・幅・高さ・最小の深度・最大の深度のビット (D3DVIEWPORT2)。
    #[save(2)]
    pub clip: [u32; 6],
}

/// 描く範囲の幅と高さを浮動小数点へ。描画先より大きい範囲は描画先を確かめるところで断るので、端で止めてよい。
fn span(value: u32) -> f32 {
    f32::from(u16::clamped(value))
}

impl Window {
    /// SetViewport (D3DVIEWPORT) の、範囲と目盛りから。幅・高さか目盛りが 0 なら `None`。
    ///
    /// 実機: 箱は原点を中心に置き、深度は 0 から 1 になる。渡した最大の x・y と深度の範囲は使わない (guest/d3d6view.golden の set1)。
    #[must_use]
    pub fn scaled(area: [u32; 4], scale: [u32; 2]) -> Option<Self> {
        let [_, _, width, height] = area;
        let [across, down] = scale.map(f32::from_bits);
        if width == 0 || height == 0 || across == 0.0 || down == 0.0 {
            return None;
        }
        let (wide, high) = (span(width) / across, span(height) / down);
        Some(Self { area, clip: [-wide / 2.0, high / 2.0, wide, high, 0.0, 1.0].map(f32::to_bits) })
    }

    /// SetViewport2 (D3DVIEWPORT2) の、範囲と箱から。箱の幅か高さが 0 か、深度の範囲が空なら `None`。
    #[must_use]
    pub fn boxed(area: [u32; 4], clip: [u32; 6]) -> Option<Self> {
        let [_, _, wide, high, near, far] = clip.map(f32::from_bits);
        if wide == 0.0 || high == 0.0 || near == far { None } else { Some(Self { area, clip }) }
    }

    /// GetViewport (D3DVIEWPORT) の、大きさの語より後の 10 語: 範囲、目盛り、箱の右の端と上の端、深度の 0 と 1。
    #[must_use]
    pub fn as_scaled(&self) -> [u32; 10] {
        let [x, y, width, height] = self.area;
        let [left, top, wide, high, _, _] = self.clip.map(f32::from_bits);
        let [a, b, c, d] = [span(width) / wide, span(height) / high, left + wide, top].map(f32::to_bits);
        [x, y, width, height, a, b, c, d, 0, 0x3f80_0000]
    }

    /// GetViewport2 (D3DVIEWPORT2) の、大きさの語より後の 10 語: 範囲と箱。
    #[must_use]
    pub const fn as_boxed(&self) -> [u32; 10] {
        let ([x, y, width, height], [a, b, c, d, e, f]) = (self.area, self.clip);
        [x, y, width, height, a, b, c, d, e, f]
    }
}

/// 範囲 `area` (左・上・幅・高さ) が、幅 `width`・高さ `height` の描画先に収まるか。
#[must_use]
pub fn fits(area: [u32; 4], width: u32, height: u32) -> bool {
    let [x, y, wide, high] = area;
    let within = |from: u32, size: u32, whole: u32| from.checked_add(size).is_some_and(|end| end <= whole);
    within(x, wide, width) && within(y, high, height)
}

/// 並び `listed` を、`flag` の求める方へたどった先 (NextViewport と NextLight)。尽きれば 0。旗が NEXT (1)・HEAD (2)・TAIL (4) の一つでないか、
/// NEXT の元が並びに無ければ `None`。
#[must_use]
pub fn walked(listed: &[u32], from: u32, flag: u32) -> Option<u32> {
    match flag {
        2 => Some(listed.first().copied().unwrap_or_default()),
        4 => Some(listed.last().copied().unwrap_or_default()),
        1 => {
            let mut rest = listed.iter().skip_while(|at| **at != from);
            rest.next()?;
            Some(rest.next().copied().unwrap_or_default())
        }
        _ => None,
    }
}

/// D3DLIGHT の語の数。
pub const LIGHT_WORDS: usize = 19;
/// D3DLIGHT2 の語の数。
pub const LIGHT2_WORDS: usize = 20;

/// 記述 `words` (先頭は大きさ) を光が受け取るか。種類は点・スポット・平行・平行点 (1 から 4) と、D3DLIGHT では 5 (GLSPOT)。
#[must_use]
pub fn light_accepted(words: &[u32]) -> bool {
    let last = match words.len() {
        LIGHT_WORDS => 5,
        LIGHT2_WORDS => 4,
        _ => return false,
    };
    words.get(1).is_some_and(|kind| (1..=last).contains(kind))
}

#[cfg(test)]
mod tests;
