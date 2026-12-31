//! 描く先のバイトへ塗る命令: 塗りつぶしと、シェーダーの三角形。
//!
//! 描く命令は、溜めた後で資源や状態が変わっても同じ画素になるように、描く時の全ての値を持つ。

mod pipeline;

pub use self::pipeline::{Coloring, Draw};

mod vertices;

mod stages;

pub use self::stages::{Linkage, Picture, Shaded};

pub(super) use self::vertices::field;
use self::vertices::{Vertices, Nothing, Sheets};

mod inputs;

pub use self::inputs::{Slab, Fill, Pixels, Field, Element, Stream, Program};
use self::inputs::placed;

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

/// 頂点シェーダーに渡す番号の元。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Numbering {
    /// 頂点の列の番号に足すと SV_VertexID になる値 (2 の 32 乗で折り返す)。
    pub vertex: u32,
    /// SV_InstanceID。
    pub instance: u32,
}

/// 描く先に塗る命令。描く先は色、在れば深さの順。
#[derive(Clone, Debug, Save)]
pub enum Action {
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
            Action::Draw(draw) => draw.textures.iter().map(|(_, texture)| texture.memory.depth()).max().absent(Absent::Empty, 0),
        }
    }

    /// 描く先のバイト `planes` に塗る。標本する中身は `painter` が塗る。
    ///
    /// # 契約
    /// - 後: 命令の画素だけが変わる @test(fills_keep_the_masked_bits) @test(a_drawn_square_samples_an_unpainted_target)
    pub(super) fn paint(&self, painter: &mut Painter, planes: &mut [Vec<u8>]) {
        match self {
            Action::Fill(at, fill) => {
                if let Some(plane) = planes.get_mut(*at) {
                    fill.paint(plane);
                }
            }
            Action::Draw(draw) => {
                let Some((first, rest)) = planes.split_first_mut() else { return };
                let (color, deep) = match &draw.color {
                    Some(_) => (first.as_mut_slice(), rest.first_mut().map(Vec::as_mut_slice).absent(Absent::Empty, &mut [])),
                    None => (&mut [][..], first.as_mut_slice()),
                };
                draw.paint(painter, color, deep);
            }
        }
    }
}

const _: () = assert!(LANES == 16);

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
