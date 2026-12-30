//! ID2D1Factory::CreateDxgiSurfaceRenderTarget と D2D1CreateDeviceContext。どちらも、面の装置を元にした装置と、面のビットマップを
//! 描く先にした装置の文脈を一度に作る (guest/d2dstraight.golden)。

use sake_vector::form::{self, BGRA, DPI, RGBA};
use sake_winapi::args::ComObject;
use sake_winapi::step::Operation;

use super::making::written;
use super::*;
use crate::drawing::{given, words};
use crate::made::known_device;
use crate::straight::{BGRX, Described, judge};
use crate::surface::{self, Surface};

/// 面の装置を調べる頼み。
const fn sourcing(maker: Option<u32>, surface: u32, properties: u32, out: u32) -> Stepped {
    Ok(Step::Ask(Wanting::Source(surface), Surfaced::Sourcing { maker, surface, properties, out }))
}

/// 面の装置が分かった後、面の資源を調べる。BGRA の旗の無い装置の面は `out` に NULL を書いた E_INVALIDARG。
fn opening(surfacing: &mut Surfacing<'_>, next: Surfaced, source: Option<Id>) -> Stepped {
    let Surfaced::Sourcing { maker, surface, properties, out } = next else { return Err(refused(D2d1Case::NotObject)) };
    let Some(source) = source else { return turned_down(surfacing, out, Refused::Argument) };
    Ok(Step::Ask(Wanting::Find { surface, source: Some(source) }, Surfaced::Opening { maker, source, properties, out }))
}

/// ID2D1Factory::CreateDxgiSurfaceRenderTarget。
pub struct CreateSurfaceTarget;

impl Operation for CreateSurfaceTarget {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の面か記述か出力先
    /// - 後: 面の装置を調べる頼み @test(sake_d2d1_core::surfaces::tests::a_context_is_made_on_a_surface) @test(sake::guests d2dstraight::the_default_host_matches_windows)
    fn start(surfacing: Surfacing<'_>, (this, surface, properties, out): Self::Args) -> Stepped {
        if !surfacing.objects.is_factory(this.0) {
            return Err(refused(D2d1Case::NotObject));
        }
        given(&[Va::new(surface.0), properties, out])?;
        sourcing(Some(this.0), surface.0, properties.get(), out.get())
    }

    /// # 契約
    /// - 拒む: 測っていない面か記述
    /// - 後: 面を描く先にした文脈を作って S_OK。BGRA の旗の無い装置の面は E_INVALIDARG、他の作れない組は [`judge`] の答えで、どれも NULL を書く @test(sake::guests d2dstraight::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        match (next, replied) {
            (next, Replied::Source(source)) => opening(&mut surfacing, next, source),
            (Surfaced::Opening { maker, source, properties, out }, Replied::Found(found)) => {
                let [kind, code, alpha, across, down, usage, level] = words::<7>(&mut surfacing.guest, Va::new(properties))?;
                let dots = form::dots([across, down].map(Real::from_bits), [DPI; 2]);
                let surface = Surface { format: found.format, bind: found.bind };
                let wanted = Described { kind, code, alpha, usage, level };
                let (format, dots) = match judge(wanted, dots, surface) {
                    Ok(made) => made,
                    Err(why) => return turned_down(&mut surfacing, out, why),
                };
                let options = match surface::judge(surface, None) {
                    Ok((_, options)) => options,
                    Err(why) => return turned_down(&mut surfacing, out, why),
                };
                let made = Straight { maker, source, found, shown: Some((format, options)), dots };
                Ok(Step::Ask(Wanting::Build(made), Surfaced::Writing { out }))
            }
            (Surfaced::Writing { out }, Replied::Word(address)) => written(&mut surfacing, out, address),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// `HRESULT D2D1CreateDeviceContext(IDXGISurface *surface, const D2D1_CREATION_PROPERTIES *properties, ID2D1DeviceContext **context)`。
pub struct CreateContextAlone;

impl Operation for CreateContextAlone {
    type Args = (ComObject, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: NULL の面か出力先
    /// - 後: 知らない記述は E_INVALIDARG で NULL を書く。他は面の装置を調べる頼み @test(sake_d2d1_core::surfaces::tests::a_context_is_made_on_a_surface) @test(sake::guests d2dstraight::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (surface, properties, out): Self::Args) -> Stepped {
        given(&[Va::new(surface.0), out])?;
        if properties.get() != 0 && !known_device(words::<3>(&mut surfacing.guest, properties)?.into()) {
            return turned_down(&mut surfacing, out.get(), Refused::Argument);
        }
        sourcing(None, surface.0, 0, out.get())
    }

    /// # 契約
    /// - 拒む: 測っていない面
    /// - 後: 新しい工場の装置の、面を描く先にした文脈を作って S_OK。描く先にできない面の文脈は描く先が無い。BGRA の旗の無い装置の面は E_INVALIDARG、面の形式が描けない形式なら WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT で NULL を書く @test(sake::guests d2dstraight::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        match (next, replied) {
            (next, Replied::Source(source)) => opening(&mut surfacing, next, source),
            (Surfaced::Opening { maker, source, out, .. }, Replied::Found(found)) => {
                if !matches!(found.format, BGRA | RGBA | BGRX) {
                    return Err(refused(D2d1Case::UnmeasuredFormat));
                }
                let shown = match surface::judge(Surface { format: found.format, bind: found.bind }, None) {
                    Ok((format, options)) => (options != 0).then_some((format, options)),
                    Err(why) => return turned_down(&mut surfacing, out, why),
                };
                let made = Straight { maker, source, found, shown, dots: [DPI; 2] };
                Ok(Step::Ask(Wanting::Build(made), Surfaced::Writing { out }))
            }
            (Surfaced::Writing { out }, Replied::Word(address)) => written(&mut surfacing, out, address),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}
