//! テクスチャの標本: 段の選び方、外の座標の扱い、隣り合うテクセルの混ぜ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 段は 2×2 の画素の組ごとに一つ: 上の二画素の横の差と左の二画素の縦の差 (0 番の段のテクセルの単位) の、長い方の長さから
//!   [`math::level`] で決める。取り方の足す値と範囲を適用し、1/256 の端数で前後の段を混ぜる。
//! - 線形の標本は、座標のテクセルの単位から 0.5 を引いて 1/256 テクセルへ切り捨てる。
//! - 四つの 8 ビットのテクセルは、128 倍した整数を、縦、横、段の順に、差と端数の積の 1/256 を切り捨てながら混ぜる。
//!   他の形のテクセルと、最も近いテクセルを選んで段だけを混ぜる取り方は、1 を全てとする単精度で、同じ順に混ぜる。
//! - 単精度の混ぜの一つの演算は、x86 の SSE を非正規化数を 0 にする設定で動かしたもの ([`arithmetic`])。面の中の縦と横の混ぜは端数が 0 でも
//!   計算し、テクセルが一つしか無い向きは混ぜない。段の混ぜは端数が 0 なら飛ばす (guest/d3d11texels.golden の special・grid・column・lone)。

mod mixing;
mod sheet;
mod stretched;
pub(in crate::shading) mod wide;

pub(in crate::shading) use self::sheet::Sheet;
pub(in crate::shading) use self::mixing::Mixed;
use self::mixing::toward;

mod kinds;

pub use self::kinds::{Octets, Reduction, Surfaces, Texels, Texture, Reach, Sampler, Wide};
pub(in crate::shading) use self::kinds::Stack;

mod volume;

mod cube;
pub(in crate::shading) use self::cube::Face;

use sake_save::Save;
use super::contents::Contents;
use super::math;
use super::output::Compare;
use super::paint::Slab;
use super::program::PARTS;
use super::run::{ACROSS, Lane, Level, NONE, Register};
use sake_num::{Absent, Clamped as _, OrAbsent as _, host_len};
use crate::drawing::mixed_share;
use crate::fixed3d::{Block, texel};
use crate::single::trunc_i32;

/// 一つのテクセルと一つの段の分け方。
const STEPS: i32 = 256;

/// 四つの要素の値。
type Four<T> = [T; PARTS];

/// 値の床。
///
/// # 契約
/// - 後: `value` 以下の最大の整数。32 ビットに収まらなければ端、NaN は 0 @test(texels_are_mixed_in_order)
const fn floor(value: f32) -> i32 {
    if value.is_nan() { 0 } else { trunc_i32(value.floor()) }
}

/// 標本する所: 真ん中の座標と、引き伸ばした向きの跡。
#[derive(Clone, Copy, Debug)]
struct Spot<'a> {
    /// 読む段の並び。
    stack: Stack<'a>,
    /// 座標。
    at: [f32; 2],
    /// 異方性の取り方の跡。
    found: Option<stretched::Footprint>,
}

/// 比べる標本の相手。
#[derive(Clone, Copy, Debug)]
struct Against {
    /// 比べ方。
    compare: Compare,
    /// 基準の値。
    reference: f32,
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
fn slopes(at: &Register, size: [f32; 3]) -> [f32; super::run::LANES] {
    let [u, v, w, _] = at;
    let mut made = [0.0; super::run::LANES];
    let value = |lane: &Lane, place: usize| f32::from_bits(lane.get(place).copied().absent(Absent::PastEnd, 0));
    for left in (0..ACROSS).step_by(2) {
        let (right, below) = (left.saturating_add(1), left.saturating_add(ACROSS));
        let square = |to: usize| {
            let [across, down, deep] = [(u, size[0]), (v, size[1]), (w, size[2])].map(|(lane, size)| if size == 0.0 { 0.0 } else { value(lane, to) * size - value(lane, left) * size });
            across * across + down * down + deep * deep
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

impl Texture {
    /// 今のバイト `bytes` を、座標 `at` で標本する。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の四つの要素。無い要素は 0・0・0・1、段が無ければ 0 @test(texels_are_mixed_in_order) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample(&self, bytes: &[u8], sampler: &Sampler, at: &Register, level: Level<'_>, reference: Option<&Lane>) -> Register {
        let mut made = [NONE; PARTS];
        let Some(first) = self.surfaces.first() else { return made };
        // 2D の三つ目の座標は枚の番号で、段の選び方に入れない。
        let deep = self.surfaces.depth().map(|depth| f32::from(u16::clamped(depth))).absent(Absent::Omitted, 0.0);
        let lods = match level {
            // 立方体の暗黙の段は向きの差から決める。
            Level::Slopes if matches!(self.surfaces, Surfaces::Cube(..)) => cube::slopes(at, f32::from(first.width)),
            Level::Slopes => slopes(at, [f32::from(first.width), f32::from(first.height), deep]),
            // 渡した段は、足す値を足す前に 1/256 の最も近い値にする (guest/d3d11volume.golden の flat_。足す値は切り捨て)。
            Level::Given(lods) => lods.map(|lod| (f32::from_bits(lod) * 256.0 + 0.5).floor() / 256.0),
        };
        let count = u16::clamped(self.surfaces.count());
        let [u, v, w, _] = at;
        let footprints = match level {
            Level::Slopes if sampler.anisotropy > 1 => Some(stretched::footprints(at, [f32::from(first.width), f32::from(first.height)], sampler.anisotropy)),
            Level::Slopes | Level::Given(_) => None,
        };
        let [red, green, blue, alpha] = &mut made;
        let into = red.iter_mut().zip(green).zip(blue.iter_mut().zip(alpha));
        for (lane, ((((u, v), w), lod), ((red, green), (blue, alpha)))) in u.iter().zip(v).zip(w).zip(lods).zip(into).enumerate() {
            let (stack, at) = self.surfaces.spot([*u, *v, *w].map(f32::from_bits));
            let found = footprints.and_then(|found| found.get(lane).copied());
            let chosen = sampler.choose(match found {
                Some(found) => found.lod,
                None => lod,
            }, count);
            let spot = Spot { stack, at, found };
            let value = match (sampler.reduction, reference.and_then(|reference| reference.get(lane).copied())) {
                (Reduction::Compare(compare), Some(word)) => self.compared(bytes, sampler, spot, chosen, Against { compare, reference: f32::from_bits(word) }),
                _ => self.lane(bytes, sampler, spot, chosen),
            };
            [*red, *green, *blue, *alpha] = value.map(f32::to_bits);
        }
        made
    }

    /// 一つの座標 `at` の、1/256 の段 `lod` の標本。
    ///
    /// # 契約
    /// - 後: [`Texture::sample`] に同じ座標と段を渡した一つの画素の値 @test(chains_are_sampled_by_their_levels)
    pub(in crate::shading) fn point(&self, bytes: &[u8], sampler: &Sampler, at: [f32; 2], lod: f32) -> Four<f32> {
        let count = u16::clamped(self.surfaces.count());
        let [u, v] = at;
        let (stack, at) = self.surfaces.spot([u, v, 0.0]);
        self.lane(bytes, sampler, Spot { stack, at, found: None }, sampler.choose(lod, count))
    }

    /// 一つの座標の標本。
    ///
    /// # 契約
    /// - 後: [`Texture::sample`] の一つ @test(texels_are_mixed_in_order)
    fn lane(&self, bytes: &[u8], sampler: &Sampler, at: Spot, chosen: Chosen) -> Four<f32> {
        let cut = self.truncates;
        if let Stack::Cube(kind, faces, face) = at.stack {
            return cube::sample(bytes, (kind, faces, face), at.at, sampler, chosen, cut);
        }
        let edge = wide::filled(self.texels.present(), sampler.border);
        // 小さい値か大きい値を選ぶ取り方は、8 ビットの形でも単精度の値で選び、縁の色を 8 ビットに丸めない (guest/d3d11compare.golden)。
        let picked = matches!(sampler.reduction, Reduction::Minimum | Reduction::Maximum);
        match self.texels {
            Texels::Wide(kind) => Self::mixed(bytes, sampler, at, chosen, |sheet, place| place.map(|(x, y)| sheet.wide(kind, x, y)).absent(Absent::Omitted, edge)),
            Texels::Octets(octets) if picked || (octets.narrow() && !sampler.smooth(chosen)) => Self::mixed(bytes, sampler, at, chosen, |sheet, place| {
                place.map(|(x, y)| sheet.octets(octets, x, y).map(|part| f32::from(part) / 255.0)).absent(Absent::Omitted, edge)
            }),
            Texels::Octets(Octets::Rgba) => {
                let edge = edge.map(super::output::byte);
                Self::bytes(bytes, (sampler, cut), at, chosen, |sheet, place| place.map(|(x, y)| sheet.texel(x, y)).absent(Absent::Omitted, edge))
            }
            Texels::Octets(octets) => {
                let edge = edge.map(super::output::byte);
                Self::bytes(bytes, (sampler, cut), at, chosen, |sheet, place| place.map(|(x, y)| sheet.octets(octets, x, y)).absent(Absent::Omitted, edge))
            }
            Texels::Packed(kind) if picked => Self::mixed(bytes, sampler, at, chosen, |sheet, place| {
                place.map(|(x, y)| sheet.packed(kind, x, y).map(|part| f32::from(part) / 255.0)).absent(Absent::Omitted, edge)
            }),
            Texels::Packed(kind) => {
                let edge = edge.map(super::output::byte);
                Self::bytes(bytes, (sampler, cut), at, chosen, |sheet, place| place.map(|(x, y)| sheet.packed(kind, x, y)).absent(Absent::Omitted, edge))
            }
        }
    }

    /// 一つの座標の、比べる標本。四つの要素は同じ値。
    ///
    /// # 契約
    /// - 後: テクセルの赤を基準と比べた 0 か 1 を、色の標本と同じ重みで混ぜた値 @test(sake::guests d3d11compare::the_default_host_matches_windows)
    fn compared(&self, bytes: &[u8], sampler: &Sampler, at: Spot, chosen: Chosen, against: Against) -> Four<f32> {
        let kind = match self.texels {
            Texels::Wide(kind) => kind,
            Texels::Octets(_) | Texels::Packed(_) => return [0.0; PARTS],
        };
        let Against { compare, reference } = against;
        // UNORM の形では、基準の値も同じ範囲に切り詰める。
        let reference = match kind {
            Wide::Word1 | Wide::Deep24 if reference.is_nan() => 0.0,
            Wide::Word1 | Wide::Deep24 => reference.clamp(0.0, 1.0),
            Wide::Single1 | Wide::Single2 | Wide::Single4 | Wide::Half1 | Wide::Half2 | Wide::Half4 | Wide::Word2 | Wide::Word4 | Wide::Ten | Wide::SrgbRgba | Wide::SrgbBgra | Wide::DeepSingle => reference,
        };
        let [edge, ..] = sampler.border;
        Self::mixed(bytes, sampler, at, chosen, |sheet, place| {
            let texel = place.map(|(x, y)| sheet.wide(kind, x, y)[0]).absent(Absent::Omitted, edge);
            [if compare.holds(reference, texel) { 1.0f32 } else { 0.0 }; PARTS]
        })
    }

    /// 四つの 8 ビットのテクセルを `load` で読む標本。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の整数で混ぜる。最も近いテクセルを線形の段で混ぜるときだけ、単精度で混ぜる @test(texels_are_mixed_in_order) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    fn bytes<F: Fn(&Sheet<'_>, Option<(u32, u32)>) -> Four<u8>>(bytes: &[u8], (sampler, cut): (&Sampler, bool), at: Spot, chosen: Chosen, load: F) -> Four<f32> {
        if sampler.blends == [false, false, true] {
            return Self::mixed(bytes, sampler, at, chosen, |sheet, place| load(sheet, place).map(|part| f32::from(part) / 255.0));
        }
        Self::mixed(bytes, sampler, at, chosen, |sheet, place| load(sheet, place).map(|part| i32::from(part) << 7)).map(|mixed| share(if cut { mixed >> 7 << 7 } else { mixed }))
    }

    /// 選んだ段と次の段の標本を混ぜた値。
    ///
    /// # 契約
    /// - 後: 端数が 0 なら一つの段の標本。無い段は一番小さい段 @test(texels_are_mixed_in_order)
    #[inline]
    fn mixed<T: Mixed, F: Fn(&Sheet<'_>, Option<(u32, u32)>) -> Four<T>>(bytes: &[u8], sampler: &Sampler, Spot { stack, at, found }: Spot, chosen: Chosen, load: F) -> Four<T> {
        let blends = sampler.smooth(chosen);
        let level = |level: usize| {
            let flat = |surface: Option<Slab>| Sheet { bytes, surface: surface.absent(Absent::PastEnd, Slab { offset: 0, row: 0, width: 1, height: 1 }) };
            let levels = match stack {
                Stack::Flat(levels) => levels,
                Stack::Deep(levels, depth) => return volume::sample(bytes, levels.get(level).or(levels.last()).map(Vec::as_slice).absent(Absent::PastEnd, &[]), depth, at, blends, sampler, &load),
                // 立方体は `lane` が先に分ける。
                Stack::Cube(_, faces, face) => faces.get(face.index()).map(Vec::as_slice).absent(Absent::PastEnd, &[]),
            };
            let sheet = flat(levels.get(level).or(levels.last()).copied());
            match &found {
                Some(found) => found.gathered(sampler.reduction, [f32::from(sheet.surface.width), f32::from(sheet.surface.height)], at, |at| sheet.sample(at, blends, sampler, &load)),
                None => sheet.sample(at, blends, sampler, &load),
            }
        };
        let near = level(chosen.level);
        if chosen.share == 0 {
            return near;
        }
        toward(sampler.reduction, near, level(chosen.level.saturating_add(1)), chosen.share)
    }
}

/// 128 倍した 8 ビットの値の、1 を全てとする値。
///
/// # 契約
/// - 後: 0 から 1 @test(texels_are_mixed_in_order)
fn share(value: i32) -> f32 {
    mixed_share(math::short(i64::from(value)))
}
