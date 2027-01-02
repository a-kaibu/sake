//! Direct3D 5・6 のビューポート・光のオブジェクトの計算: 視野の二つの形と、並びのたどり方、光の記述の受け付け。

use sake_num::{Absent, OrAbsent as _};
use sake_num::{Clamped, guid};
use sake_raster::geom::{Rect, Size};
use sake_save::Save;

/// ビューポートの視野。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Window {
    /// 描く範囲: 左・上・幅・高さ (画素)。
    pub area: [u32; 4],
    /// 切り取る箱: 左・上・幅・高さ・最小の深度・最大の深度のビット (D3DVIEWPORT2)。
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

    /// 切り取る座標から、箱の左下が 0、右上が 1 の座標への行列。箱が (-1, 1, 2, 2, 0, 1) なら Direct3D 7 の装置と同じ行列。
    #[must_use]
    #[rustfmt::skip]
    pub fn unit(&self) -> [f32; 16] {
        let [left, top, wide, high, near, far] = self.clip.map(f32::from_bits);
        let deep = far - near;
        [
            1.0 / wide, 0.0, 0.0, 0.0,
            0.0, 1.0 / high, 0.0, 0.0,
            0.0, 0.0, 1.0 / deep, 0.0,
            -left / wide, 1.0 - top / high, -near / deep, 1.0,
        ]
    }

    /// GetViewport2 (D3DVIEWPORT2) の、大きさの語より後の 10 語: 範囲と箱。
    #[must_use]
    pub const fn as_boxed(&self) -> [u32; 10] {
        let ([x, y, width, height], [a, b, c, d, e, f]) = (self.area, self.clip);
        [x, y, width, height, a, b, c, d, e, f]
    }
}

/// 範囲 `area` (左・上・幅・高さ) が、大きさ `target` の描画先に収まるか。
#[must_use]
pub fn fits(area: [u32; 4], target: Size<u32>) -> bool {
    let [x, y, wide, high] = area;
    let within = |from: u32, size: u32, whole: u32| from.checked_add(size).is_some_and(|end| end <= whole);
    within(x, wide, target.width) && within(y, high, target.height)
}

/// 並びのたどり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    /// 元。
    pub from: u32,
    /// 旗。
    pub flag: u32,
}

/// 並び `listed` をたどった先 (NextViewport と NextLight)。尽きれば 0。旗が NEXT (1)・HEAD (2)・TAIL (4) の一つでないか、
/// NEXT の元が並びに無ければ `None`。
#[must_use]
pub fn walked(listed: &[u32], Walk { from, flag }: Walk) -> Option<u32> {
    match flag {
        2 => Some(listed.first().copied().absent(Absent::Empty, 0)),
        4 => Some(listed.last().copied().absent(Absent::Empty, 0)),
        1 => {
            let mut rest = listed.iter().skip_while(|at| **at != from);
            rest.next()?;
            Some(rest.next().copied().absent(Absent::PastEnd, 0))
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

/// 0 から 1 の色の成分 (f32 のビット) を、255 倍して切り捨てる。範囲の外は端になる。
fn byte(value: u32) -> u8 {
    let scaled = f32::from_bits(value).clamp(0.0, 1.0) * 255.0;
    (0..=255u8).rev().find(|byte| f32::from(*byte) <= scaled).absent(Absent::OutOfRange, 0)
}

/// Direct3D 7 の材料の 17 語 (拡散・環境・鏡面・放射の色と、鏡面の強さ) は、D3DMATERIAL の 20 語の大きさの後ろ。
#[must_use]
pub fn material_words(words: &[u32; 20]) -> [u32; 17] {
    let mut out = [0; 17];
    for (slot, word) in out.iter_mut().zip(words.iter().skip(1)) {
        *slot = *word;
    }
    out
}

/// 背景として塗る色 (A8R8G8B8): 材料の拡散の色を 255 倍して切り捨てたもの (guest/d3d6draw.golden の clear)。
#[must_use]
pub fn material_fill(words: &[u32; 20]) -> u32 {
    let [_, red, green, blue, alpha, ..] = *words;
    let [red, green, blue, alpha] = [red, green, blue, alpha].map(byte);
    u32::from_be_bytes([alpha, red, green, blue])
}

/// D3DLIGHT・D3DLIGHT2 の語 (先頭は大きさ) を、Direct3D 7 の 26 語の形にしたもの。旧い記述の色は、拡散と鏡面の両方の色になり、環境の色は無い
/// (guest/d3d6draw.golden の light)。D3DLIGHT2_NO_SPECULAR の鏡面は黒。記述が決まっていないか、点いていない D3DLIGHT2 は `None`。
#[must_use]
pub fn lamp(words: &[u32]) -> Option<[u32; 26]> {
    const ACTIVE: u32 = 1;
    const NO_SPECULAR: u32 = 2;
    let flags = words.get(19).copied().absent(Absent::Omitted, ACTIVE);
    let (kind, rest) = words.get(1..)?.split_first()?;
    if flags & ACTIVE == 0 {
        return None;
    }
    let (color, placed) = rest.split_at_checked(4)?;
    let shine = if flags & NO_SPECULAR == 0 { color } else { &[0; 4] };
    let mut out = [0; 26];
    let filled = std::iter::once(kind).chain(color).chain(shine).chain(&[0; 4]).chain(placed);
    for (slot, word) in out.iter_mut().zip(filled) {
        *slot = *word;
    }
    Some(out)
}

/// IDirect3DMaterial の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum MaterialVersion {
    /// IDirect3DMaterial。
    First,
    /// IDirect3DMaterial2。
    Second,
    /// IDirect3DMaterial3。
    Third,
}

/// IDirect3DMaterial・2・3 の IID。
const MATERIALS: [(MaterialVersion, [u8; 16]); 3] = [
    (MaterialVersion::First, guid(0x4417C144_33AD_11CF_816F_0000C020156E)),
    (MaterialVersion::Second, guid(0x93281503_8CF8_11D0_89AB_00A0C9054129)),
    (MaterialVersion::Third, guid(0xCA9C46F4_D3C5_11D1_B75A_00600852B312)),
];

impl MaterialVersion {
    /// 材料の QueryInterface で IID `iid` を聞くと渡すインターフェイスの版。IUnknown は作った版によらず IDirect3DMaterial3 (guest/d3d6part.golden)。
    #[must_use]
    pub fn of_iid(iid: &[u8; 16]) -> Option<Self> {
        if *iid == IID_IUNKNOWN {
            return Some(Self::Third);
        }
        MATERIALS.iter().find(|(_, known)| known == iid).map(|(version, _)| *version)
    }
}

/// Direct3D 6 までの、装置の他の部品で、自分のインターフェイスしか持たない物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// ビューポート。
    Viewport,
    /// 光。
    Light,
    /// 実行バッファ。
    ExecuteBuffer,
}

/// IUnknown の IID。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IDirect3DViewport・2・3 の IID。
const VIEWPORTS: [[u8; 16]; 3] = [
    guid(0x4417C146_33AD_11CF_816F_0000C020156E),
    guid(0x93281500_8CF8_11D0_89AB_00A0C9054129),
    guid(0xB0AB3B61_33D7_11D1_A981_00C04FD7B174),
];
/// IDirect3DLight の IID。
const LIGHT: [u8; 16] = guid(0x4417C142_33AD_11CF_816F_0000C020156E);
/// IDirect3DExecuteBuffer の IID。
const EXECUTE_BUFFER: [u8; 16] = guid(0x4417C145_33AD_11CF_816F_0000C020156E);

impl Part {
    /// QueryInterface で IID `iid` を聞くと、自分を渡すか。どの版のビューポートも同じ番地で、光と実行バッファは版が一つ (guest/d3d6ask.golden・d3d1rest.golden)。
    #[must_use]
    pub fn answers(self, iid: &[u8; 16]) -> bool {
        *iid == IID_IUNKNOWN
            || match self {
                Self::Viewport => VIEWPORTS.contains(iid),
                Self::Light => *iid == LIGHT,
                Self::ExecuteBuffer => *iid == EXECUTE_BUFFER,
            }
    }
}

/// 範囲 `area` (左・上・幅・高さ) の左・上・右・下を、符号付きの座標で。
///
/// # 契約
/// - 後: 左と上はそのままの語、右と下は幅と高さを飽和して足した語 @test(sake_ddraw_core::view::tests::the_edges_of_a_view)
#[must_use]
pub const fn edges(area: [u32; 4]) -> Rect<i32> {
    let [x, y, width, height] = area;
    Rect { left: x.cast_signed(), top: y.cast_signed(), right: x.saturating_add(width).cast_signed(), bottom: y.saturating_add(height).cast_signed() }
}
/// IDirect3DViewport の Clear の旗 `flags` (描画先 1、深度 2、ほかの桁は無視) のうち、塗るもの。`zbuffer` は描画先に深度の面があるか。
///
/// # 契約
/// - 拒む: 描画先も深度も無い旗と、深度の面が無い時の深度と知らない桁だけの旗は `None` (E_INVALIDARG)
/// - 後: 深度の面が無ければ描画先の旗だけ @test(sake_ddraw_core::view::tests::depth_needs_a_depth_surface) @test(sake::guests d3d6odd::the_default_host_matches_windows)
#[must_use]
pub const fn viewport_cleared(flags: u32, zbuffer: bool) -> Option<u32> {
    let known = flags & 3;
    match (known, zbuffer) {
        (0, _) => None,
        (2, false) if flags != 2 => None,
        (_, true) => Some(known),
        (_, false) => Some(known & 1),
    }
}

#[cfg(test)]
mod tests;
