//! 一つの描画を、頂点から画素まで動かす。

use smallvec::SmallVec;
use crate::shading::bias::Bias;
use crate::shading::mesh::{Facing, Shape};
use crate::shading::wire;
use super::*;

/// 三角形を描く命令。
#[derive(Debug, Save)]
pub struct Draw {
    /// 頂点シェーダー。
    pub vertex: Program,
    /// 画素シェーダー。
    pub pixel: Program,
    /// 資源の口の番号とテクスチャ。
    pub textures: Vec<(u32, Texture)>,
    /// 取り方の口の番号と取り方。
    pub samplers: Vec<(u32, Sampler)>,
    /// 頂点シェーダーの読む、資源の口の番号とテクスチャ。
    pub vertex_textures: Vec<(u32, Texture)>,
    /// 頂点シェーダーの取り方の口の番号と取り方。
    pub vertex_samplers: Vec<(u32, Sampler)>,
    /// 頂点の要素。
    pub elements: Vec<Element>,
    /// 頂点のバイト。
    pub streams: Vec<Stream>,
    /// 三つずつ三角形になる、頂点の番号 (列の始まりから)。
    pub indices: Vec<u32>,
    /// 描く範囲。
    pub view: Viewport,
    /// 塗ってよい列と行。
    pub bounds: [Range<u16>; 2],
    /// 塗らない向き。
    pub cull: Cull,
    /// 三角形の塗り方。
    pub shape: Shape,
    /// 反時計回りが表か。
    pub counter: bool,
    /// 手前と奥でも切るか。
    pub clips: bool,
    /// 深さの偏り。
    pub bias: Bias,
    /// 色の描く先。深さだけの描画では空。
    pub colors: Vec<Coloring>,
    /// 出力の 0 番のアルファから覆いを作るか。
    pub alpha_coverage: bool,
    /// 深さの面と、試し方。
    pub deep: Option<(Slab, Test)>,
    /// 頂点シェーダーに渡す番号。
    pub numbering: Numbering,
}

/// 一度に通す頂点の数 ([`LANES`]) の、SV_VertexID の進み。
pub(super) const BATCH: u32 = 16;

impl Draw {
    /// 全ての頂点を頂点シェーダーに通す。
    ///
    /// # 契約
    /// - 後: 番号の使う頂点ごとの位置と、画素シェーダーの読む値 @test(a_drawn_square_samples_an_unpainted_target)
    pub(super) fn vertices(&self) -> Vertices {
        let (reads, holds) = (&self.pixel.code.reads, &self.pixel.code.holds);
        let count = self.indices.iter().max().map(|most| host_len(*most).saturating_add(1)).absent(Absent::Empty, 0);
        let mut made = Vertices { places: SmallVec::with_capacity(count), values: SmallVec::with_capacity(count.saturating_mul(reads.len())), width: reads.len(), held: SmallVec::with_capacity(count.saturating_mul(holds.len())), held_width: holds.len() };
        let mut machine = Machine::new(&self.vertex.code, &self.vertex.constants);
        machine.bank.read.clone_from(&self.vertex.buffers);
        let sheets = Sheets {
            textures: placed(self.vertex_textures.iter().map(|(slot, texture)| (*slot, Some((texture, texture.memory.bytes())))).collect()),
            samplers: placed(self.vertex_samplers.iter().map(|(slot, sampler)| (*slot, Some(sampler))).collect()),
        };
        let mut base = self.numbering.vertex;
        for start in (0..count).step_by(LANES) {
            for (register, system) in &self.vertex.code.systems {
                let Some([made, ..]) = machine.inputs.get_mut(*register) else { continue };
                for (lane, made) in (0u32..).zip(made.iter_mut()) {
                    *made = match system {
                        System::VertexId => base.wrapping_add(lane),
                        System::InstanceId => self.numbering.instance,
                        // 画素の位置は画素シェーダー、糸の番号は計算の段だけが宣言する。
                        System::Position | System::ThreadId | System::GroupId | System::ThreadInGroup | System::FlatInGroup => *made,
                    };
                }
            }
            for element in &self.elements {
                let Some(stream) = self.streams.get(element.stream) else { continue };
                let Some(register) = machine.inputs.get_mut(element.register) else { continue };
                for lane in 0..LANES {
                    let at = start.saturating_add(lane).saturating_mul(stream.stride).saturating_add(element.offset);
                    let words = field(stream.bytes.get(at..).absent_default(Absent::PastEnd), element.field);
                    for (part, word) in register.iter_mut().zip(words) {
                        if let Some(part) = part.get_mut(lane) {
                            *part = word;
                        }
                    }
                }
            }
            machine.run(&sheets);
            base = base.wrapping_add(BATCH);
            let word = |register: usize, part: usize, lane: usize| {
                let lanes = machine.outputs.get(register).and_then(|register| register.get(part));
                f32::from_bits(lanes.and_then(|lanes| lanes.get(lane)).copied().absent(Absent::PastEnd, 0))
            };
            for lane in 0..LANES.min(count.saturating_sub(start)) {
                let place = self.vertex.code.position.absent(Absent::Omitted, usize::MAX);
                made.places.push([0, 1, 2, 3].map(|part| word(place, part, lane)));
                made.values.extend(reads.iter().map(|(register, part)| word(*register, *part, lane)));
                made.held.extend(holds.iter().map(|(register, part)| word(*register, *part, lane).to_bits()));
            }
        }
        made
    }

    /// 画素シェーダーが受け取る値の数。
    ///
    /// # 契約
    /// - 後: 三角形の持つ値の平面の数 @test(cases_run_on_the_cpu)
    pub(in crate::shading) fn pixel_reads(&self) -> usize {
        self.pixel.code.reads.len()
    }

    /// 画素シェーダーが補間せずに受け取る語の数。
    ///
    /// # 契約
    /// - 後: 三角形の持つ語の数 @test(cases_run_on_the_cpu)
    pub(in crate::shading) fn pixel_holds(&self) -> usize {
        self.pixel.code.holds.len()
    }

    /// 塗る三角形を順に渡す。
    ///
    /// # 契約
    /// - 後: 番号の並びの図形を切り分けたものを、元の順に `act` へ渡す @test(a_drawn_square_samples_an_unpainted_target)
    pub(in crate::shading) fn each<F: FnMut(&Face, &[u32])>(&self, mut act: F) {
        let vertices = self.vertices();
        // 補間しない語は、切る前の図形の初めの頂点のもの。線と点はいつも表。
        let clockwise = !self.counter;
        let mut emit = |face: Option<Face>, first: u32| {
            if let Some(face) = face {
                act(&face, vertices.held(first));
            }
        };
        match self.shape {
            Shape::Triangles(fill) => {
                for [a, b, c] in self.indices.as_chunks::<3>().0 {
                    let facing = Facing { cull: self.cull, clips: self.clips, bias: &self.bias, fill };
                    for face in faces(&[vertices.corner(*a), vertices.corner(*b), vertices.corner(*c)], &self.view, facing) {
                        emit(Some(face), *a);
                    }
                }
            }
            Shape::Lines => {
                for [a, b] in self.indices.as_chunks::<2>().0 {
                    emit(wire::segment([&vertices.corner(*a), &vertices.corner(*b)], &self.view, self.clips, clockwise), *a);
                }
            }
            Shape::Points => {
                for a in &self.indices {
                    emit(wire::dot(&vertices.corner(*a), &self.view, self.clips, clockwise), *a);
                }
            }
        }
    }

    /// 色の面 `colors` と深さの面 `deep` に描く。
    ///
    /// # 契約
    /// - 後: 覆った画素だけを、三角形の順に、深さの試しと画素シェーダーと混ぜを通して塗る @test(a_drawn_square_samples_an_unpainted_target) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(in crate::shading) fn paint(&self, painter: &mut Painter, colors: &mut [Vec<u8>], deep: &mut [u8]) {
        let sheets = Sheets {
            textures: placed(self.textures.iter().map(|(slot, texture)| (*slot, Some((texture, painter.bytes(&texture.memory))))).collect()),
            samplers: placed(self.samplers.iter().map(|(slot, sampler)| (*slot, Some(sampler))).collect()),
        };
        let mut machine = Machine::new(&self.pixel.code, &self.pixel.constants);
        machine.bank.read.clone_from(&self.pixel.buffers);
        let [across, down] = &self.bounds;
        self.each(|face, firsts| {
            let rows = face.outline.rows(i64::from(down.end));
            let first = short(rows.start).max(down.start) & !1;
            for top in (first..short(rows.end).min(down.end)).step_by(2) {
                let spans = [top, top.saturating_add(1)].map(|y| {
                    if !down.contains(&y) {
                        return 0..0;
                    }
                    let span = face.outline.span(i64::from(y), i64::from(across.end));
                    short(span.start).max(across.start)..short(span.end)
                });
                let [one, other] = &spans;
                let reach = match (one.is_empty(), other.is_empty()) {
                    (true, _) => other.clone(),
                    (false, true) => one.clone(),
                    (false, false) => one.start.min(other.start)..one.end.max(other.end),
                };
                for left in (reach.start & !7..reach.end).step_by(ACROSS) {
                    self.block((face, firsts), ([left, top], &spans), &sheets, &mut machine, colors, deep);
                }
            }
        });
    }

    /// 左上が `corner` の、横 [`ACROSS`] 縦 2 の画素の組を塗る。`spans` は二つの行の覆う列。
    ///
    /// # 契約
    /// - 後: 覆って、試しを通り、捨てられない画素だけを塗る @test(a_drawn_square_samples_an_unpainted_target) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn block(&self, (face, firsts): (&Face, &[u32]), (corner, spans): ([u16; 2], &[Range<u16>; 2]), sheets: &Sheets<'_>, machine: &mut Machine<'_>, colors: &mut [Vec<u8>], deep: &mut [u8]) {
        let front = face.clockwise != self.counter;
        let places = Quads(corner);
        let mut wanted = [false; LANES];
        for ((wanted, [x, y]), row) in wanted.iter_mut().zip(places.each()).zip(Quads::ROWS) {
            *wanted = spans.get(row).is_some_and(|span| span.contains(&x)) && y >= corner[1];
        }
        let code = &self.pixel.code;
        let [near, far] = self.view.depths;
        let held = |depth: f32| depth.max(near.min(far)).min(far.max(near));
        // 画素シェーダーが捨てもせず深さも書かないなら、試しは先にする。
        let early = !code.discards && !code.depth && !self.alpha_coverage;
        let mut test = |wanted: &mut [bool; LANES], values: [f32; LANES]| {
            let Some((surface, test)) = &self.deep else { return };
            for ((depth, wanted), [x, y]) in values.into_iter().zip(wanted).zip(places.each()) {
                if *wanted {
                    let column = usize::from(x);
                    let line = surface.line(deep, usize::from(y), column..column.saturating_add(1), test.depths.size());
                    *wanted = test.draw(held(depth), front, line);
                }
            }
        };
        if early {
            test(&mut wanted, places.each().map(|[x, y]| face.depth.at(x, y)));
        }
        if wanted == [false; LANES] {
            return;
        }
        let mut inverse = [1.0; LANES];
        if let Some(plane) = &face.inverse {
            inverse = places.each().map(|[x, y]| 1.0 / plane.at(x, y));
        }
        for ((register, part), plane) in code.reads.iter().zip(&face.values) {
            if let Some(input) = machine.inputs.get_mut(*register).and_then(|register| register.get_mut(*part)) {
                for ((input, [x, y]), inverse) in input.iter_mut().zip(places.each()).zip(inverse) {
                    *input = (plane.at(x, y) * inverse).to_bits();
                }
            }
        }
        for ((register, part), word) in code.holds.iter().zip(firsts) {
            if let Some(input) = machine.inputs.get_mut(*register).and_then(|register| register.get_mut(*part)) {
                *input = [*word; LANES];
            }
        }
        for (register, system) in &code.systems {
            // 画素の段の読むシステムの値は位置だけ (読み手が他を断る)。
            if *system == System::Position
                && let Some([across, down, deep, w]) = machine.inputs.get_mut(*register) {
                let into = across.iter_mut().zip(down).zip(deep.iter_mut().zip(w));
                for ((((across, down), (deep, w)), [x, y]), inverse) in into.zip(places.each()).zip(inverse) {
                    [*across, *down, *deep, *w] = [f32::from(x) + 0.5, f32::from(y) + 0.5, face.depth.at(x, y), inverse].map(f32::to_bits);
                }
            }
        }
        machine.run(sheets);
        for (wanted, kept) in wanted.iter_mut().zip(machine.kept) {
            *wanted &= kept != 0;
        }
        // 覆いはアルファで決まるので、捨てた画素と同じく深さも書かない。出力の 0 番を書かないシェーダーのアルファは 0。
        if self.alpha_coverage {
            let alpha = machine.outputs.first().map(|[.., alpha]| *alpha).absent(Absent::Unset, [0; LANES]);
            for ((wanted, alpha), [x, y]) in wanted.iter_mut().zip(alpha).zip(places.each()) {
                *wanted = *wanted && covered(x, y, alpha);
            }
        }
        if !early {
            test(&mut wanted, if code.depth { machine.depth.map(f32::from_bits) } else { places.each().map(|[x, y]| face.depth.at(x, y)) });
        }
        self.color(places, wanted, &machine.outputs, colors);
    }
}
