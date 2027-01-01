//! 装置の文脈の DrawBitmap。DXGI の面のビットマップは、描く前に面の画素をホストに読ませる。

use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Painter, draw_bitmap, draw_interpolated_bitmap};
use crate::drawing::refused;
use crate::surfaces::{Replied, Wanting};

/// ID2D1RenderTarget::DrawBitmap の引数。
type Plainly = (ComObject, ComObject, Va, Real, EnumNumber, Va);
/// ID2D1DeviceContext::DrawBitmap の引数。
type Interpolated = (ComObject, ComObject, Va, Real, EnumNumber, Va, Va);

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
    };
    painting.forget();
    drawn.map(Step::Done)
}

/// 面の画素が要れば読ませ、要らなければすぐに描く。
fn asked(painter: Painter<'_>, this: u32, bitmap: u32, showing: Showing) -> Result<Step<Wanting, Showing>, Halt> {
    if painter.painting.surfaced(this, bitmap).map_err(refused)? {
        Ok(Step::Ask(Wanting::Snapshot(bitmap), showing))
    } else {
        shown(painter, showing)
    }
}

/// ID2D1RenderTarget::DrawBitmap (装置の文脈)。
pub struct DrawBitmap;

impl Operation for DrawBitmap {
    type Args = Plainly;
    type State<'a> = Painter<'a>;
    type Ask = Wanting;
    type Next = Showing;

    /// # 契約
    /// - 拒む: [`draw_bitmap`] の拒むものと、描く先と同じ面のビットマップ
    /// - 後: 面のビットマップは画素を読ませてから、他はすぐに [`draw_bitmap`] @test(sake::guests d2doff::the_default_host_matches_windows)
    fn start(painter: Painter<'_>, (this, bitmap, place, opacity, sampling, source): Plainly) -> Result<Step<Wanting, Showing>, Halt> {
        let showing = Showing::Plain { this: this.0, bitmap: bitmap.0, places: [place.get(), source.get()], opacity, sampling: sampling.0 };
        asked(painter, this.0, bitmap.0, showing)
    }

    /// # 契約
    /// - 後: 読んだ画素で描く @test(sake::guests d2doff::the_default_host_matches_windows)
    fn resume(painter: Painter<'_>, next: Showing, _: Replied) -> Result<Step<Wanting, Showing>, Halt> {
        shown(painter, next)
    }
}

/// ID2D1DeviceContext::DrawBitmap。
pub struct DrawInterpolatedBitmap;

impl Operation for DrawInterpolatedBitmap {
    type Args = Interpolated;
    type State<'a> = Painter<'a>;
    type Ask = Wanting;
    type Next = Showing;

    /// # 契約
    /// - 拒む: [`draw_interpolated_bitmap`] の拒むものと、描く先と同じ面のビットマップ
    /// - 後: 面のビットマップは画素を読ませてから、他はすぐに [`draw_interpolated_bitmap`] @test(sake::guests d2doff::the_default_host_matches_windows)
    fn start(painter: Painter<'_>, (this, bitmap, place, opacity, mode, source, view): Interpolated) -> Result<Step<Wanting, Showing>, Halt> {
        let showing = Showing::Interpolated { this: this.0, bitmap: bitmap.0, places: [place.get(), source.get(), view.get()], opacity, mode: mode.0 };
        asked(painter, this.0, bitmap.0, showing)
    }

    /// # 契約
    /// - 後: 読んだ画素で描く @test(sake::guests d2doff::the_default_host_matches_windows)
    fn resume(painter: Painter<'_>, next: Showing, _: Replied) -> Result<Step<Wanting, Showing>, Halt> {
        shown(painter, next)
    }
}
