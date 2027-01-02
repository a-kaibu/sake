//! IDirect3DSurface9 の GetDC と ReleaseDC。DC そのものは GDI のものなので、借りることと返すことを頼む。

use sake_gdi32_core::dc::Lent;
use sake_gdi32_core::state::Dib;
use sake_core::end::Broken;
use sake_gdi32_core::surface::{Depth, Layout};
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::args::{ComObject, Hdc};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::image::window::{Frame, Opening};
use super::bits::{A1R5G5B5, R5G6B5, X1R5G5B5};
use super::calling::{Calling, refused};
use super::cases::D3d9Case;
use super::image::{Hold, Image};
use super::locking::spot::Spot;
use super::surface::Shape;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 面の画素 `0` を描く先にするメモリ DC を借りる頼み。
pub struct LendDc(pub Dib);

impl Ask for LendDc {
    type Reply = Lent;
}

/// 借りた DC を返す頼み。
pub struct TakeBack(pub Lent);

impl Ask for TakeBack {
    type Reply = ();
}

/// DC を借りた後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lending {
    /// 面。
    this: u32,
    /// DC のハンドルを書く番地。
    out: Va,
}

const fn broken(why: &'static str) -> Halt {
    Halt::Broken(Broken::State(why))
}

/// GetDC で貸せる面の、画素の並び。貸せない面は `None`。
///
/// # 契約
/// - 拒む: 行の幅かバイト数が 32 ビットに収まらなければ止まる
/// - 後: 画素がゲストのメモリにあって貸していない面の、面の画素を指す DIB。16 ビットの色は R5G6B5・X1R5G5B5・A1R5G5B5 だけ
fn dib(image: &Image) -> Result<Option<Dib>, Halt> {
    let (Some(bits), true) = (image.memory(), image.idle()) else {
        return Ok(None);
    };
    let shape: Shape = image.shape;
    // 16 ビットの色は R5G6B5・X1R5G5B5・A1R5G5B5 だけが DC を貸す (guest/d3d9format.golden)。
    let depth = match shape.format {
        R5G6B5 => Depth::Rgb565,
        X1R5G5B5 | A1R5G5B5 => Depth::Rgb555,
        _ if shape.converted().is_some() => return Ok(None),
        _ => Depth::Rgb32,
    };
    let pitch = shape.row_bytes().ok_or_else(|| broken("面の行の幅"))?;
    let layout = Layout::borrowed(Size { width: shape.width, height: shape.height }, depth, pitch).ok_or_else(|| broken("面の DC の並び"))?;
    let mapped = shape.total_bytes().ok_or_else(|| broken("面のバイト数"))?;
    Ok(Some(Dib { bits, mapped, layout, palette: Vec::new() }))
}

/// 窓を見せる面の、窓の画素を指す DIB。
fn window_dib(frame: Frame, shape: Shape, bits: Va) -> Result<Dib, Halt> {
    let layout = Layout::borrowed(Size { width: shape.width, height: shape.height }, Depth::Rgb32, frame.pitch).ok_or_else(|| broken("面の DC の並び"))?;
    Ok(Dib { bits, mapped: frame.bytes(), layout, palette: Vec::new() })
}

/// IDirect3DSurface9::GetDC。
///
/// 実機 (guest/d3d9tex.golden): Lock か GetDC をしている面と Lock できない面は D3DERR_INVALIDCALL で何も書かない。最後の
/// エラーは変わらない。テクスチャの面なら全体が汚れる。GDI の描いた画素の 4 バイト目は 0 になる。
pub struct GetSurfaceDc;

impl Operation for GetSurfaceDc {
    type Args = (ComObject, Va);
    type State<'a> = Calling<'a>;
    type Ask = LendDc;
    type Next = Lending;

    /// # 契約
    /// - 拒む: 面でないか、Lock できる深度の面か、書けない窓なら止まる
    /// - 後: 貸せる面なら DC を借り (窓を見せる面は今の画素を窓に写してから)、他は INVALIDCALL で何も変わらない @test(tests::a_dc_is_lent_once_and_returned) @test(sake::guests d3d9rtlock::the_default_host_matches_windows)
    fn start(mut state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Step<LendDc, Lending>, Halt> {
        let image = Spot::Surface(this.0).image_mut(state.objects)?;
        let dib = match image.opening {
            Opening::Depth => return Err(refused(D3d9Case::LockTarget)),
            Opening::Window(base) if image.idle() => {
                let shape = image.shape;
                let frame = Frame::of(Size { width: shape.width, height: shape.height }).ok_or_else(|| broken("面の窓の大きさ"))?;
                let drawing = image.pixels.host_mut().ok_or_else(|| broken("窓のある面の画素がホストに無い"))?;
                frame.show(&mut state.guest, drawing, base)?;
                Some(window_dib(frame, shape, base)?)
            }
            Opening::Window(_) => None,
            Opening::Shut => dib(image)?,
        };
        Ok(match dib {
            Some(dib) => Step::Ask(LendDc(dib), Lending { this: this.0, out }),
            None => Step::Done(Answer::new(INVALIDCALL)),
        })
    }

    /// # 契約
    /// - 拒む: 書けない出力先なら止まる
    /// - 後: 面は DC を貸し、テクスチャの一番大きい段なら全体が汚れ、`out` はハンドル @test(tests::a_dc_is_lent_once_and_returned)
    fn resume(mut state: Calling<'_>, Lending { this, out }: Lending, lent: Lent) -> Result<Step<LendDc, Lending>, Halt> {
        let handle = lent.handle();
        let spot = Spot::Surface(this);
        let image = spot.image_mut(state.objects)?;
        image.hold = Hold::Dc(lent);
        let bounds = image.shape.bounds();
        spot.soil(state.objects, bounds)?;
        state.guest.write(out, &handle.to_le_bytes()).map_err(|_| refused(D3d9Case::UnwritableOut))?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}

/// IDirect3DSurface9::ReleaseDC。
pub struct ReleaseSurfaceDc;

impl Operation for ReleaseSurfaceDc {
    type Args = (ComObject, Hdc);
    type State<'a> = Calling<'a>;
    type Ask = TakeBack;
    type Next = u32;

    /// # 契約
    /// - 拒む: 面でなければ止まる
    /// - 後: `hdc` が貸している DC なら面は貸すのをやめて DC を返し、他は INVALIDCALL で何も変わらない @test(tests::a_dc_is_lent_once_and_returned)
    fn start(state: Calling<'_>, (this, hdc): (ComObject, Hdc)) -> Result<Step<TakeBack, u32>, Halt> {
        let image = Spot::Surface(this.0).image_mut(state.objects)?;
        Ok(match core::mem::take(&mut image.hold) {
            Hold::Dc(lent) if lent.handle() == hdc.0 => Step::Ask(TakeBack(lent), this.0),
            other @ (Hold::Free | Hold::Locked | Hold::Dc(_)) => {
                image.hold = other;
                Step::Done(Answer::new(INVALIDCALL))
            }
        })
    }

    /// # 契約
    /// - 拒む: 読めない窓なら止まる
    /// - 後: 窓を見せる面は窓の画素を受け取る。D3D_OK @test(tests::a_dc_is_lent_once_and_returned) @test(sake::guests d3d9rtlock::the_default_host_matches_windows)
    fn resume(mut state: Calling<'_>, this: u32, (): ()) -> Result<Step<TakeBack, u32>, Halt> {
        let image = Spot::Surface(this).image_mut(state.objects)?;
        if let Opening::Window(base) = image.opening {
            let frame = Frame::of(Size { width: image.shape.width, height: image.shape.height }).ok_or_else(|| broken("面の窓の大きさ"))?;
            let drawing = image.pixels.host_mut().ok_or_else(|| broken("窓のある面の画素がホストに無い"))?;
            frame.take(&mut state.guest, drawing, base)?;
        }
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}
