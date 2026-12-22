//! 描く先のバイトへ塗る命令: 塗りつぶしと、シェーダーの三角形。
//!
//! 描く命令は、溜めた後で資源や状態が変わっても同じ画素になるように、描く時の全ての値を持つ。

use std::ops::Range;
use std::rc::Rc;

use super::contents::Contents;
use super::math;
use super::mesh::{Corner, Cull, Face, Viewport, faces};
use super::output::{Merge, Test};
use super::program::{Code, PARTS, System};
use super::run::{ACROSS, LANES, Lane, Level, Machine, NONE, Register, Sampling};
use super::texture::{Sampler, Texture};
use crate::guest::host_len;

/// 描く先の並びの中の、二次元の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Surface {
    /// 最初の行の先頭。
    pub(in crate::win) offset: usize,
    /// 行の歩幅。
    pub(in crate::win) row: usize,
    /// 幅 (画素)。
    pub(in crate::win) width: u16,
    /// 高さ (画素)。
    pub(in crate::win) height: u16,
}

impl Surface {
    /// 一画素 `size` バイトの行 `y` の、列 `columns` のバイト。
    ///
    /// # 契約
    /// - 後: 面の外なら空 @test(fills_keep_the_masked_bits)
    /// - 変える: bytes
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は空)
    fn line<'a>(&self, bytes: &'a mut [u8], y: usize, columns: Range<usize>, size: usize) -> &'a mut [u8] {
        let start = y.checked_mul(self.row).and_then(|y| self.offset.checked_add(y));
        let place = start.and_then(|start| Some(start.checked_add(columns.start.checked_mul(size)?)?..start.checked_add(columns.end.checked_mul(size)?)?));
        place.and_then(|place| bytes.get_mut(place)).unwrap_or_default()
    }
}

/// 面を一つの画素で塗りつぶす命令。
#[derive(Clone, Debug)]
pub(in crate::win) struct Fill {
    /// 塗る面。
    pub(in crate::win) surfaces: Vec<Surface>,
    /// 画素のバイト。
    pub(in crate::win) pixel: Vec<u8>,
    /// 書くビット。
    pub(in crate::win) mask: Vec<u8>,
}

impl Fill {
    /// `bytes` の面を塗りつぶす。
    ///
    /// # 契約
    /// - 後: 覆いが 1 のビットは画素、他は元のまま @test(fills_keep_the_masked_bits)
    /// - 変える: bytes
    fn paint(&self, bytes: &mut [u8]) {
        let whole = self.mask.iter().all(|bits| *bits == u8::MAX);
        for surface in &self.surfaces {
            let row = self.pixel.repeat(usize::from(surface.width));
            for y in 0..usize::from(surface.height) {
                let line = surface.line(bytes, y, 0..usize::from(surface.width), self.pixel.len());
                if whole && line.len() == row.len() {
                    line.copy_from_slice(&row);
                } else {
                    for ((old, new), mask) in line.iter_mut().zip(&row).zip(self.mask.iter().cycle()) {
                        *old = (*old & !mask) | (new & mask);
                    }
                }
            }
        }
    }
}

/// 描く先の色の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Pixels {
    /// 赤・緑・青・アルファの 8 ビット。
    Rgba,
    /// 青・緑・赤・アルファの 8 ビット。
    Bgra,
    /// 赤・緑・青・アルファの単精度。
    Singles,
}

impl Pixels {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 並びの一画素の大きさ
    const fn size(self) -> usize {
        match self {
            Pixels::Rgba | Pixels::Bgra => 4,
            Pixels::Singles => 16,
        }
    }
}

/// 頂点の要素の、バイトの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Field {
    /// 単精度の値の並び。
    Singles(usize),
    /// 0 から 1 の四つの 8 ビット。
    Bytes,
}

/// 頂点の要素。
#[derive(Clone, Debug)]
pub(in crate::win) struct Element {
    /// 入力のレジスタ。
    pub(in crate::win) register: usize,
    /// 頂点のバイトの列の番号。
    pub(in crate::win) stream: usize,
    /// 頂点の先頭からの位置。
    pub(in crate::win) offset: usize,
    /// 読み方。
    pub(in crate::win) field: Field,
}

/// 頂点のバイトの列。
#[derive(Clone, Debug)]
pub(in crate::win) struct Stream {
    /// 描く命令の一番小さい番号の頂点から始まるバイト。
    pub(in crate::win) bytes: Vec<u8>,
    /// 頂点の歩幅。
    pub(in crate::win) stride: usize,
}

/// 一つの段のシェーダーと、その読む物。
#[derive(Clone, Debug)]
pub(in crate::win) struct Program {
    /// 命令。
    pub(in crate::win) code: Rc<Code>,
    /// 定数のバッファの口ごとの中身。
    pub(in crate::win) constants: Vec<Vec<[u32; PARTS]>>,
}

/// 三角形を描く命令。
#[derive(Debug)]
pub(in crate::win) struct Draw {
    /// 頂点シェーダー。
    pub(in crate::win) vertex: Program,
    /// 画素シェーダー。
    pub(in crate::win) pixel: Program,
    /// 資源の口ごとのテクスチャ。
    pub(in crate::win) textures: Vec<Option<Texture>>,
    /// 取り方の口ごとの取り方。
    pub(in crate::win) samplers: Vec<Sampler>,
    /// 頂点の要素。
    pub(in crate::win) elements: Vec<Element>,
    /// 頂点のバイト。
    pub(in crate::win) streams: Vec<Stream>,
    /// 三つずつ三角形になる、頂点の番号 (列の始まりから)。
    pub(in crate::win) indices: Vec<u32>,
    /// 列の始まりの頂点の番号。
    pub(in crate::win) base: u32,
    /// 描く範囲。
    pub(in crate::win) view: Viewport,
    /// 塗ってよい列と行。
    pub(in crate::win) bounds: [Range<u16>; 2],
    /// 塗らない向き。
    pub(in crate::win) cull: Cull,
    /// 反時計回りが表か。
    pub(in crate::win) counter: bool,
    /// 手前と奥でも切るか。
    pub(in crate::win) clips: bool,
    /// 描く先の面と並び。
    pub(in crate::win) color: (Surface, Pixels),
    /// 描く先への書き方。
    pub(in crate::win) merge: Merge,
    /// 深さの面と、試し方。
    pub(in crate::win) deep: Option<(Surface, Test)>,
}

/// 描く先に塗る命令。描く先は色、在れば深さの順。
#[derive(Clone, Debug)]
pub(in crate::win) enum Action {
    /// 番号の描く先を塗りつぶす。
    Fill(usize, Rc<Fill>),
    /// 三角形を描く。
    Draw(Rc<Draw>),
}

impl Action {
    /// 命令の読む、塗っていない中身の深さ。
    ///
    /// # 契約
    /// - 後: 標本する資源の深さの一番大きいもの @test(a_drawn_square_samples_an_unpainted_target)
    pub(super) fn depth(&self) -> usize {
        match self {
            Action::Fill(..) => 0,
            Action::Draw(draw) => draw.textures.iter().flatten().map(|texture| texture.memory.depth()).max().unwrap_or(0),
        }
    }

    /// 描く先のバイト `planes` に塗る。
    ///
    /// # 契約
    /// - 後: 命令の画素だけが変わる @test(fills_keep_the_masked_bits) @test(a_drawn_square_samples_an_unpainted_target)
    /// - 変える: planes
    pub(super) fn paint(&self, planes: &mut [Vec<u8>]) {
        match self {
            Action::Fill(at, fill) => {
                if let Some(plane) = planes.get_mut(*at) {
                    fill.paint(plane);
                }
            }
            Action::Draw(draw) => {
                if let [color, rest @ ..] = planes {
                    draw.paint(color, rest.first_mut().map_or(&mut [], |deep| deep.as_mut_slice()));
                }
            }
        }
    }
}

/// 頂点シェーダーの答え。
#[derive(Clone, Debug, Default)]
struct Vertices {
    /// 同次の座標の位置。
    places: Vec<[f32; PARTS]>,
    /// 頂点ごとに続けて並べた、画素シェーダーに渡す値。
    values: Vec<f32>,
    /// 一つの頂点の値の数。
    width: usize,
}

impl Vertices {
    /// 番号 `index` の頂点。
    ///
    /// # 契約
    /// - 後: 外の番号は、数でない位置 (何も塗らない) @test(a_drawn_square_samples_an_unpainted_target)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は塗らない)
    fn corner(&self, index: u32) -> Corner<'_> {
        let at = host_len(index);
        let start = at.saturating_mul(self.width);
        Corner {
            position: self.places.get(at).copied().unwrap_or([f32::NAN; PARTS]),
            values: self.values.get(start..start.saturating_add(self.width)).unwrap_or_default(),
        }
    }
}

/// 標本しない段の、標本の答え。
#[derive(Clone, Copy, Debug)]
struct Nothing;

impl Sampling for Nothing {
    /// 標本。
    ///
    /// # 契約
    /// - 後: 0
    fn sample(&self, _view: usize, _sampler: usize, _at: &Register, _level: Level<'_>) -> Register {
        [NONE; PARTS]
    }
}

/// 開いたテクスチャと取り方。
#[derive(Debug)]
struct Sheets<'a> {
    /// 資源の口ごとの、テクスチャと今のバイト。
    textures: Vec<Option<(&'a Texture, Rc<Vec<u8>>)>>,
    /// 取り方の口ごとの取り方。
    samplers: &'a [Sampler],
}

impl Sampling for Sheets<'_> {
    /// 標本。
    ///
    /// # 契約
    /// - 後: 結び付けていない口は 0 @test(a_drawn_square_samples_an_unpainted_target)
    fn sample(&self, view: usize, sampler: usize, at: &Register, level: Level<'_>) -> Register {
        let (Some(Some((texture, bytes))), Some(sampler)) = (self.textures.get(view), self.samplers.get(sampler)) else { return [NONE; PARTS] };
        texture.sample(bytes, sampler, at, level)
    }
}

/// 頂点の要素の、四つの語。
///
/// # 契約
/// - 後: 無い要素は 0・0・0・1、頂点のバイトの外は 0 @test(vertex_fields_fill_the_missing_parts)
fn field(bytes: &[u8], field: Field) -> [u32; PARTS] {
    let mut made = [0, 0, 0, 1.0f32.to_bits()];
    match field {
        Field::Singles(count) => {
            for (made, word) in made.iter_mut().zip(bytes.as_chunks::<4>().0.iter().chain(core::iter::repeat(&[0; 4]))).take(count) {
                *made = u32::from_le_bytes(*word);
            }
        }
        Field::Bytes => {
            for (made, byte) in made.iter_mut().zip(bytes.iter().chain(core::iter::repeat(&0))) {
                *made = (f32::from(*byte) / 255.0).to_bits();
            }
        }
    }
    made
}

impl Draw {
    /// 全ての頂点を頂点シェーダーに通す。
    ///
    /// # 契約
    /// - 後: 番号の使う頂点ごとの位置と、画素シェーダーの読む値 @test(a_drawn_square_samples_an_unpainted_target)
    fn vertices(&self) -> Vertices {
        let reads = &self.pixel.code.reads;
        let count = self.indices.iter().max().map_or(0, |most| host_len(*most).saturating_add(1));
        let mut made = Vertices { places: Vec::with_capacity(count), values: Vec::with_capacity(count.saturating_mul(reads.len())), width: reads.len() };
        let mut machine = Machine::new(&self.vertex.code, &self.vertex.constants);
        for start in (0..count).step_by(LANES) {
            for element in &self.elements {
                let Some(stream) = self.streams.get(element.stream) else { continue };
                let Some(register) = machine.inputs.get_mut(element.register) else { continue };
                for lane in 0..LANES {
                    let at = start.saturating_add(lane).saturating_mul(stream.stride).saturating_add(element.offset);
                    let words = field(stream.bytes.get(at..).unwrap_or_default(), element.field);
                    for (part, word) in register.iter_mut().zip(words) {
                        if let Some(part) = part.get_mut(lane) {
                            *part = word;
                        }
                    }
                }
            }
            for (register, system) in &self.vertex.code.systems {
                if let (System::Vertex, Some([number, ..])) = (system, machine.inputs.get_mut(*register)) {
                    for (number, lane) in number.iter_mut().zip(0..) {
                        *number = self.base.wrapping_add(u32::try_from(start).unwrap_or(u32::MAX)).wrapping_add(lane);
                    }
                }
            }
            machine.run(&Nothing);
            let word = |register: usize, part: usize, lane: usize| {
                let lanes = machine.outputs.get(register).and_then(|register| register.get(part));
                f32::from_bits(lanes.and_then(|lanes| lanes.get(lane)).copied().unwrap_or(0))
            };
            for lane in 0..LANES.min(count.saturating_sub(start)) {
                let place = self.vertex.code.position.unwrap_or(usize::MAX);
                made.places.push([0, 1, 2, 3].map(|part| word(place, part, lane)));
                made.values.extend(reads.iter().map(|(register, part)| word(*register, *part, lane)));
            }
        }
        made
    }

    /// 塗る三角形を順に渡す。
    ///
    /// # 契約
    /// - 後: 番号の三つずつを切り分けた三角形を、元の順に `act` へ渡す @test(a_drawn_square_samples_an_unpainted_target)
    fn each<F: FnMut(&Face)>(&self, mut act: F) {
        let vertices = self.vertices();
        for [a, b, c] in self.indices.as_chunks::<3>().0 {
            for face in faces(&[vertices.corner(*a), vertices.corner(*b), vertices.corner(*c)], &self.view, self.cull, self.clips) {
                act(&face);
            }
        }
    }

    /// 少ない三角形で、描く先の色の全ての画素を塗り替えるか。
    ///
    /// # 契約
    /// - 後: 真なら、前の色は答えに現れない @test(a_drawn_square_samples_an_unpainted_target)
    pub(in crate::win) fn covers(&self) -> bool {
        /// 確かめる三角形の番号の数の限り。
        const FEW: usize = 6;
        let ([across, down], (surface, _)) = (&self.bounds, &self.color);
        let tested = self.deep.as_ref().is_some_and(|(_, test)| !test.always());
        if self.indices.len() > FEW || !self.merge.replaces() || self.pixel.code.discards || tested || *across != (0..surface.width) || *down != (0..surface.height) {
            return false;
        }
        let mut left = vec![surface.width; usize::from(surface.height)];
        self.each(|face| {
            for (left, y) in left.iter_mut().zip(0i64..) {
                let span = face.outline.span(y, i64::from(surface.width));
                *left = left.saturating_sub(u16::try_from(span.end.saturating_sub(span.start)).unwrap_or(0));
            }
        });
        // 一つの命令の、向かい合う辺を分け合う三角形は、同じ画素を二度覆わない。二つより多いなら重なりうるので、数えない。
        self.indices.len() <= FEW && left.iter().all(|left| *left == 0)
    }

    /// 色の面 `color` と深さの面 `deep` に描く。
    ///
    /// # 契約
    /// - 後: 覆った画素だけを、三角形の順に、深さの試しと画素シェーダーと混ぜを通して塗る @test(a_drawn_square_samples_an_unpainted_target) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    /// - 変える: color, deep
    fn paint(&self, color: &mut [u8], deep: &mut [u8]) {
        let sheets = Sheets { textures: self.textures.iter().map(|texture| texture.as_ref().map(|texture| (texture, texture.memory.bytes()))).collect(), samplers: &self.samplers };
        let mut machine = Machine::new(&self.pixel.code, &self.pixel.constants);
        let [across, down] = &self.bounds;
        self.each(|face| {
            let front = face.clockwise != self.counter;
            let rows = face.outline.rows(i64::from(down.end));
            let first = u16::try_from(rows.start).unwrap_or(0).max(down.start) & !1;
            for top in (first..u16::try_from(rows.end).unwrap_or(down.end).min(down.end)).step_by(2) {
                let spans = [top, top.saturating_add(1)].map(|y| {
                    if !down.contains(&y) {
                        return 0..0;
                    }
                    let span = face.outline.span(i64::from(y), i64::from(across.end));
                    let edge = |at: i64| u16::try_from(at).unwrap_or(0);
                    edge(span.start).max(across.start)..edge(span.end)
                });
                let starts = spans.iter().filter(|span| !span.is_empty()).map(|span| span.start).min();
                let (Some(start), Some(end)) = (starts, spans.iter().filter(|span| !span.is_empty()).map(|span| span.end).max()) else { continue };
                for left in (start & !7..end).step_by(ACROSS) {
                    self.block(face, front, [left, top], &spans, &mut machine, &sheets, (color, deep));
                }
            }
        });
    }
}
