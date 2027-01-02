//! CreateBitmapFromDxgiSurface、CreateBitmap1、GetSurface。

use crate::held::Backing;
use sake_vector::form::{self, BGRA, DPI, LARGEST, PREMULTIPLIED, Requested};
use sake_vector::image::{Area, Image};
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength, Span};
use sake_winapi::step::Operation;

use super::*;
use crate::bitmaps::fill_rows;
use crate::drawing::{given, words};
use crate::surface::{READBACK, Asked, Surface, TARGET, judge, plain_format};

/// 描けると測った、面のビットマップの形式。
const DRAWN: Format = Format { code: BGRA, alpha: PREMULTIPLIED };

/// 出力先 `out` に書いて S_OK。
pub(super) fn written(surfacing: &mut Surfacing<'_>, out: u32, word: u32) -> Stepped {
    put(&mut surfacing.guest, Va::new(out), &[word])?;
    done(S_OK)
}

/// 描画先の装置の、元の Direct3D 11 の装置。
pub(super) fn source_of(surfacing: &mut Surfacing<'_>, this: u32) -> Result<Option<Id>, Halt> {
    let device = surfacing.objects.maker(this).ok_or_else(|| refused(D2d1Case::NotObject))?;
    surfacing.objects.source(device).map_err(|NotDevice| refused(D2d1Case::NotObject))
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

/// D2D1_BITMAP_OPTIONS の、単独では作れないか知らない値。
const REFUSED_OPTIONS: [u32; 3] = [2, 8, 0x40];

/// CreateBitmap1 の記述の欄と、元の画素。
#[derive(Clone, Copy)]
struct Wish {
    format: Requested,
    dots: [u32; 2],
    pixels: [u32; 2],
    from: Va,
    pitch: u32,
}

/// 選択肢の無いビットマップ。面は持たず、元の画素があれば写す。
fn plain(surfacing: &mut Surfacing<'_>, this: u32, Wish { format, dots, pixels, from, pitch }: Wish, out: u32) -> Stepped {
    let Some(dots) = form::dots(dots.map(Real::from_bits), [DPI; 2]) else {
        return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
    };
    let format = match plain_format(format) {
        Ok(format) => format,
        Err(why) => return turned_down(surfacing, out, why),
    };
    if (from.get() != 0 && pitch == 0) || pixels.iter().any(|side| *side > LARGEST) {
        return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
    }
    let mut image = Image::new(pixels, format).ok_or_else(|| refused(D2d1Case::HugeImage))?;
    if from.get() != 0 {
        fill_rows(&mut surfacing.guest, &mut image, Area::whole(pixels.into()), (from, pitch))?;
    }
    Ok(Step::Ask(Wanting::Plain { maker: this, image, dots, options: 0 }, Surfaced::Writing { out }))
}

/// CPU で読むビットマップ。面は持たない。元の画素の無い BGRA の掛けた値を測った (guest/d2dmap.golden)。
fn readback(this: u32, Wish { format, dots, pixels, from, .. }: Wish, out: u32) -> Stepped {
    let Requested { code, alpha } = format;
    let measured = from.get() == 0 && (Format { code, alpha }) == DRAWN && pixels.iter().all(|side| (1..=LARGEST).contains(side));
    let (Some(dots), true) = (form::dots(dots.map(Real::from_bits), [DPI; 2]), measured) else {
        return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
    };
    let image = Image::new(pixels, DRAWN).ok_or_else(|| refused(D2d1Case::HugeImage))?;
    Ok(Step::Ask(Wanting::Plain { maker: this, image, dots, options: READBACK }, Surfaced::Writing { out }))
}

/// ID2D1DeviceContext::CreateBitmap1: 装置の元の Direct3D 11 の装置に、ビットマップの持つ面を作る。
pub struct CreateOwnBitmap;

impl Operation for CreateOwnBitmap {
    type Args = (ComObject, Span, Span, Va, DataLength, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の記述か出力先か、色の文脈、TARGET の面で測っていない記述か装置の元の無い装置
    /// - 後: 単独で作れない選択肢は E_INVALIDARG で NULL を書く。CPU で読む選択肢は面を持たないビットマップを頼む。選択肢が無ければ面を持たないビットマップを頼み、形式の誤りは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。TARGET なら元の画素か 0 の面を作る頼みで、元の画素の一行が 0 バイトなら E_INVALIDARG @test(sake_d2d1_core::surfaces::tests::an_own_bitmap_is_measured_only_as_a_target) @test(sake::guests d2dmake1::the_default_host_matches_windows) @test(sake::guests d2dseed::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (this, width, height, from, pitch, properties, out): Self::Args) -> Stepped {
        target(&mut surfacing, this.0)?;
        given(&[properties, out])?;
        let [code, alpha, across, down, options, colors] = words::<6>(&mut surfacing.guest, properties)?;
        let pixels = [width.0, height.0];
        if colors == 0 && REFUSED_OPTIONS.contains(&options) {
            return turned_down(&mut surfacing, out.get(), Refused::Argument);
        }
        if colors == 0 && options == 0 {
            let wish = Wish { format: Requested { code, alpha }, dots: [across, down], pixels, from, pitch: pitch.0 };
            return plain(&mut surfacing, this.0, wish, out.get());
        }
        if colors == 0 && options == READBACK {
            let wish = Wish { format: Requested { code, alpha }, dots: [across, down], pixels, from, pitch: pitch.0 };
            return readback(this.0, wish, out.get());
        }
        let source = source_of(&mut surfacing, this.0)?;
        // 元の画素があって一行のバイト数が 0 なら E_INVALIDARG (guest/d2dseed.golden)。
        if from.get() != 0 && pitch.0 == 0 && colors == 0 && options == TARGET {
            return turned_down(&mut surfacing, out.get(), Refused::Argument);
        }
        let measured = colors == 0 && options == TARGET && (Format { code, alpha }) == DRAWN && pixels.iter().all(|side| (1..=LARGEST).contains(side));
        let (Some(source), true) = (source, measured) else {
            return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
        };
        let Some(dots) = form::dots([across, down].map(Real::from_bits), [DPI; 2]) else {
            return Err(refused(D2d1Case::UnmeasuredOwnBitmap));
        };
        let next = Surfaced::Owning { this: this.0, dots: dots.map(Real::bits), pixels, out: out.get() };
        let seed = if from.get() == 0 {
            None
        } else {
            let mut image = Image::new(pixels, DRAWN).ok_or_else(|| refused(D2d1Case::HugeImage))?;
            fill_rows(&mut surfacing.guest, &mut image, Area::whole(pixels.into()), (from, pitch.0))?;
            Some(image)
        };
        Ok(Step::Ask(Wanting::Own { source, pixels, format: code, seed }, next))
    }

    /// # 契約
    /// - 後: 面を指すビットマップを作って書く。点の数は記述の値で、0 と 0 は 96 @test(sake::guests d2dmake1::the_default_host_matches_windows) @test(sake::guests d2dswitch::the_default_host_matches_windows)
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
            Some(Backing::Surface(held)) => held,
            Some(Backing::Own) => return Err(refused(D2d1Case::PlainBitmapSurface)),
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
