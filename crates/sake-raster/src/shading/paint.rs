//! 描く先のバイトへ塗る命令: 塗りつぶしと、シェーダーの三角形。
//!
//! 描く命令は、溜めた後で資源や状態が変わっても同じ画素になるように、描く時の全ての値を持つ。

use sake_save::Save;
use std::ops::Range;
use std::rc::Rc;

use super::contents::Painter;
use super::math::short;
use super::mesh::{Corner, Cull, Face, Viewport, faces};
use super::output::{Merge, Test};
use super::program::{Recipe, PARTS, System};
use super::run::{ACROSS, LANES, Level, Machine, NONE, Register, Sampling};
use super::texture::{Sampler, Texture};
use sake_num::{Absent, OrAbsent as _, host_len};

/// 描く先の並びの中の、二次元の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Slab {
    /// 最初の行の先頭。
    #[save(1)]
    pub offset: usize,
    /// 行の歩幅。
    #[save(2)]
    pub row: usize,
    /// 幅 (画素)。
    #[save(3)]
    pub width: u16,
    /// 高さ (画素)。
    #[save(4)]
    pub height: u16,
}

impl Slab {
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
        place.and_then(|place| bytes.get_mut(place)).absent_default(Absent::PastEnd)
    }
}

/// 面を一つの画素で塗りつぶす命令。
#[derive(Clone, Debug, Save)]
pub struct Fill {
    /// 塗る面。
    #[save(1)]
    pub surfaces: Vec<Slab>,
    /// 画素のバイト。
    #[save(2)]
    pub pixel: Vec<u8>,
    /// 書くビット。
    #[save(3)]
    pub mask: Vec<u8>,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 赤・緑・青・アルファの 8 ビット。
    #[save(1)]
    Rgba,
    /// 青・緑・赤・アルファの 8 ビット。
    #[save(2)]
    Bgra,
    /// 赤・緑・青・アルファの単精度。
    #[save(3)]
    Singles,
    /// 赤だけの単精度。
    #[save(4)]
    Single,
    /// 四つの半精度。
    #[save(5)]
    Halves,
    /// 赤・緑・青・アルファの 8 ビットの符号の無い整数。
    #[save(6)]
    Uints,
}

impl Pixels {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 並びの一画素の大きさ
    ///
    /// 篩型で絞らない: 並びごとに定まった値
    const fn size(self) -> usize {
        match self {
            Pixels::Rgba | Pixels::Bgra | Pixels::Single | Pixels::Uints => 4,
            Pixels::Halves => 8,
            Pixels::Singles => 16,
        }
    }
}

/// 頂点の要素の、バイトの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Field {
    /// 単精度の値の並び。
    #[save(1)]
    Singles(#[save(1)] usize),
    /// 0 から 1 の四つの 8 ビット。
    #[save(2)]
    Bytes,
}

/// 頂点の要素。
#[derive(Clone, Debug, Save)]
pub struct Element {
    /// 入力のレジスタ。
    #[save(1)]
    pub register: usize,
    /// 頂点のバイトの列の番号。
    #[save(2)]
    pub stream: usize,
    /// 頂点の先頭からの位置。
    #[save(3)]
    pub offset: usize,
    /// 読み方。
    #[save(4)]
    pub field: Field,
}

/// 頂点のバイトの列。
#[derive(Clone, Debug, Save)]
pub struct Stream {
    /// 描く命令の一番小さい番号の頂点から始まるバイト。
    #[save(1)]
    pub bytes: Vec<u8>,
    /// 頂点の歩幅。
    #[save(2)]
    pub stride: usize,
}

/// 一つの段のシェーダーと、その読む物。
#[derive(Clone, Debug, Save)]
pub struct Program {
    /// 命令。
    #[save(1)]
    code: Rc<Recipe>,
    /// 定数のバッファの口ごとの中身。
    #[save(2)]
    constants: Vec<Vec<[u32; PARTS]>>,
}

impl Program {
    /// 命令 `code` と、番号と中身の組 `constants`。
    ///
    /// # 契約
    /// - 後: 組の無い口は 0 を読む @test(a_drawn_square_samples_an_unpainted_target)
    #[must_use]
    pub fn new(code: Rc<Recipe>, constants: Vec<(u32, Vec<[u32; PARTS]>)>) -> Self {
        Program { code, constants: placed(constants) }
    }
}

/// 番号と値の組を、番号の位置に置いた並び。
///
/// # 契約
/// - 後: 組の無い番号は既定の値 @test(a_drawn_square_samples_an_unpainted_target)
///
/// 篩型で絞らない: 語はどの値でも (欠けた要素を埋めるだけ)
fn placed<T: Default>(pairs: Vec<(u32, T)>) -> Vec<T> {
    let mut made = Vec::new();
    for (slot, value) in pairs {
        let slot = host_len(slot);
        if made.len() <= slot {
            made.resize_with(slot.saturating_add(1), T::default);
        }
        if let Some(place) = made.get_mut(slot) {
            *place = value;
        }
    }
    made
}

/// 三角形を描く命令。
#[derive(Debug, Save)]
pub struct Draw {
    /// 頂点シェーダー。
    #[save(1)]
    pub vertex: Program,
    /// 画素シェーダー。
    #[save(2)]
    pub pixel: Program,
    /// 資源の口の番号とテクスチャ。
    #[save(3)]
    pub textures: Vec<(u32, Texture)>,
    /// 取り方の口の番号と取り方。
    #[save(4)]
    pub samplers: Vec<(u32, Sampler)>,
    /// 頂点の要素。
    #[save(5)]
    pub elements: Vec<Element>,
    /// 頂点のバイト。
    #[save(6)]
    pub streams: Vec<Stream>,
    /// 三つずつ三角形になる、頂点の番号 (列の始まりから)。
    #[save(7)]
    pub indices: Vec<u32>,
    /// 描く範囲。
    #[save(8)]
    pub view: Viewport,
    /// 塗ってよい列と行。
    #[save(9)]
    pub bounds: [Range<u16>; 2],
    /// 塗らない向き。
    #[save(10)]
    pub cull: Cull,
    /// 反時計回りが表か。
    #[save(11)]
    pub counter: bool,
    /// 手前と奥でも切るか。
    #[save(12)]
    pub clips: bool,
    /// 描く先の面と並び。
    #[save(13)]
    pub color: (Slab, Pixels),
    /// 描く先への書き方。
    #[save(14)]
    pub merge: Merge,
    /// 深さの面と、試し方。
    #[save(15)]
    pub deep: Option<(Slab, Test)>,
    /// 頂点シェーダーに渡す番号。
    #[save(16, absent = Numbering::default())]
    pub numbering: Numbering,
}

/// 頂点シェーダーに渡す番号の元。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Numbering {
    /// 頂点の列の番号に足すと SV_VertexID になる値 (2 の 32 乗で折り返す)。
    #[save(1)]
    pub vertex: u32,
    /// SV_InstanceID。
    #[save(2)]
    pub instance: u32,
}

/// 描く先に塗る命令。描く先は色、在れば深さの順。
#[derive(Clone, Debug, Save)]
pub enum Action {
    /// 番号の描く先を塗りつぶす。
    #[save(1)]
    Fill(#[save(1)] usize, #[save(2)] Rc<Fill>),
    /// 三角形を描く。
    #[save(2)]
    Draw(#[save(1)] Rc<Draw>),
}

impl Action {
    /// 命令の読む、塗っていない中身の深さ。
    ///
    /// # 契約
    /// - 後: 標本する資源の深さの一番大きいもの @test(a_drawn_square_samples_an_unpainted_target)
    ///
    /// 篩型で絞らない: 連なりの深さはどの値でも (大きい方を選ぶだけ)
    pub(super) fn depth(&self) -> usize {
        match self {
            Action::Fill(..) => 0,
            Action::Draw(draw) => draw.textures.iter().map(|(_, texture)| texture.memory.depth()).max().absent(Absent::Empty, 0),
        }
    }

    /// 描く先のバイト `planes` に塗る。標本する中身は `painter` が塗る。
    ///
    /// # 契約
    /// - 後: 命令の画素だけが変わる @test(fills_keep_the_masked_bits) @test(a_drawn_square_samples_an_unpainted_target)
    /// - 変える: painter, planes
    pub(super) fn paint(&self, painter: &mut Painter, planes: &mut [Vec<u8>]) {
        match self {
            Action::Fill(at, fill) => {
                if let Some(plane) = planes.get_mut(*at) {
                    fill.paint(plane);
                }
            }
            Action::Draw(draw) => {
                if let Some((color, rest)) = planes.split_first_mut() {
                    draw.paint(painter, color, rest.first_mut().map(Vec::as_mut_slice).absent(Absent::Empty, &mut []));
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
    /// 頂点ごとに続けて並べた、画素シェーダーに補間せずに渡す語。
    held: Vec<u32>,
    /// 一つの頂点の語の数。
    held_width: usize,
}

impl Vertices {
    /// 番号 `index` の頂点の、補間しない語。
    ///
    /// # 契約
    /// - 後: 外の番号は無し @test(sake::guests d3d11flat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    fn held(&self, index: u32) -> &[u32] {
        let start = host_len(index).saturating_mul(self.held_width);
        self.held.get(start..start.saturating_add(self.held_width)).absent_default(Absent::PastEnd)
    }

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
            position: self.places.get(at).copied().absent(Absent::PastEnd, [f32::NAN; PARTS]),
            values: self.values.get(start..start.saturating_add(self.width)).absent_default(Absent::PastEnd),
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
    ///
    /// 篩型で絞らない: 座標と口はどの値でも (外の番号は拒むか端へ写す)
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
    samplers: Vec<Option<&'a Sampler>>,
}

impl Sampling for Sheets<'_> {
    /// 標本。
    ///
    /// # 契約
    /// - 後: 結び付けていない口は 0 @test(a_drawn_square_samples_an_unpainted_target)
    ///
    /// 篩型で絞らない: 座標と口はどの値でも (外の番号は拒むか端へ写す)
    fn sample(&self, view: usize, sampler: usize, at: &Register, level: Level<'_>) -> Register {
        let (Some(Some((texture, bytes))), Some(Some(sampler))) = (self.textures.get(view), self.samplers.get(sampler)) else { return [NONE; PARTS] };
        texture.sample(bytes, sampler, at, level)
    }
}

/// 頂点の要素の、四つの語。
///
/// # 契約
/// - 後: 無い要素は 0・0・0・1、頂点のバイトの外は 0 @test(vertex_fields_fill_the_missing_parts)
pub(super) fn field(bytes: &[u8], field: Field) -> [u32; PARTS] {
    let mut made = [0, 0, 0, 1.0f32.to_bits()];
    for (at, made) in made.iter_mut().enumerate() {
        match field {
            Field::Singles(count) if at >= count => {}
            Field::Singles(_) => *made = u32::from_le_bytes(bytes.as_chunks::<4>().0.get(at).copied().absent(Absent::PastEnd, [0; 4])),
            Field::Bytes => *made = (f32::from(bytes.get(at).copied().absent(Absent::PastEnd, 0)) / 255.0).to_bits(),
        }
    }
    made
}

/// 一度に通す頂点の数 ([`LANES`]) の、SV_VertexID の進み。
const BATCH: u32 = 16;
const _: () = assert!(LANES == 16);

impl Draw {
    /// 全ての頂点を頂点シェーダーに通す。
    ///
    /// # 契約
    /// - 後: 番号の使う頂点ごとの位置と、画素シェーダーの読む値 @test(a_drawn_square_samples_an_unpainted_target)
    fn vertices(&self) -> Vertices {
        let (reads, holds) = (&self.pixel.code.reads, &self.pixel.code.holds);
        let count = self.indices.iter().max().map(|most| host_len(*most).saturating_add(1)).absent(Absent::Empty, 0);
        let mut made = Vertices { places: Vec::with_capacity(count), values: Vec::with_capacity(count.saturating_mul(reads.len())), width: reads.len(), held: Vec::with_capacity(count.saturating_mul(holds.len())), held_width: holds.len() };
        let mut machine = Machine::new(&self.vertex.code, &self.vertex.constants);
        let mut base = self.numbering.vertex;
        for start in (0..count).step_by(LANES) {
            for (register, system) in &self.vertex.code.systems {
                let Some([made, ..]) = machine.inputs.get_mut(*register) else { continue };
                for (lane, made) in (0u32..).zip(made.iter_mut()) {
                    *made = match system {
                        System::VertexId => base.wrapping_add(lane),
                        System::InstanceId => self.numbering.instance,
                        // 画素の位置は画素シェーダーだけが宣言する。
                        System::Position => *made,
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
            machine.run(&Nothing);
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
    pub(super) fn pixel_reads(&self) -> usize {
        self.pixel.code.reads.len()
    }

    /// 画素シェーダーが補間せずに受け取る語の数。
    ///
    /// # 契約
    /// - 後: 三角形の持つ語の数 @test(cases_run_on_the_cpu)
    pub(super) fn pixel_holds(&self) -> usize {
        self.pixel.code.holds.len()
    }

    /// 塗る三角形を順に渡す。
    ///
    /// # 契約
    /// - 後: 番号の三つずつを切り分けた三角形を、元の順に `act` へ渡す @test(a_drawn_square_samples_an_unpainted_target)
    pub(super) fn each<F: FnMut(&Face, &[u32])>(&self, mut act: F) {
        let vertices = self.vertices();
        for [a, b, c] in self.indices.as_chunks::<3>().0 {
            // 補間しない語は、切る前の三角形の初めの頂点のもの。
            let held = vertices.held(*a);
            for face in faces(&[vertices.corner(*a), vertices.corner(*b), vertices.corner(*c)], &self.view, self.cull, self.clips) {
                act(&face, held);
            }
        }
    }

    /// 少ない三角形で、描く先の色の全ての画素を塗り替えるか。
    ///
    /// # 契約
    /// - 後: 真なら、前の色は答えに現れない @test(a_drawn_square_samples_an_unpainted_target)
    #[must_use]
    pub fn covers(&self) -> bool {
        /// 確かめる三角形の番号の数の限り。
        const FEW: usize = 6;
        let ([across, down], (surface, _)) = (&self.bounds, &self.color);
        let tested = self.deep.as_ref().is_some_and(|(_, test)| !test.always());
        if self.indices.len() > FEW || !self.merge.replaces() || self.pixel.code.discards || tested || *across != (0..surface.width) || *down != (0..surface.height) {
            return false;
        }
        let mut spans = vec![Vec::new(); usize::from(surface.height)];
        self.each(|face, _| {
            for (spans, y) in spans.iter_mut().zip(0i64..) {
                let span = face.outline.span(y, i64::from(surface.width));
                spans.push((span.start, span.end));
            }
        });
        spans.into_iter().all(|mut spans| {
            spans.sort_unstable();
            // 左から続けて塗れた所の端。
            spans.into_iter().fold(0, |reached, (start, end)| if start <= reached { reached.max(end) } else { reached }) >= i64::from(surface.width)
        })
    }

    /// 色の面 `color` と深さの面 `deep` に描く。
    ///
    /// # 契約
    /// - 後: 覆った画素だけを、三角形の順に、深さの試しと画素シェーダーと混ぜを通して塗る @test(a_drawn_square_samples_an_unpainted_target) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    /// - 変える: painter, color, deep
    pub(super) fn paint(&self, painter: &mut Painter, color: &mut [u8], deep: &mut [u8]) {
        let sheets = Sheets {
            textures: placed(self.textures.iter().map(|(slot, texture)| (*slot, Some((texture, painter.bytes(&texture.memory))))).collect()),
            samplers: placed(self.samplers.iter().map(|(slot, sampler)| (*slot, Some(sampler))).collect()),
        };
        let mut machine = Machine::new(&self.pixel.code, &self.pixel.constants);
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
                    self.block((face, firsts), ([left, top], &spans), &sheets, &mut machine, color, deep);
                }
            }
        });
    }

    /// 左上が `corner` の、横 [`ACROSS`] 縦 2 の画素の組を塗る。`spans` は二つの行の覆う列。
    ///
    /// # 契約
    /// - 後: 覆って、試しを通り、捨てられない画素だけを塗る @test(a_drawn_square_samples_an_unpainted_target) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    /// - 変える: machine, color, deep
    ///
    /// 篩型で絞らない: 位置はどの値でも (面の外は塗らない)
    fn block(&self, (face, firsts): (&Face, &[u32]), (corner, spans): ([u16; 2], &[Range<u16>; 2]), sheets: &Sheets<'_>, machine: &mut Machine<'_>, color: &mut [u8], deep: &mut [u8]) {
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
        let early = !code.discards && !code.depth;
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
        if !early {
            test(&mut wanted, if code.depth { machine.depth.map(f32::from_bits) } else { places.each().map(|[x, y]| face.depth.at(x, y)) });
        }
        let Some([red, green, blue, alpha]) = machine.outputs.first() else { return };
        let (surface, pixels) = &self.color;
        let sources = red.iter().zip(green).zip(blue.iter().zip(alpha));
        for ((wanted, [x, y]), ((red, green), (blue, alpha))) in wanted.into_iter().zip(places.each()).zip(sources) {
            if wanted {
                let column = usize::from(x);
                let line = surface.line(color, usize::from(y), column..column.saturating_add(1), pixels.size());
                self.merge.pixel(*pixels, [*red, *green, *blue, *alpha], line);
            }
        }
    }
}

/// 一度に進める画素の組の、左上の画素。
#[derive(Clone, Copy, Debug)]
struct Quads([u16; 2]);

impl Quads {
    /// 並びの番号ごとの、組の中の行。
    const ROWS: [usize; LANES] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1];

    /// 並びの番号ごとの画素。
    ///
    /// # 契約
    /// - 後: 上の行の左から [`ACROSS`] 個、下の行の左から [`ACROSS`] 個 @test(a_drawn_square_samples_an_unpainted_target)
    fn each(self) -> [[u16; 2]; LANES] {
        let Quads([left, top]) = self;
        let mut made = [[left, top]; LANES];
        for (row, y) in made.chunks_mut(ACROSS).zip([top, top.saturating_add(1)]) {
            for (place, more) in row.iter_mut().zip(0..) {
                *place = [left.saturating_add(more), y];
            }
        }
        made
    }
}
