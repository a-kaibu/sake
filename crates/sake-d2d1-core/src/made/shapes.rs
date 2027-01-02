//! 工場がジオメトリと線の形を作る方法。区画を作るのは殻で、[`Building`] で頼む。

use sake_vector::real::Real;
use sake_vector::stroke::{Stroke, Transformed, acceptable};
use sake_winapi::args::{ComObject, DataLength, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Built, Placed, placed};
use crate::state::Block;
use crate::cases::E_INVALIDARG;
use crate::cases::WRONG_FACTORY;
use crate::arguments::known_fill;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};

/// 工場が作る物の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 長方形 (左、上、右、下)。
    Rectangle([Real; 4]),
    /// 角の丸い長方形 (長方形と、横と縦の半径)。
    Rounded([Real; 6]),
    /// 楕円 (中心と、横と縦の半径)。
    Ellipse([Real; 4]),
    /// 図形の集まり: 塗り方と図形のポインタ。
    Group {
        /// 塗り方。
        mode: u32,
        /// 図形のポインタ。
        sources: Vec<u32>,
    },
    /// 変換した図形: 元の図形のポインタと行列。
    Transformed(u32, [Real; 6]),
    /// まだ開いていない道。
    Path,
    /// 線の書式。
    Stroke(Stroke),
    /// 描画の状態の語と、持つ描画の設定 (無ければ 0)。
    Block(Block, u32),
}

/// 工場と図形を調べる口。
pub trait Factories {
    /// 番地 `at` が工場か。
    fn is_factory(&self, at: u32) -> bool;
    /// 番地 `at` の図形を作った工場。図形でなければ `None`。
    fn geometry_factory(&self, at: u32) -> Option<u32>;
}

/// 工場が作る方法の借りる状態。
pub struct Shaper<'a> {
    /// 工場と図形。
    pub factories: &'a dyn Factories,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 参照 1 の物を工場 `factory` に作り、そのポインタを返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Building {
    /// 作る工場。
    pub factory: u32,
    /// 作る物。
    pub shape: Shape,
}

impl Ask for Building {
    type Reply = u32;
}

/// 工場が作る方法の一手。
type Shaped = Built<Building>;

/// `this` が工場で、出力先があれば、`shape` を頼む。
fn build(shaper: &Shaper<'_>, this: ComObject, shape: Shape, out: Va) -> Shaped {
    if !shaper.factories.is_factory(this.0) {
        return Err(refused(D2d1Case::NotObject));
    }
    given(&[out])?;
    Ok(Step::Ask(Building { factory: this.0, shape }, Placed { out: out.get() }))
}

/// 出力先に NULL を書いて `failure` を返す。
fn rejected(mut guest: Guest<'_>, out: Va, failure: u32) -> Shaped {
    put(&mut guest, out, &[0])?;
    Ok(Step::Done(Answer::new(failure)))
}

/// 図形 `geometry` が工場 `this` のものか。図形でなければ止まる。
fn own(shaper: &Shaper<'_>, this: ComObject, geometry: u32) -> Result<bool, Halt> {
    let factory = shaper.factories.geometry_factory(geometry).ok_or_else(|| refused(D2d1Case::NotObject))?;
    Ok(factory == this.0)
}

/// 番地 `from` の `count` 個の語。
fn list(guest: &mut Guest<'_>, from: Va, count: u32) -> Result<Vec<u32>, Halt> {
    let mut found = Vec::new();
    let mut at = from.get();
    for _ in 0..count {
        found.push(u32::from_le_bytes(guest.read::<4>(Va::new(at))?));
        at = at.wrapping_add(4);
    }
    Ok(found)
}

/// `WORDS` 語の値から図形を作る。
fn valued<const WORDS: usize>(mut shaper: Shaper<'_>, (this, from, out): (ComObject, Va, Va), shape: fn([Real; WORDS]) -> Shape) -> Shaped {
    given(&[from, out])?;
    let values = words::<WORDS>(&mut shaper.guest, from)?.map(Real::from_bits);
    build(&shaper, this, shape(values), out)
}

/// 値だけから作る図形の方法を定める。
macro_rules! valued_shape {
    ($(#[$doc:meta])* $name:ident, $shape:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, Va, Va);
            type State<'a> = Shaper<'a>;
            type Ask = Building;
            type Next = Placed;

            fn start(shaper: Shaper<'_>, args: Self::Args) -> Shaped {
                valued(shaper, args, $shape)
            }

            fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
                placed(shaper.guest, next, address)
            }
        }
    };
}

valued_shape!(
    /// ID2D1Factory::CreateRectangleGeometry。
    CreateRectangleGeometry,
    Shape::Rectangle
);
valued_shape!(
    /// ID2D1Factory::CreateRoundedRectangleGeometry。
    CreateRoundedRectangleGeometry,
    Shape::Rounded
);
valued_shape!(
    /// ID2D1Factory::CreateEllipseGeometry。
    CreateEllipseGeometry,
    Shape::Ellipse
);

/// ID2D1Factory::CreateGeometryGroup。
pub struct CreateGeometryGroup;

impl Operation for CreateGeometryGroup {
    type Args = (ComObject, EnumNumber, Va, DataLength, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Building;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 工場でないか、図形でない物を含む
    /// - 後: 知らない塗り方は E_INVALIDARG、別の工場の図形は D2DERR_WRONG_FACTORY で出力先に NULL。他は集まりを頼む @test(sake_d2d1_core::made::tests::groups_and_transforms_are_checked) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (this, mode, from, count, out): Self::Args) -> Shaped {
        if !shaper.factories.is_factory(this.0) {
            return Err(refused(D2d1Case::NotObject));
        }
        if !known_fill(mode.0) {
            return rejected(shaper.guest, out, E_INVALIDARG);
        }
        let sources = list(&mut shaper.guest, from, count.0)?;
        for source in &sources {
            if !own(&shaper, this, *source)? {
                return rejected(shaper.guest, out, WRONG_FACTORY);
            }
        }
        build(&shaper, this, Shape::Group { mode: mode.0, sources }, out)
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
        placed(shaper.guest, next, address)
    }
}

/// ID2D1Factory::CreateTransformedGeometry。
pub struct CreateTransformedGeometry;

impl Operation for CreateTransformedGeometry {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Building;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 図形でない元か、NULL の行列か出力先
    /// - 後: 別の工場の図形は D2DERR_WRONG_FACTORY で出力先に NULL。他は変換した図形を頼む @test(sake_d2d1_core::made::tests::groups_and_transforms_are_checked) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (this, source, matrix, out): Self::Args) -> Shaped {
        given(&[matrix, out])?;
        let matrix = words::<6>(&mut shaper.guest, matrix)?.map(Real::from_bits);
        if !own(&shaper, this, source.0)? {
            return rejected(shaper.guest, out, WRONG_FACTORY);
        }
        build(&shaper, this, Shape::Transformed(source.0, matrix), out)
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
        placed(shaper.guest, next, address)
    }
}

/// ID2D1Factory::CreatePathGeometry。
pub struct CreatePathGeometry;

impl Operation for CreatePathGeometry {
    type Args = (ComObject, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Building;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の出力先
    /// - 後: まだ開いていない道を頼む @test(sake_d2d1_core::made::tests::groups_and_transforms_are_checked) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(shaper: Shaper<'_>, (this, out): Self::Args) -> Shaped {
        build(&shaper, this, Shape::Path, out)
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
        placed(shaper.guest, next, address)
    }
}

/// 線の書式の引数。
type StrokeArgs = (ComObject, Va, Va, DataLength, Va);

/// 破線の並びを読んで、線の書式 `made` に持たせて頼む。
fn styled(mut shaper: Shaper<'_>, (this, _, dashes, count, out): StrokeArgs, made: impl FnOnce(Vec<u32>) -> Stroke) -> Shaped {
    let custom = list(&mut shaper.guest, dashes, if dashes.get() == 0 { 0 } else { count.0 })?;
    build(&shaper, this, Shape::Stroke(made(custom)), out)
}

/// ID2D1Factory::CreateStrokeStyle。
pub struct CreateStrokeStyle;

impl Operation for CreateStrokeStyle {
    type Args = StrokeArgs;
    type State<'a> = Shaper<'a>;
    type Ask = Building;
    type Next = Placed;

    /// # 契約
    /// - 拒む: NULL の書式か出力先、工場でない
    /// - 後: 受けない値は E_INVALIDARG で出力先に NULL。他は線の書式を頼む @test(sake_d2d1_core::made::tests::stroke_styles_are_checked) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, args: Self::Args) -> Shaped {
        let (_, from, dashes, count, out) = args;
        given(&[from, out])?;
        let properties = words::<7>(&mut shaper.guest, from)?;
        if !acceptable(properties, dashes.get() != 0, count.0) {
            return rejected(shaper.guest, out, E_INVALIDARG);
        }
        styled(shaper, args, |custom| Stroke::new(properties, custom))
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
        placed(shaper.guest, next, address)
    }
}

/// ID2D1Factory1::CreateStrokeStyle。
pub struct CreateStrokeStyle1;

impl Operation for CreateStrokeStyle1 {
    type Args = StrokeArgs;
    type State<'a> = Shaper<'a>;
    type Ask = Building;
    type Next = Placed;

    /// # 契約
    /// - 拒む: NULL の書式か出力先、工場でない
    /// - 後: 受けない値と線の変換の種類は E_INVALIDARG で出力先に NULL。他は線の書式を頼む @test(sake_d2d1_core::made::tests::stroke_styles_are_checked) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, args: Self::Args) -> Shaped {
        let (_, from, dashes, count, out) = args;
        given(&[from, out])?;
        let [start, end, dash, join, miter, style, offset, transform] = words::<8>(&mut shaper.guest, from)?;
        let properties = [start, end, dash, join, miter, style, offset];
        let Some(transform) = Transformed::of(transform).filter(|_| acceptable(properties, dashes.get() != 0, count.0)) else {
            return rejected(shaper.guest, out, E_INVALIDARG);
        };
        styled(shaper, args, |custom| Stroke { transform, ..Stroke::new(properties, custom) })
    }

    fn resume(shaper: Shaper<'_>, next: Placed, address: u32) -> Shaped {
        placed(shaper.guest, next, address)
    }
}
