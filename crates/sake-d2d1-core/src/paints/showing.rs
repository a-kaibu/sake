//! 装置の文脈の DrawBitmap と DrawImage。DXGI の面のビットマップは、描く前に面の画素をホストに読ませる。

use core::marker::PhantomData;

use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Painter, draw_bitmap, draw_image, draw_interpolated_bitmap};
use crate::drawing::refused;
use crate::surfaces::{Replied, Wanting};

/// ID2D1RenderTarget::DrawBitmap の引数。
type Plainly = (ComObject, ComObject, Va, Real, EnumNumber, Va);
/// ID2D1DeviceContext::DrawBitmap の引数。
type Interpolated = (ComObject, ComObject, Va, Real, EnumNumber, Va, Va);
/// ID2D1DeviceContext::DrawImage の引数。
type Imaged = (ComObject, ComObject, Va, Va, EnumNumber, EnumNumber);

/// 面の画素を読んだ後に描く呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub enum Showing {
    /// ID2D1RenderTarget::DrawBitmap。
    Plain {
        /// 描画先。
        this: u32,
        /// ビットマップ。
        bitmap: u32,
        /// 置く所と元の所の番地。
        places: [u32; 2],
        /// 濃さ。
        opacity: Real,
        /// 引き方。
        sampling: u32,
    },
    /// ID2D1DeviceContext::DrawBitmap。
    Interpolated {
        /// 描画先。
        this: u32,
        /// ビットマップ。
        bitmap: u32,
        /// 置く所と元の所と透視の行列の番地。
        places: [u32; 3],
        /// 濃さ。
        opacity: Real,
        /// 補間の方法。
        mode: u32,
    },
    /// ID2D1DeviceContext::DrawImage。
    Image {
        /// 描画先。
        this: u32,
        /// 画像。
        image: u32,
        /// ずれと元の所の番地。
        places: [u32; 2],
        /// 補間の方法。
        mode: u32,
        /// 重ね方。
        composite: u32,
    },
}

/// 面の画素を読んだ後の呼び出し `showing` を描いて、画素を捨てる。
fn shown(painter: Painter<'_>, showing: Showing) -> Result<Step<Wanting, Showing>, Halt> {
    let Painter { painting, mut guest } = painter;
    let drawn = match showing {
        Showing::Plain { this, bitmap, places: [place, source], opacity, sampling } => {
            let args = (ComObject(this), ComObject(bitmap), Va::new(place), opacity, EnumNumber(sampling), Va::new(source));
            draw_bitmap(Painter { painting: &mut *painting, guest: guest.reborrow() }, args)
        }
        Showing::Interpolated { this, bitmap, places: [place, source, view], opacity, mode } => {
            let args = (ComObject(this), ComObject(bitmap), Va::new(place), opacity, EnumNumber(mode), Va::new(source), Va::new(view));
            draw_interpolated_bitmap(Painter { painting: &mut *painting, guest: guest.reborrow() }, args)
        }
        Showing::Image { this, image, places: [offset, rectangle], mode, composite } => {
            let args = (ComObject(this), ComObject(image), Va::new(offset), Va::new(rectangle), EnumNumber(mode), EnumNumber(composite));
            draw_image(Painter { painting: &mut *painting, guest: guest.reborrow() }, args)
        }
    };
    painting.forget();
    drawn.map(Step::Done)
}

/// DrawBitmap か DrawImage の一つの形の引数。
pub trait Call {
    /// 画素を読んだ後に描く呼び出し。
    fn showing(self) -> Showing;
}

impl Call for Plainly {
    fn showing(self) -> Showing {
        let (this, bitmap, place, opacity, sampling, source) = self;
        Showing::Plain { this: this.0, bitmap: bitmap.0, places: [place.get(), source.get()], opacity, sampling: sampling.0 }
    }
}

impl Call for Interpolated {
    fn showing(self) -> Showing {
        let (this, bitmap, place, opacity, mode, source, view) = self;
        Showing::Interpolated { this: this.0, bitmap: bitmap.0, places: [place.get(), source.get(), view.get()], opacity, mode: mode.0 }
    }
}

impl Call for Imaged {
    fn showing(self) -> Showing {
        let (this, image, offset, rectangle, mode, composite) = self;
        Showing::Image { this: this.0, image: image.0, places: [offset.get(), rectangle.get()], mode: mode.0, composite: composite.0 }
    }
}

/// 引数が `A` の形の、面の画素を読んでから描く呼び出し。
pub struct Drawn<A>(PhantomData<A>);

/// ID2D1RenderTarget::DrawBitmap (装置の文脈)。
pub type DrawBitmap = Drawn<Plainly>;

/// ID2D1DeviceContext::DrawBitmap。
pub type DrawInterpolatedBitmap = Drawn<Interpolated>;

/// ID2D1DeviceContext::DrawImage。
pub type DrawImage = Drawn<Imaged>;

impl<A: Call + sake_winapi::portable::PortableArgs> Operation for Drawn<A> {
    type Args = A;
    type State<'a> = Painter<'a>;
    type Ask = Wanting;
    type Next = Showing;

    /// # 契約
    /// - 拒む: [`draw_bitmap`]、[`draw_interpolated_bitmap`]、[`draw_image`] の拒むものと、描く先と同じ面の別のビットマップ
    /// - 後: 面のビットマップは画素を読ませてから、他はすぐに描く @test(sake::guests d2doff::the_default_host_matches_windows) @test(sake::guests d2doffimage::the_default_host_matches_windows)
    fn start(painter: Painter<'_>, args: A) -> Result<Step<Wanting, Showing>, Halt> {
        let showing = args.showing();
        let (this, bitmap) = showing.parties();
        if painter.painting.surfaced(this, bitmap).map_err(refused)? {
            Ok(Step::Ask(Wanting::Snapshot(bitmap), showing))
        } else {
            shown(painter, showing)
        }
    }

    /// # 契約
    /// - 後: 読んだ画素で描く @test(sake::guests d2doff::the_default_host_matches_windows)
    fn resume(painter: Painter<'_>, next: Showing, _: Replied) -> Result<Step<Wanting, Showing>, Halt> {
        shown(painter, next)
    }
}

impl Showing {
    /// 描画先と、描く源の番地。
    const fn parties(self) -> (u32, u32) {
        match self {
            Showing::Plain { this, bitmap, .. } | Showing::Interpolated { this, bitmap, .. } => (this, bitmap),
            Showing::Image { this, image, .. } => (this, image),
        }
    }
}
