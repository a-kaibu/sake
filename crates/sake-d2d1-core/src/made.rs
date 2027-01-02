//! 描画先がブラシとレイヤーを作る方法。物の区画を作るのは殻で、[`Keeping`] で頼む。

use sake_save::Save;
use sake_vector::brush::Look;
use sake_vector::image::Image;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::bbrush::BitmapBrush;
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::stops;

mod blocks;
mod devices;
mod others;
mod pixels;
mod collections;
mod shapes;
mod sinks;
#[cfg(test)]
mod tests;

pub use collections::{CreateContextStopCollection, CreateDeviceContext, CreateStopCollection};
pub use blocks::{CreateDrawingStateBlock1, Blocking, CreateDrawingStateBlock, get_desktop_dpi, reload_system_metrics};
pub use devices::{CreateDevice, CreateDeviceAlone, DeviceProperties, MakingDevice, known_device};
pub use pixels::CreateBitmap;
pub use sinks::OpenSink;
pub use others::{CreateBitmapBrush, CreateContextBitmapBrush, CreateImageBrush, CreateLayer, CreateCommandList, CreateEffect};
pub use shapes::{
    Building, CreateEllipseGeometry, CreateGeometryGroup, CreatePathGeometry, CreateRectangleGeometry, CreateRoundedRectangleGeometry,
    CreateStrokeStyle, CreateStrokeStyle1, CreateTransformedGeometry, Factories, Shape, Shaper,
};

/// S_OK。
pub(crate) const S_OK: u32 = 0;

/// 描画先が作る物の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// 単色のブラシ。
    Solid {
        /// 濃さと変換。
        look: Look,
        /// 赤、緑、青、透け。
        color: [Real; 4],
    },
    /// 線形グラデーションのブラシ。
    Linear {
        /// 濃さと変換。
        look: Look,
        /// 始めの点。
        start: [Real; 2],
        /// 終わりの点。
        end: [Real; 2],
        /// 色の並びのポインタ。
        stops: u32,
    },
    /// 円形グラデーションのブラシ。
    Radial {
        /// 濃さと変換。
        look: Look,
        /// 中心。
        center: [Real; 2],
        /// 色の始まる点の中心からのずれ。
        offset: [Real; 2],
        /// 横と縦の半径。
        radius: [Real; 2],
        /// 色の並びのポインタ。
        stops: u32,
    },
    /// ビットマップのブラシ。
    Bitmap(BitmapBrush),
    /// 画素を持つビットマップ。
    Pixels {
        /// 画素。
        image: Image,
        /// 横と縦の一インチの点の数。
        dots: [Real; 2],
        /// 装置の文脈が作ったなら D2D1_BITMAP_OPTIONS。
        options: Option<u32>,
    },
    /// 大きさを持つレイヤー。
    Layer([Real; 2]),
    /// 空の描画命令の記録。
    List,
    /// エフェクト。
    Effect(crate::effects::Effect),
    /// 道 (ポインタ) の口。装置に属さない。
    Sink(u32),
    /// 色の並び。
    Stops {
        /// 位置と、赤、緑、青、透け。
        stops: Vec<[u32; 5]>,
        /// 作り方。
        made: stops::Made,
        /// 範囲の外の塗り方。
        extend: u32,
    },
    /// 装置の描画先を持たない文脈と、その装置を作った工場。
    Context {
        /// 工場。
        factory: u32,
    },
}

/// 作る物を調べる口。
pub trait Resources {
    /// 番地 `at` の描画先が属する装置。
    fn target_device(&self, at: u32) -> Option<u32>;
    /// 番地 `at` のビットマップが属する装置。
    fn bitmap_device(&self, at: u32) -> Option<u32>;
    /// 番地 `at` の装置を作った工場。
    fn device_factory(&self, at: u32) -> Option<u32>;
    /// 番地 `at` が色の並びか。
    fn collection(&self, at: u32) -> bool;
    /// 番地 `at` の描画先の一インチの点の数。
    fn target_dots(&self, at: u32) -> Option<[Real; 2]>;
}

/// 物を作る方法の借りる状態。
pub struct Maker<'a> {
    /// 物。
    pub resources: &'a dyn Resources,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 参照 1 の物を装置 `device` に作り、そのポインタを返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keeping {
    /// 属する装置。
    pub device: u32,
    /// 作る物。
    pub kept: Kept,
}

impl Ask for Keeping {
    type Reply = u32;
}

/// 物を作った後の続き: ポインタの出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Placed {
    /// 出力先の番地。
    out: u32,
}

/// 作る方法の一手。区画を頼むのは `Request`。
type Built<Request> = Result<Step<Request, Placed>, Halt>;

/// ブラシとレイヤーを作る方法の一手。
type Made = Built<Keeping>;

/// 番地 `this` の描画先の装置。
fn device(maker: &Maker<'_>, this: ComObject) -> Result<u32, Halt> {
    maker.resources.target_device(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// `at` が色の並びであることを確かめる。
fn collection(maker: &Maker<'_>, at: ComObject) -> Result<(), Halt> {
    if maker.resources.collection(at.0) { Ok(()) } else { Err(refused(D2d1Case::NotObject)) }
}

/// 番地 `from` の D2D1_BRUSH_PROPERTIES。NULL なら初めの値。
fn look(guest: &mut Guest<'_>, from: Va) -> Result<Look, Halt> {
    if from.get() == 0 {
        return Ok(Look::PLAIN);
    }
    let [opacity, xx, xy, yx, yy, x, y] = words::<7>(guest, from)?.map(Real::from_bits);
    Ok(Look { opacity, matrix: [xx, xy, yx, yy, x, y] })
}

/// 装置 `device` に `kept` を作り、出力先 `out` に書くよう頼む。
const fn ask(device: u32, kept: Kept, out: Va) -> Made {
    Ok(Step::Ask(Keeping { device, kept }, Placed { out: out.get() }))
}

/// 作った物のポインタを出力先に書いて S_OK。
fn placed<Request: Ask>(mut guest: Guest<'_>, placed: Placed, address: u32) -> Built<Request> {
    guest.write(Va::new(placed.out), &address.to_le_bytes())?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// ID2D1RenderTarget::CreateSolidColorBrush。
pub struct CreateSolidColorBrush;

impl Operation for CreateSolidColorBrush {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の色か出力先
    /// - 後: 色と筆の値をそのまま持つブラシを頼む @test(sake_d2d1_core::made::tests::brushes_keep_what_they_read) @test(sake::guests d2dbrush::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, color, properties, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[color, out])?;
        let color = words::<4>(&mut maker.guest, color)?.map(Real::from_bits);
        let look = look(&mut maker.guest, properties)?;
        ask(device, Kept::Solid { look, color }, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1RenderTarget::CreateLinearGradientBrush。
pub struct CreateLinearGradientBrush;

impl Operation for CreateLinearGradientBrush {
    type Args = (ComObject, Va, Va, ComObject, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先か色の並びでないか、NULL の線か出力先
    /// - 後: 線の両端と筆の値を持つブラシを頼む @test(sake_d2d1_core::made::tests::brushes_keep_what_they_read) @test(sake::guests d2dbrush::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, line, properties, stops, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[line, out])?;
        collection(&maker, stops)?;
        let [x, y, right, bottom] = words::<4>(&mut maker.guest, line)?.map(Real::from_bits);
        let look = look(&mut maker.guest, properties)?;
        ask(device, Kept::Linear { look, start: [x, y], end: [right, bottom], stops: stops.0 }, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}

/// ID2D1RenderTarget::CreateRadialGradientBrush。
pub struct CreateRadialGradientBrush;

impl Operation for CreateRadialGradientBrush {
    type Args = (ComObject, Va, Va, ComObject, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 描画先か色の並びでないか、NULL の値か出力先
    /// - 後: 色の並びが NULL なら番地 0 を読んで止まる。他は中心、ずれ、半径を持つブラシを頼む @test(sake_d2d1_core::made::tests::brushes_keep_what_they_read) @test(sake::guests d2dradial::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, properties, brush, stops, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        given(&[properties, out])?;
        if stops.0 == 0 {
            words::<1>(&mut maker.guest, Va::new(0))?;
        }
        collection(&maker, stops)?;
        let [x, y, across, down, wide, tall] = words::<6>(&mut maker.guest, properties)?.map(Real::from_bits);
        let look = look(&mut maker.guest, brush)?;
        let kept = Kept::Radial { look, center: [x, y], offset: [across, down], radius: [wide, tall], stops: stops.0 };
        ask(device, kept, out)
    }

    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}
