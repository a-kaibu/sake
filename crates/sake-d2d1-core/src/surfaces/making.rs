//! CreateBitmapFromDxgiSurface、CreateBitmap1、GetSurface。

use sake_vector::form::{BGRA, DPI, LARGEST, PREMULTIPLIED};
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength, Span};
use sake_winapi::step::Operation;

use super::*;
use crate::drawing::{given, words};
use crate::surface::{Asked, Surface, TARGET, judge};

/// 描けると測った、面のビットマップの形式。
const DRAWN: Format = Format { code: BGRA, alpha: PREMULTIPLIED };

/// 出力先 `out` に書いて S_OK。
pub(super) fn written(surfacing: &mut Surfacing<'_>, out: u32, word: u32) -> Stepped {
    put(&mut surfacing.guest, Va::new(out), &[word])?;
    done(S_OK)
}

/// 描画先の装置の、元の Direct3D 11 の装置。
fn source_of(surfacing: &mut Surfacing<'_>, this: u32) -> Result<Option<Id>, Halt> {
    let device = surfacing.objects.maker(this).ok_or_else(|| refused(D2d1Case::NotObject))?;
    surfacing.objects.source(device).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// ID2D1DeviceContext::CreateBitmapFromDxgiSurface。
pub struct CreateBitmapFromSurface;

impl Operation for CreateBitmapFromSurface {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の面か出力先
    /// - 後: 面の資源を調べる頼み @test(sake_d2d1_core::surfaces::tests::a_surface_bitmap_is_made) @test(sake::guests d2dsurface::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (this, surface, properties, out): Self::Args) -> Stepped {
        target(&mut surfacing, this.0)?;
        given(&[Va::new(surface.0), out])?;
        let source = source_of(&mut surfacing, this.0)?;
        let next = Surfaced::Finding { this: this.0, properties: properties.get(), out: out.get() };
        Ok(Step::Ask(Wanting::Find { surface: surface.0, source }, next))
    }

    /// # 契約
    /// - 拒む: 色の文脈 (`ColorContext`) か、測っていない記述
    /// - 後: 点の数は記述のまま、記述が無ければ 96。作れない組は [`judge`] の答えで NULL を書く。他は面の参照を持つビットマップを作って書く @test(sake_d2d1_core::surfaces::tests::a_surface_bitmap_is_made) @test(sake::guests d2dsurface::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        match (next, replied) {
            (Surfaced::Finding { this, properties, out }, Replied::Found(found)) => {
                let (asked, dots) = if properties == 0 {
                    (None, [DPI; 2])
                } else {
                    let [format, alpha, across, down, options, colors] = words::<6>(&mut surfacing.guest, Va::new(properties))?;
                    if colors != 0 {
                        return Err(refused(D2d1Case::ColorContext));
                    }
                    (Some(Asked { format, alpha, options }), [across, down].map(Real::from_bits))
                };
                let (format, options) = match judge(Surface { format: found.format, bind: found.bind }, asked) {
                    Ok(made) => made,
                    Err(why) => return turned_down(&mut surfacing, out, why),
                };
                let held = Shared { surface: found.id, pixels: found.pixels, format, dots, options };
                Ok(Step::Ask(Wanting::Make { maker: this, held, retain: true }, Surfaced::Writing { out }))
            }
            (Surfaced::Writing { out }, Replied::Word(address)) => written(&mut surfacing, out, address),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// ID2D1DeviceContext::CreateBitmap1: 装置の元の Direct3D 11 の装置に、ビットマップの持つ面を作る。
pub struct CreateOwnBitmap;

impl Operation for CreateOwnBitmap {
    type Args = (ComObject, Span, Span, Va, DataLength, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の記述か出力先か、元の画素のある、BGRA の透けを掛けた値の TARGET でない記述か、装置の元の無い装置か、画素の無い大きさか大き過ぎる大きさ
    /// - 後: 中身が 0 の面を作る頼み @test(sake_d2d1_core::surfaces::tests::an_own_bitmap_is_measured_only_as_a_target) @test(sake::guests d2dswitch::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (this, width, height, from, _pitch, properties, out): Self::Args) -> Stepped {
        target(&mut surfacing, this.0)?;
        given(&[properties, out])?;
        let source = source_of(&mut surfacing, this.0)?;
        let [code, alpha, across, down, options, colors] = words::<6>(&mut surfacing.guest, properties)?;
        let pixels = [width.0, height.0];
        let measured = from.get() == 0 && colors == 0 && options == TARGET && (Format { code, alpha }) == DRAWN && pixels.iter().all(|side| (1..=LARGEST).contains(side));
        let (Some(source), true) = (source, measured) else {
            return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
        };
        let next = Surfaced::Owning { this: this.0, dots: [across, down], pixels, out: out.get() };
        Ok(Step::Ask(Wanting::Own { source, pixels, format: code }, next))
    }

    /// # 契約
    /// - 後: 面を指すビットマップを作って書く。点の数は記述のまま @test(sake::guests d2dswitch::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        match (next, replied) {
            (Surfaced::Owning { this, dots, pixels, out }, Replied::Surface(surface)) => {
                let held = Shared { surface, pixels, format: DRAWN, dots: dots.map(Real::from_bits), options: TARGET };
                Ok(Step::Ask(Wanting::Make { maker: this, held, retain: false }, Surfaced::Writing { out }))
            }
            (Surfaced::Writing { out }, Replied::Word(address)) => written(&mut surfacing, out, address),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// ID2D1Bitmap1::GetSurface。
pub struct GetSurface;

impl Operation for GetSurface {
    type Args = (ComObject, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 面から作ったビットマップでないか、NULL の出力先
    /// - 後: 面のポインタを頼む @test(sake_d2d1_core::surfaces::tests::a_surface_is_handed_back) @test(sake::guests d2dsurface::the_default_host_matches_windows)
    fn start(surfacing: Surfacing<'_>, (this, out): Self::Args) -> Stepped {
        given(&[out])?;
        let held = match surfacing.objects.bitmap_at(this.0) {
            Some(Some(held)) => held,
            Some(None) => return Err(refused(D2d1Case::PlainBitmapSurface)),
            None => return Err(refused(D2d1Case::NotObject)),
        };
        Ok(Step::Ask(Wanting::Hand(held.surface), Surfaced::Writing { out: out.get() }))
    }

    /// # 契約
    /// - 後: 面のポインタを書いて S_OK @test(sake::guests d2dsurface::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        let (Surfaced::Writing { out }, Replied::Word(pointer)) = (next, replied) else { return Err(refused(D2d1Case::NotObject)) };
        written(&mut surfacing, out, pointer)
    }
}
