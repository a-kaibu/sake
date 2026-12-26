//! テクスチャの標本: 段の選び方、外の座標の扱い、隣り合うテクセルの混ぜ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 段は 2×2 の画素の組ごとに一つ: 上の二画素の横の差と左の二画素の縦の差 (0 番の段のテクセルの単位) の、長い方の長さから
//!   [`math::level`] で決める。取り方の足す値と範囲を適用し、1/256 の端数で前後の段を混ぜる。
//! - 線形の標本は、座標のテクセルの単位から 0.5 を引いて 1/256 テクセルへ切り捨てる。
//! - 四つの 8 ビットのテクセルは、128 倍した整数を、縦、横、段の順に、差と端数の積の 1/256 を切り捨てながら混ぜる。
//!   他の形のテクセルと、最も近いテクセルを選んで段だけを混ぜる取り方は、1 を全てとする単精度で、同じ順に混ぜる。

use sake_save::Save;
use super::contents::Contents;
use super::math;
use super::paint::Slab;
use super::program::PARTS;
use super::run::{ACROSS, Lane, Level, NONE, Register};
use sake_num::{Absent, OrAbsent as _, host_len};
use crate::drawing::mixed_share;
use crate::fixed3d::{Block, texel};
use crate::single::trunc_i32;

/// 一つのテクセルと一つの段の分け方。
const STEPS: i32 = 256;

/// 四つの要素の値。
type Four<T> = [T; PARTS];

/// テクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Texels {
    /// 赤・緑・青・アルファの 8 ビット。
    #[save(1)]
    Rgba,
    /// 青・緑・赤・アルファの 8 ビット。
    #[save(2)]
    Bgra,
    /// アルファだけの 8 ビット。
    #[save(3)]
    Alpha,
    /// 赤だけの 16 ビット。
    #[save(4)]
    Word,
    /// 赤だけの単精度。
    #[save(5)]
    Single,
    /// 4×4 のテクセルの塊に縮めた並び。
    #[save(6)]
    Packed(#[save(1)] Block),
}

/// 標本するテクスチャ。
#[derive(Clone, Debug, Save)]
pub struct Texture {
    /// 資源の中身。
    #[save(1)]
    pub memory: Contents,
    /// テクセルの並び。
    #[save(2)]
    pub texels: Texels,
    /// 見える段の面。大きい順。
    #[save(3)]
    pub levels: Vec<Slab>,
}

/// 外の座標の扱い (D3D11_TEXTURE_ADDRESS_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Reach {
    /// 繰り返す。
    #[save(1)]
    Wrap,
    /// 折り返す。
    #[save(2)]
    Mirror,
    /// 端のテクセルで止める。
    #[save(3)]
    Clamp,
    /// 外は縁の色。
    #[save(4)]
    Border,
    /// 一度だけ折り返し、その外は端のテクセルで止める。
    #[save(5)]
    Once,
}

impl Reach {
    /// 番号 `word` の扱い。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None`
    /// - 後: D3D11_TEXTURE_ADDRESS_MODE の番号の扱い @kani(shading_reach_stays_inside)
    ///
    /// 篩型で絞らない: 番号はどの値でも (他は拒む)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Reach::Wrap,
            2 => Reach::Mirror,
            3 => Reach::Clamp,
            4 => Reach::Border,
            5 => Reach::Once,
            _ => return None,
        })
    }

    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 拒む: 縁の色を読む外の番号なら `None`
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @kani(shading_reach_stays_inside)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    pub(super) fn index(self, index: i32, len: u16) -> Option<u32> {
        let len = u32::from(len);
        if index >= 0 && index.unsigned_abs() < len {
            return Some(index.unsigned_abs());
        }
        let last = len.saturating_sub(1);
        // 0 の左の番号の、0 から数えた隔たり。
        let folded = if index < 0 { !index.cast_unsigned() } else { index.unsigned_abs() };
        match self {
            Reach::Wrap => {
                let rest = folded.checked_rem(len)?;
                Some(if index < 0 { last.saturating_sub(rest) } else { rest })
            }
            Reach::Mirror => {
                let rest = folded.checked_rem(len)?;
                let odd = folded.checked_div(len)? & 1 == 1;
                Some(if odd { last.saturating_sub(rest) } else { rest })
            }
            Reach::Clamp => Some(if index < 0 { 0 } else { last }),
            Reach::Border => None,
            Reach::Once => Some(folded.min(last)),
        }
    }
}

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Sampler {
    /// 縮めるとき、広げるとき、段の間で混ぜるか。
    #[save(1)]
    pub blends: [bool; 3],
    /// 横と縦の外の扱い。
    #[save(2)]
    pub reach: [Reach; 2],
    /// 段に足す値。
    #[save(3)]
    pub bias: f32,
    /// 段の範囲。
    #[save(4)]
    pub range: [f32; 2],
    /// 縁の色。
    #[save(5)]
    pub border: Four<f32>,
}

/// 混ぜる値の種類。
trait Mixed: Copy {
    /// `self` から `other` へ `share` / 256 だけ進めた値。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の混ぜ
    ///
    /// 篩型で絞らない: 割合と色はどの値でも (丸めは桁あふれしない広い型で行う)
    fn toward(self, other: Self, share: i32) -> Self;
}

impl Mixed for i32 {
    /// 差と端数の積の 1/256 を切り捨てる。
    ///
    /// # 契約
    /// - 後: 端数 0 なら `self` @test(texels_are_mixed_in_order)
    ///
    /// 篩型で絞らない: 値は 128 倍した 8 ビット (溢れは止める)
    fn toward(self, other: Self, share: i32) -> Self {
        self.saturating_add(other.saturating_sub(self).saturating_mul(share) >> 8)
    }
}

impl Mixed for f32 {
    /// 差に端数を掛けて足す。
    ///
    /// # 契約
    /// - 後: 端数 0 なら `self` @test(texels_are_mixed_in_order)
    ///
    /// 篩型で絞らない: 値はどの値でも
    fn toward(self, other: Self, share: i32) -> Self {
        self + (other - self) * (math::from_int(share) / 256.0)
    }
}

/// 四つの要素を一つずつ混ぜた値。
///
/// # 契約
/// - 後: 要素ごとの [`Mixed::toward`]
///
/// 篩型で絞らない: 端数はどの値でも
fn toward<T: Mixed>(mut from: Four<T>, to: Four<T>, share: i32) -> Four<T> {
    if share != 0 {
        for (from, to) in from.iter_mut().zip(to) {
            *from = from.toward(to, share);
        }
    }
    from
}

/// 値の床。
///
/// # 契約
/// - 後: `value` 以下の最大の整数。32 ビットに収まらなければ端、NaN は 0 @test(texels_are_mixed_in_order)
///
/// 篩型で絞らない: 値はどの値でも
const fn floor(value: f32) -> i32 {
    if value.is_nan() { 0 } else { trunc_i32(value.floor()) }
}

/// 選んだ段: 広げるか、段の番号、次の段へ混ぜる端数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Chosen {
    /// 元の大きさより広げるか。
    larger: bool,
    /// 段の番号。
    level: usize,
    /// 次の段へ混ぜる 1/256 の端数。
    share: i32,
}

impl Sampler {
    /// 1/256 の段 `lod` から選ぶ段。`count` は段の数。
    ///
    /// # 契約
    /// - 後: 足す値と範囲を適用した段。混ぜないなら一番近い段 @test(levels_stay_in_the_range)
    ///
    /// 篩型で絞らない: 値はどの値でも (範囲に収める)
    fn choose(&self, lod: f32, count: u16) -> Chosen {
        let [least, most] = self.range;
        let last = f32::from(count.saturating_sub(1));
        let lod = (lod + self.bias).max(least).min(most);
        let step = floor(lod.max(0.0).min(last) * 256.0);
        let [_, _, between] = self.blends;
        let (level, share) = if between { (step >> 8, step & 255) } else { (step.saturating_add(STEPS / 2) >> 8, 0) };
        Chosen { larger: lod <= 0.0, level: host_len(level.unsigned_abs()), share }
    }
}

/// 2×2 の画素の組の、座標 `at` の差から求めた段。`size` は 0 番の段の大きさ。
///
/// # 契約
/// - 後: 冒頭の規則の段。並びごとに同じ組は同じ値 @test(levels_stay_in_the_range) @test(sake::guests d3d11draw::the_default_host_matches_windows)
fn slopes(at: &Register, size: [f32; 2]) -> [f32; super::run::LANES] {
    let [u, v, _, _] = at;
    let mut made = [0.0; super::run::LANES];
    let value = |lane: &Lane, place: usize| f32::from_bits(lane.get(place).copied().absent(Absent::PastEnd, 0));
    for left in (0..ACROSS).step_by(2) {
        let (right, below) = (left.saturating_add(1), left.saturating_add(ACROSS));
        let square = |to: usize| {
            let [across, down] = [(u, size[0]), (v, size[1])].map(|(lane, size)| value(lane, to) * size - value(lane, left) * size);
            across * across + down * down
        };
        let steps = math::level(square(right).max(square(below)));
        for at in [left, right, below, below.saturating_add(1)] {
            if let Some(made) = made.get_mut(at) {
                *made = steps;
            }
        }
    }
    made
}

/// 開いたテクスチャの一つの段。
#[derive(Clone, Copy, Debug)]
struct Sheet<'a> {
    /// 資源のバイト。
    bytes: &'a [u8],
    /// 面。
    surface: Slab,
}

impl Sheet<'_> {
    /// `N` バイトのテクセル。
    ///
    /// # 契約
    /// - 後: 資源の外は 0 @test(texels_are_mixed_in_order)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は 0)
    fn texel<const N: usize>(&self, column: u32, row: u32) -> [u8; N] {
        let start = host_len(row).saturating_mul(self.surface.row).saturating_add(host_len(column).saturating_mul(N)).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|rest| rest.first_chunk::<N>()).copied().absent(Absent::PastEnd, [0; N])
    }

    /// 種類 `kind` の塊に縮めたテクセル。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファ。資源の外は 0 @test(packed_texels_are_read_from_their_blocks) @test(sake::guests d3d11packed::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は 0)
    fn packed(&self, kind: Block, column: u32, row: u32) -> [u8; 4] {
        let line = host_len(row / 4).saturating_mul(self.surface.row);
        let start = host_len(column / 4).saturating_mul(kind.size()).saturating_add(line).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|raw| texel(kind, raw, (row & 3) << 2 | column & 3)).absent(Absent::PastEnd, [0; 4])
    }

    /// 座標 (`u`, `v`) を、テクセルを読む `load` で標本する。`blends` は隣と混ぜるか。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の、一つの段の標本 @test(texels_are_mixed_in_order)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[inline]
    fn sample<T: Mixed, F: Fn(&Self, Option<(u32, u32)>) -> Four<T>>(&self, [u, v]: [f32; 2], blends: bool, reach: [Reach; 2], load: F) -> Four<T> {
        let Slab { width, height, .. } = self.surface;
        let [across, down] = reach;
        let (x, y) = (u * f32::from(width), v * f32::from(height));
        if !blends {
            return load(self, place(across.index(floor(x), width), down.index(floor(y), height)));
        }
        // 配列の `map` と `zip` は呼び出しが残って遅いので、四つのテクセルを一つずつ読む。
        let (x, y) = (floor((x - 0.5) * 256.0), floor((y - 0.5) * 256.0));
        let (left, right) = (across.index(x >> 8, width), across.index((x >> 8).saturating_add(1), width));
        let (top, bottom) = (down.index(y >> 8, height), down.index((y >> 8).saturating_add(1), height));
        let near = toward(load(self, place(left, top)), load(self, place(left, bottom)), y & 255);
        let far = toward(load(self, place(right, top)), load(self, place(right, bottom)), y & 255);
        toward(near, far, x & 255)
    }
}

/// 列と行の番号が両方在るときの、テクセルの位置。
///
/// # 契約
/// - 拒む: どちらかが縁の色なら `None`
/// - 後: (列, 行) @test(texels_are_mixed_in_order)
///
/// 篩型で絞らない: 番号はどの値でも (組にするだけ)
#[inline]
const fn place(column: Option<u32>, row: Option<u32>) -> Option<(u32, u32)> {
    match (column, row) {
        (Some(column), Some(row)) => Some((column, row)),
        _ => None,
    }
}

impl Texture {
    /// 今のバイト `bytes` を、座標 `at` で標本する。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の四つの要素。無い要素は 0・0・0・1、段が無ければ 0 @test(texels_are_mixed_in_order) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample(&self, bytes: &[u8], sampler: &Sampler, at: &Register, level: Level<'_>) -> Register {
        let mut made = [NONE; PARTS];
        let Some(first) = self.levels.first() else { return made };
        let lods = match level {
            Level::Slopes => slopes(at, [f32::from(first.width), f32::from(first.height)]),
            Level::Given(lods) => lods.map(f32::from_bits),
        };
        let count = self.levels.iter().fold(0, |count: u16, _| count.saturating_add(1));
        let [u, v, _, _] = at;
        let [red, green, blue, alpha] = &mut made;
        let into = red.iter_mut().zip(green).zip(blue.iter_mut().zip(alpha));
        for (((u, v), lod), ((red, green), (blue, alpha))) in u.iter().zip(v).zip(lods).zip(into) {
            let chosen = sampler.choose(lod, count);
            let value = self.lane(bytes, sampler, [*u, *v].map(f32::from_bits), chosen);
            [*red, *green, *blue, *alpha] = value.map(f32::to_bits);
        }
        made
    }

    /// 一つの座標の標本。
    ///
    /// # 契約
    /// - 後: [`Texture::sample`] の一つ @test(texels_are_mixed_in_order)
    fn lane(&self, bytes: &[u8], sampler: &Sampler, at: [f32; 2], chosen: Chosen) -> Four<f32> {
        let edge = sampler.border.map(super::output::byte);
        match self.texels {
            Texels::Rgba => self.bytes(bytes, sampler, at, chosen, |sheet, place| place.map(|(x, y)| sheet.texel(x, y)).absent(Absent::Omitted, edge)),
            Texels::Bgra => self.bytes(bytes, sampler, at, chosen, |sheet, place| {
                place.map(|(x, y)| {
                    let [blue, green, red, alpha] = sheet.texel(x, y);
                    [red, green, blue, alpha]
                }).absent(Absent::Omitted, edge)
            }),
            Texels::Packed(kind) => self.bytes(bytes, sampler, at, chosen, |sheet, place| place.map(|(x, y)| sheet.packed(kind, x, y)).absent(Absent::Omitted, edge)),
            Texels::Alpha => self.bytes(bytes, sampler, at, chosen, |sheet, place| {
                let [_, _, _, edge] = edge;
                let [alpha] = place.map(|(x, y)| sheet.texel(x, y)).absent(Absent::Omitted, [edge]);
                [0, 0, 0, alpha]
            }),
            Texels::Word => self.single(bytes, sampler, at, chosen, |sheet, x, y| f32::from(u16::from_le_bytes(sheet.texel(x, y))) / 65_535.0),
            Texels::Single => self.single(bytes, sampler, at, chosen, |sheet, x, y| f32::from_le_bytes(sheet.texel(x, y))),
        }
    }

    /// 四つの 8 ビットのテクセルを `load` で読む標本。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の整数で混ぜる。最も近いテクセルを線形の段で混ぜるときだけ、単精度で混ぜる @test(texels_are_mixed_in_order) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    fn bytes<F: Fn(&Sheet<'_>, Option<(u32, u32)>) -> Four<u8>>(&self, bytes: &[u8], sampler: &Sampler, at: [f32; 2], chosen: Chosen, load: F) -> Four<f32> {
        if sampler.blends == [false, false, true] {
            return self.mixed(bytes, sampler, at, chosen, |sheet, place| load(sheet, place).map(|part| f32::from(part) / 255.0));
        }
        self.mixed(bytes, sampler, at, chosen, |sheet, place| load(sheet, place).map(|part| i32::from(part) << 7)).map(share)
    }

    /// 赤だけのテクセルを `load` で読む標本。
    ///
    /// # 契約
    /// - 後: 緑と青は 0、アルファは 1 @test(texels_are_mixed_in_order)
    fn single<F: Fn(&Sheet<'_>, u32, u32) -> f32>(&self, bytes: &[u8], sampler: &Sampler, at: [f32; 2], chosen: Chosen, load: F) -> Four<f32> {
        let [edge, ..] = sampler.border;
        self.mixed(bytes, sampler, at, chosen, |sheet, place| [place.map(|(x, y)| load(sheet, x, y)).absent(Absent::Omitted, edge), 0.0, 0.0, 1.0])
    }

    /// 選んだ段と次の段の標本を混ぜた値。
    ///
    /// # 契約
    /// - 後: 端数が 0 なら一つの段の標本。無い段は一番小さい段 @test(texels_are_mixed_in_order)
    #[inline]
    fn mixed<T: Mixed, F: Fn(&Sheet<'_>, Option<(u32, u32)>) -> Four<T>>(&self, bytes: &[u8], sampler: &Sampler, at: [f32; 2], chosen: Chosen, load: F) -> Four<T> {
        let [smaller, larger, _] = sampler.blends;
        let blends = if chosen.larger { larger } else { smaller };
        let sheet = |level: usize| {
            let surface = self.levels.get(level).or(self.levels.last()).copied().absent(Absent::PastEnd, Slab { offset: 0, row: 0, width: 1, height: 1 });
            Sheet { bytes, surface }
        };
        let near = sheet(chosen.level).sample(at, blends, sampler.reach, &load);
        if chosen.share == 0 {
            return near;
        }
        toward(near, sheet(chosen.level.saturating_add(1)).sample(at, blends, sampler.reach, &load), chosen.share)
    }
}

/// 128 倍した 8 ビットの値の、1 を全てとする値。
///
/// # 契約
/// - 後: 0 から 1 @test(texels_are_mixed_in_order)
///
/// 篩型で絞らない: 値は 0 から 32640 (外は端)
fn share(value: i32) -> f32 {
    mixed_share(math::short(i64::from(value)))
}
