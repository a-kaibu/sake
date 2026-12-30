//! glu32 の立体 (球・円柱・円盤) が opengl32 に出す呼び出しの列。
//!
//! Windows の glu32 が出す呼び出しを引数のビットまで測った並び (guest/gluquadric.golden) と同じ。

use crate::number::narrow;

pub mod calls;
mod style;
mod pen;
mod globe;
mod tube;
mod plate;

pub use style::{DrawStyle, Normals, Orientation};
use pen::{Pen, Ring, Turn, around, ordered, ratio, sign};
use plate::Plate;
use tube::Tube;

/// 三角関数の値を覚える表の大きさより一つ小さい数。球の分割と、円柱と円盤の周の分割はここで打ち切る。
const MOST: i32 = 239;

/// 立体の描き方の設定 (GLUquadric)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quadric {
    /// 法線の作り方。
    pub normals: Normals,
    /// テクスチャの座標を出すか。
    pub textured: bool,
    /// 法線の向き。
    pub orientation: Orientation,
    /// 描き方。
    pub style: DrawStyle,
}

impl Quadric {
    /// gluNewQuadric の設定。
    pub const NEW: Quadric = Quadric { normals: Normals::Smooth, textured: false, orientation: Orientation::Outside, style: DrawStyle::Fill };
}

/// glBegin の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    /// GL_POINTS。
    Points,
    /// GL_LINE_STRIP。
    Strip,
    /// GL_TRIANGLE_FAN。
    Fan,
    /// GL_QUAD_STRIP。
    Quads,
}

impl Outline {
    /// GL の番号。
    ///
    /// # 契約
    /// - 後: glBegin の引数 @test(windows_issues_the_same_calls)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Outline::Points => 0,
            Outline::Strip => 3,
            Outline::Fan => 6,
            Outline::Quads => 8,
        }
    }
}

/// opengl32 への一回の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    /// glBegin。
    Begin(Outline),
    /// glEnd。
    End,
    /// glNormal3f。
    Normal([f32; 3]),
    /// glTexCoord2f。
    TexCoord([f32; 2]),
    /// glVertex3f。
    Vertex([f32; 3]),
}

/// 呼び出しを順に受け取る所。
pub trait Sink {
    /// 途中で止める理由。
    type Stop;

    /// 呼び出しを一つ受け取る。
    ///
    /// # 契約
    /// - 拒む: 続けられなければ `Stop`
    ///
    /// # Errors
    /// 受け取る側が続けられないとき。
    fn put(&mut self, stroke: Stroke) -> Result<(), Self::Stop>;
}

/// gluSphere の引数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    /// 半径。
    pub radius: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 軸の向きの分割の数。
    pub stacks: i32,
}

/// gluCylinder の引数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    /// z が 0 の端の半径。
    pub base: f64,
    /// z が高さの端の半径。
    pub top: f64,
    /// 高さ。
    pub height: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 軸の向きの分割の数。
    pub stacks: i32,
}

/// gluPartialDisk の引数。gluDisk は 0 度から 360 度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    /// 内側の半径。
    pub inner: f64,
    /// 外側の半径。
    pub outer: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 半径の向きの分割の数。
    pub loops: i32,
    /// 初めの角 (度、y 軸から x 軸へ)。
    pub start: f64,
    /// 回る角 (度)。
    pub sweep: f64,
}

/// 描く立体。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// 球。
    Sphere(Sphere),
    /// 円柱と円錐。
    Cylinder(Cylinder),
    /// 円盤とその一部。
    Disk(Disk),
}

/// 描けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 引数の値が範囲の外 (GLU_INVALID_VALUE)。何も出さない。
    InvalidValue,
    /// 球と円柱の、法線が面ごとの塗り以外の描き方。Windows の glu32 は値を入れていないメモリを法線にする。
    UnsetNormals,
}

/// 立体を `sink` に出す。
///
/// # 契約
/// - 拒む: 範囲の外の引数と、値の無い法線になる描き方は [`Fault`] (何も出さない)。受け取る側が止めれば `Stop`
/// - 後: Windows の glu32 と同じ呼び出しの列 @test(windows_issues_the_same_calls)
///
/// # Errors
/// 受け取る側が止めたとき。
pub fn draw<S: Sink>(quadric: Quadric, shape: Shape, sink: &mut S) -> Result<Result<(), Fault>, S::Stop> {
    let flat_outline = quadric.normals == Normals::Flat && quadric.style != DrawStyle::Fill;
    let mut pen = Pen { quadric, sink };
    match shape {
        Shape::Sphere(sphere) => {
            if sphere.slices.min(MOST) < 2 || sphere.stacks < 1 || sphere.radius < 0.0 {
                return Ok(Err(Fault::InvalidValue));
            }
            if flat_outline {
                return Ok(Err(Fault::UnsetNormals));
            }
            pen.sphere(sphere)?;
        }
        Shape::Cylinder(mut cylinder) => {
            cylinder.slices = cylinder.slices.min(MOST);
            let Cylinder { base, top, height, slices, stacks } = cylinder;
            let shrink = narrow(base - top);
            let length = narrow(libm::sqrt(f64::from(shrink) * f64::from(shrink) + height * height));
            if slices < 2 || stacks < 1 || base < 0.0 || top < 0.0 || height < 0.0 || length == 0.0 {
                return Ok(Err(Fault::InvalidValue));
            }
            if flat_outline {
                return Ok(Err(Fault::UnsetNormals));
            }
            let lean = f64::from(sign(quadric.orientation)) * f64::from(narrow(height / f64::from(length)));
            pen.cylinder(Tube { cylinder, lean, rise: shrink / length })?;
        }
        Shape::Disk(disk) => {
            let Disk { inner, outer, slices, loops, .. } = disk;
            if slices.min(MOST) < 2 || loops < 1 || outer <= 0.0 || inner < 0.0 || inner > outer {
                return Ok(Err(Fault::InvalidValue));
            }
            pen.disk(Plate::new(disk))?;
        }
    }
    Ok(Ok(()))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
