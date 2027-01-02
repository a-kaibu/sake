//! 一つの描く命令 ([`Draw`]) を WGSL で描くためのモジュールと、それが読むバッファ。
//!
//! 頂点シェーダーと三角形の切り分けは CPU でする。GPU は 2×2 の画素の組を一つの呼び出しが受け持ち、三角形の順に覆い、深さの試し、画素
//! シェーダー、混ぜを進めるので、三角形の順の結果は CPU と同じになる。覆う列は CPU が行ごとに求めて置く。
//!
//! `frame` の並び: 先頭の [`HEADER`] 語 (0、色の行の語の数、色の並び、深さの形、深さの行の語の数、混ぜ 4、係数 4、試し 4、裏が表か、
//! 収める深さ 2、左上の組の位置 2、組の数 2、三角形の数、値の平面の数、三角形の記録の始まり)、三角形の記録 (時計回りか、逆数の平面が
//! 在るか、逆数の平面 3、深さの平面 3、初めの行、行の数、行の始まり、値の平面 3 ずつ)、行ごとの列の範囲 (始まり | 終わり << 16)。

use core::fmt::Write as _;
use std::ops::Range;

use sake_num::{Absent, Clamped as _, OrAbsent as _, host_len, len64};

use super::super::math::short;
use super::super::mesh::Face;
use super::super::output::Depths;
use super::super::paint::{Coloring, Draw, Pixels};
use super::super::program::{PARTS, Recipe, System};
use super::super::texture::Reduction;
use super::merging::{merging, testing};
use super::{OUTPUT, TEXTURE, translate};

/// `frame` の先頭の語の数。
pub const HEADER: usize = 27;
/// 三角形の記録の、値の平面を除く語の数。
const RECORD: usize = 11;
/// 一つの呼び出しの組の数 (`@workgroup_size`)。
pub const GROUP: u32 = 64;

/// 全ての命令で同じ部分。
const DRAW: &str = include_str!("draw.wgsl");

/// 描く命令のモジュールと、その値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    /// `frame` の語。
    pub frame: Vec<u32>,
    /// 起こす組の集まりの数。
    pub groups: u32,
}

/// 語の数。
///
/// # 契約
/// - 後: 32 ビットに収まらなければ端 @test(cases_run_on_the_cpu)
fn number(count: usize) -> u32 {
    u32::clamped(len64(count))
}

/// 一つの三角形と、面の中の行ごとの覆う列。
struct Covered {
    /// 三角形。
    face: Face,
    /// 初めの行。
    first: u16,
    /// 行ごとの、始まり | 終わり << 16。
    spans: Vec<u32>,
}

impl Covered {
    /// 三角形 `face` の、列 `across` と行 `down` の中の覆う列。
    ///
    /// # 契約
    /// - 拒む: 掛かる行が無ければ `None`
    /// - 後: CPU の `Draw::paint` の覆う列 @test(cases_run_on_the_cpu)
    fn of(face: &Face, across: &Range<u16>, down: &Range<u16>) -> Option<Self> {
        let rows = face.outline.rows(i64::from(down.end));
        let (first, end) = (short(rows.start).max(down.start), short(rows.end).min(down.end));
        let spans: Vec<u32> = (first..end)
            .map(|y| {
                let span = face.outline.span(i64::from(y), i64::from(across.end));
                let [low, high] = short(span.start).max(across.start).to_le_bytes();
                let [left, right] = short(span.end).to_le_bytes();
                u32::from_le_bytes([low, high, left, right])
            })
            .collect();
        (!spans.is_empty()).then(|| Covered { face: face.clone(), first, spans })
    }
}

/// 列の範囲の語の、始まりと終わり。
///
/// # 契約
/// - 後: [`Covered::of`] の語の下と上の 16 ビット @test(cases_run_on_the_cpu)
const fn halves(span: u32) -> [u16; 2] {
    let [low, high, left, right] = span.to_le_bytes();
    [u16::from_le_bytes([low, high]), u16::from_le_bytes([left, right])]
}

/// 画素シェーダー `code` の描くモジュール。入口は `main`。
///
/// # 契約
/// - 後: 定数のバッファは組 1、テクスチャは組 2、描く命令の値は組 3 のモジュール @test(cases_run_on_the_cpu)
#[must_use]
pub fn module(code: &Recipe) -> String {
    let mut made = format!("{}\n{TEXTURE}\n{OUTPUT}\n{DRAW}\n", translate(code));
    // String への書き込みは失敗しない。
    made.write_fmt(format_args!("{}", entry(code))).ok();
    made
}

/// 画素の組を三角形の順に進める入口。
///
/// # 契約
/// - 後: CPU の `Draw::paint` と同じ順の手順 @test(cases_run_on_the_cpu)
fn entry(code: &Recipe) -> String {
    let early = !code.discards && !code.depth;
    let mut inputs = String::new();
    for (at, (register, part)) in code.reads.iter().enumerate() {
        if *register < code.inputs && *part < PARTS {
            let plane = RECORD.saturating_add(at.saturating_mul(3));
            // String への書き込みは失敗しない。
            inputs.write_fmt(format_args!("{{ let flat_value = plane_lanes(face + {plane}u, x, y); inputs[{register}][{part}] = bitcast<vec4<u32>>(bitcast<vec4<f32>>(flat_value) * inverse); }}\n")).ok();
        }
    }
    for (at, (register, part)) in code.holds.iter().enumerate() {
        if *register < code.inputs && *part < PARTS {
            let word = RECORD.saturating_add(code.reads.len().saturating_mul(3)).saturating_add(at);
            // String への書き込みは失敗しない。
            inputs.write_fmt(format_args!("inputs[{register}][{part}] = vec4<u32>(frame[face + {word}u]);\n")).ok();
        }
    }
    for (register, system) in &code.systems {
        if *system == System::Position && *register < code.inputs {
            // String への書き込みは失敗しない。
            inputs.write_fmt(format_args!("inputs[{register}] = Reg(bitcast<vec4<u32>>(vec4<f32>(x) + 0.5), bitcast<vec4<u32>>(vec4<f32>(y) + 0.5), plane_lanes(face + 5u, x, y), bitcast<vec4<u32>>(inverse));\n")).ok();
        }
    }
    let test_early = if early { "wanted = tried_lanes(x, y, plane_lanes(face + 5u, x, y), front, wanted);\n" } else { "" };
    let depth = if code.depth { "depth" } else { "plane_lanes(face + 5u, x, y)" };
    let test_late = if early { String::new() } else { format!("wanted = tried_lanes(x, y, {depth}, front, wanted);\n") };
    let output = if code.outputs == 0 {
        ""
    } else {
        "for (var lane = 0u; lane < 4u; lane++) { if wanted[lane] != 0u { write_pixel(x[lane], y[lane], vec4<u32>(outputs[0][0][lane], outputs[0][1][lane], outputs[0][2][lane], outputs[0][3][lane])); } }\n"
    };
    format!(
        "@compute @workgroup_size({GROUP})\n\
         fn main(@builtin(global_invocation_id) id: vec3<u32>) {{\n\
         let across = frame[22];\n\
         if id.x >= across * frame[23] {{ return; }}\n\
         let origin = vec2<u32>(frame[20] + 2u * (id.x % across), frame[21] + 2u * (id.x / across));\n\
         let x = lane_x(origin);\n\
         let y = lane_y(origin);\n\
         for (var at = 0u; at < frame[24]; at++) {{\n\
         let face = frame[26] + at * ({RECORD}u + frame[25]);\n\
         var wanted = covered(face, x, y);\n\
         let front = (frame[face] != 0u) != (frame[17] != 0u);\n\
         {test_early}\
         if !any(wanted != vec4<u32>()) {{ continue; }}\n\
         var inverse = vec4<f32>(1.0);\n\
         if frame[face + 1u] != 0u {{ inverse = bitcast<vec4<f32>>(reciprocal(plane_lanes(face + 2u, x, y))); }}\n\
         {inputs}\
         shade();\n\
         wanted &= kept;\n\
         {test_late}\
         {output}\
         }}\n\
         }}\n"
    )
}

/// `draw.wgsl` が書く描く先の番号。
///
/// # 契約
/// - 拒む: 画素が語の並びでない形 (`Pixels::Coded`) は `None`。同じ語を二つの列が持ち、並べて書くと競うので CPU で塗る
/// - 後: `draw.wgsl` の描く先の番号 @test(cases_run_on_the_cpu)
const fn gpu_kind(pixels: Pixels) -> Option<u32> {
    Some(match pixels {
        Pixels::Rgba => 0,
        Pixels::Bgra => 1,
        Pixels::Singles => 2,
        Pixels::Single => 3,
        Pixels::Halves => 4,
        Pixels::Uints => 5,
        Pixels::Whole(_) | Pixels::Coded(_) => return None,
    })
}

impl Draw {
    /// この命令の `frame` と、起こす数。色の面と深さの面は、面の先頭から並べたバッファで渡す。
    ///
    /// # 契約
    /// - 前: 塗ってよい列と行は色の面の中 @caller
    /// - 拒む: 描く先が [`gpu_kind`] の無い形か、異方性か比べるか小さい値・大きい値を選ぶ取り方があれば `None` (GPU の標本は重みを掛けて混ぜるだけで、引き伸ばした向きを見ない)
    /// - 後: CPU の [`Draw::paint`] の覆う列と平面 @test(cases_run_on_the_cpu)
    #[must_use]
    pub fn work(&self) -> Option<Work> {
        // `draw.wgsl` が書くのは、出力の 0 番の描く先の一つ。ほかの組み合わせは CPU で塗る。
        let Coloring { surface, pixels, merge, .. } = self.single()?;
        let kind = gpu_kind(*pixels)?;
        // `draw.wgsl` は書き直していない命令のある画素シェーダーを走らせない。
        if !self.translatable() {
            return None;
        }
        // `draw.wgsl` はアルファから覆いを作らない。
        if self.alpha_coverage {
            return None;
        }
        // `draw.wgsl` は浮動小数の描く先へ混ぜない。
        if merge.mixes.is_some() && pixels.real().is_some() {
            return None;
        }
        if self.samplers.iter().any(|(_, sampler)| sampler.anisotropy > 1 || sampler.reduction != Reduction::Weighted) {
            return None;
        }
        let [across, down] = &self.bounds;
        let mut faces: Vec<(Covered, Vec<u32>)> = Vec::new();
        self.each(|face, held| faces.extend(Covered::of(face, across, down).map(|covered| (covered, held.to_vec()))));
        let (mut left, mut top, mut right, mut bottom) = (u16::MAX, u16::MAX, 0u16, 0u16);
        for (covered, _) in &faces {
            for (span, y) in covered.spans.iter().zip(covered.first..) {
                let [start, end] = halves(*span);
                if start < end {
                    (left, right) = (left.min(start), right.max(end));
                    (top, bottom) = (top.min(y), bottom.max(y.saturating_add(1)));
                }
            }
        }
        let (left, top) = (left.min(right) & !1, top.min(bottom) & !1);
        let quads = [right.saturating_sub(left), bottom.saturating_sub(top)].map(|length| u32::from(length.div_ceil(2)));
        let planes = self.pixel_reads();
        // 面の記録の後ろは、値の平面 (3 語ずつ) と補間しない語。
        let extra = planes.saturating_mul(3).saturating_add(self.pixel_holds());
        let record = RECORD.saturating_add(extra);
        let spans_base = HEADER.saturating_add(record.saturating_mul(faces.len()));
        let (deep_kind, deep_row, test) = match &self.deep {
            None => (0, 0, [0; 4]),
            Some((slab, test)) => match test.depths {
                Depths::Single => (1, number(slab.row / 4), testing(test)),
                Depths::Short => (2, u32::from(slab.width), testing(test)),
                Depths::Plain | Depths::Packed => return None,
            },
        };
        let [near, far] = self.view.depths;
        let mut frame = vec![0, number(surface.row / 4), kind, deep_kind, deep_row];
        frame.extend(merging(merge));
        frame.extend(merge.factor.map(f32::to_bits));
        frame.extend(test);
        frame.extend([u32::from(self.counter), near.min(far).to_bits(), far.max(near).to_bits()]);
        frame.extend([u32::from(left), u32::from(top)]);
        frame.extend(quads);
        frame.extend([number(faces.len()), number(extra), number(HEADER)]);
        let mut rows = Vec::new();
        for (covered, held) in &faces {
            let Covered { face, first, spans } = covered;
            let inverse = face.inverse.as_ref().map(crate::drawing::Plane::words);
            frame.extend([u32::from(face.clockwise), u32::from(inverse.is_some())]);
            frame.extend(inverse.absent(Absent::Omitted, [0; 3]));
            frame.extend(face.depth.words());
            frame.extend([u32::from(*first), number(spans.len()), number(spans_base.saturating_add(rows.len()))]);
            for at in 0..planes {
                frame.extend(face.values.get(at).map(crate::drawing::Plane::words).absent(Absent::PastEnd, [0; 3]));
            }
            frame.extend_from_slice(held);
            rows.extend_from_slice(spans);
        }
        frame.extend(rows);
        let cells = host_len(quads[0]).saturating_mul(host_len(quads[1]));
        Some(Work { frame, groups: number(cells).div_ceil(GROUP) })
    }
}
