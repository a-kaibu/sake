//! 面のビットマップの方法の、ホストへの頼み。方法は [`sake_d2d1_core::surfaces`]。
//!
//! このビットマップは画素を持たず、面の資源を指す。面の参照を二つ持ち、消えるときに返す (guest/d2dsurface.golden の
//! surface.refs と surface.left)。大きさ・形式・点の数の答えは、他のビットマップと同じ方法 ([`super::bitmap`]) が返す。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d2d1_core::held::Backing;
use sake_d2d1_core::paints::Painting as _;
use sake_d2d1_core::surface::CANNOT_DRAW;
use sake_d2d1_core::surfaces::{Found, NotDevice, Replied, Surfaces, Surfacing, Wanting};
use sake_d3d11_core::lives::Id;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::D2d1;
use super::cases::D2d1Case;
use super::bitmap::Bitmap;
use super::image::Image;
use sake_d2d1_core::places::per_dip;
use sake_d2d1_core::surfaces::Original;
use sake_vector::real::Real;
use super::needs;
use super::object::{Object, Thing, create, owned, release, stranger, thing};
use super::queue::Queue;

pub(super) use sake_d2d1_core::surface::{SURFACE_REFS, Shared};

/// D2DERR_INVALID_TARGET。
pub(super) const INVALID_TARGET: u32 = 0x8899_0024;

/// 面の方法の名前。
const API: &str = "ID2D1DeviceContext";

impl Surfaces for D2d1 {
    fn maker(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(device, _)) => Some(*device),
            _ => None,
        }
    }

    fn source(&mut self, device: u32) -> Result<Option<Id>, NotDevice> {
        match self.objects.kind_ref(device) {
            Some(Object::Device(device)) => Ok(device.source),
            _ => Err(NotDevice),
        }
    }

    fn original(&self, at: u32) -> Option<Original> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Bitmap(held))) => self.shelf.image(&held.image).map(|image| Original { format: image.format(), options: held.options }),
            _ => None,
        }
    }

    fn bitmap_at(&self, at: u32) -> Option<Backing<Shared>> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Shared(held))) => Some(Backing::Surface(*held)),
            Some(Object::Owned(_, Thing::Bitmap(_))) => Some(Backing::Own),
            _ => None,
        }
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Surfacing)]
pub(super) fn surfacing<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Surfacing<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Surfacing { objects: dll, guest: Guest::new(env, process) }
}

/// 頼まれた面のビットマップを、物 `maker` と同じ装置に作って、ポインタを返す。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, Shared, bool) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, D2d1>, maker: u32, held: Shared, retain: bool) -> Result<u32, End> {
    if retain {
        for _ in 0..SURFACE_REFS {
            needs::keep_reference(ctx, held.surface)?;
        }
    }
    let device = thing(ctx.dll(), API, maker)?.0;
    create(ctx, API, Object::Owned(device, Thing::Shared(held)))
}

/// ビットマップ `data` と画素を分け合うビットマップを、物 `maker` と同じ装置に作って、ポインタを返す。
fn share(ctx: &mut Ctx<'_, '_, D2d1>, maker: u32, data: u32, dots: [Real; 2]) -> Result<u32, End> {
    let device = thing(ctx.dll(), API, maker)?.0;
    let D2d1 { objects, shelf, .. } = ctx.dll_mut();
    let Some(Object::Owned(_, Thing::Bitmap(original))) = objects.kind_mut(data) else { return Err(stranger(API)) };
    let image = shelf.share(&mut original.image).ok_or_else(|| stranger(API))?;
    let shared = Bitmap { image, scale: per_dip(dots), dots, options: Some(0), mapped: None };
    create(ctx, API, Object::Owned(device, Thing::Bitmap(shared)))
}

/// 描画先 `this` が、ビットマップかブラシかエフェクトの出力 `used` を使うのに面の画素を読むか。
///
/// # 契約
/// - 拒む: CANNOT_DRAW の面のビットマップと、描く先と同じ面のもの (`SurfacePixels`)
/// - 後: 読むものがあるか @test(sake::guests d2doff::the_default_host_matches_windows) @test(sake::guests d2doffeffect::the_default_host_matches_windows)
pub(super) fn readable(dll: &D2d1, this: u32, used: u32) -> Result<bool, D2d1Case> {
    let mut read = false;
    for bitmap in sampled(dll, used) {
        let Some(held) = shared(dll, bitmap) else { continue };
        let bound = match owned(dll, this)?.1 {
            Thing::Target(target) => target.place.bitmap(),
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => None,
        };
        // 描く先そのものは、描く方法が誤りを覚える。
        if bound == Some(bitmap) {
            continue;
        }
        let target = bound.and_then(|at| shared(dll, at));
        if held.options & CANNOT_DRAW != 0 || target.is_some_and(|target| target.surface == held.surface) {
            return Err(D2d1Case::SurfacePixels);
        }
        read = true;
    }
    Ok(read)
}

/// `used` を使う時に画素を引くビットマップ。ビットマップのブラシはそのビットマップ、エフェクトの出力は入力、他は `used` のまま。
/// 無い所は 0。
fn sampled(dll: &D2d1, used: u32) -> [u32; 2] {
    if let Some(effect) = dll.output(used) {
        let (first, second) = effect.inputs();
        return [first, second];
    }
    match owned(dll, used) {
        Ok((_, Thing::BitmapBrush(brush))) => [brush.bitmap, 0],
        _ => [used, 0],
    }
}

/// 番地 `at` の面のビットマップ。
fn shared(dll: &D2d1, at: u32) -> Option<Shared> {
    match owned(dll, at) {
        Ok((_, Thing::Shared(held))) => Some(*held),
        _ => None,
    }
}

/// `used` が引く面のビットマップの今の画素を、描く源として持つ。
///
/// # 契約
/// - 拒む: 画素を持てない大きさか、面を読めなければ `End`
/// - 後: [`super::bitmap::drawn_from`] が面の画素を返す @test(sake::guests d2doffeffect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32) -> Result<(), End>)]
fn snapshot(ctx: &mut Ctx<'_, '_, D2d1>, used: u32) -> Result<(), End> {
    for bitmap in sampled(ctx.dll(), used) {
        let Some(held) = shared(ctx.dll(), bitmap) else { continue };
        let mut image = Image::new(held.pixels, held.format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
        needs::load_pixels(ctx, held.surface, &mut image)?;
        ctx.dll_mut().snapshot.push((bitmap, Bitmap::plain(image, held.dots)));
    }
    Ok(())
}

impl Carry<D2d1> for Wanting {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Replied, N>, End> {
        let replied = match self {
            Self::Find { surface, source } => {
                let found = needs::surface(ctx, API, ComObject(surface), source)?;
                Replied::Found(Found { id: found.id, pixels: found.pixels, format: found.format, bind: found.bind })
            }
            Self::Own { source, pixels, format, seed } => {
                let surface = needs::own_surface(ctx, API, source, pixels, format)?;
                if let Some(image) = seed {
                    needs::store_pixels(ctx, surface, &image)?;
                }
                Replied::Surface(surface)
            }
            Self::Share { maker, data, dots } => Replied::Word(share(ctx, maker, data, dots)?),
            Self::Make { maker, held, retain } => Replied::Word(make(ctx, maker, held, retain)?),
            Self::Snapshot(bitmap) => {
                snapshot(ctx, bitmap)?;
                Replied::Word(0)
            }
            Self::Allocate(size) => Replied::Word(ctx.heap_alloc(size)?.absent(Absent::Empty, 0)),
            Self::Free(block) => {
                ctx.heap_return(block, "Map の区画")?;
                Replied::Word(0)
            }
            Self::Store(bitmap) => {
                store(ctx, bitmap)?;
                Replied::Word(0)
            }
            Self::Plain { maker, image, dots, options } => {
                let device = thing(ctx.dll(), API, maker)?.0;
                let bitmap = Bitmap { options: Some(options), ..Bitmap::plain(image, dots) };
                Replied::Word(create(ctx, API, Object::Owned(device, Thing::Bitmap(bitmap)))?)
            }
            Self::Source(surface) => Replied::Source(needs::surface_source(ctx, API, ComObject(surface))?),
            Self::Build(made) => Replied::Word(super::straight::straight(ctx, API, made)?),
            Self::Hand(surface) => Replied::Word(needs::hand_surface(ctx, surface)?),
            Self::Settle(target) => {
                super::draw::settle(ctx, API, target)?;
                Replied::Word(0)
            }
            Self::Retain(bitmap) => {
                ctx.dll_mut().objects.add_ref(bitmap, stranger(API))?;
                Replied::Word(0)
            }
            Self::Release(bitmap) => {
                release(ctx, (ComObject(bitmap),))?;
                Replied::Word(0)
            }
        };
        Ok(Carried::Now(replied, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Replied, End> {
        Err(state("面の頼みは後から届かない"))
    }
}

/// 面のビットマップ `at` の読んだ画素を面に書き戻して、読んだ画素を全て捨てる。
///
/// # 契約
/// - 拒む: 面に書けなければ `End`
/// - 後: 面の画素は、読んだ画素を書き換えたもの。写し先が面のビットマップでなければ何も書かない @test(sake::guests d2doffcopy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32) -> Result<(), End>)]
fn store(ctx: &mut Ctx<'_, '_, D2d1>, at: u32) -> Result<(), End> {
    let loaded = core::mem::take(&mut ctx.dll_mut().snapshot);
    let Some(held) = shared(ctx.dll(), at) else { return Ok(()) };
    match loaded.iter().find(|(bitmap, _)| *bitmap == at) {
        Some((_, bitmap)) => needs::store_pixels(ctx, held.surface, bitmap.image.own().ok_or_else(|| stranger(API))?),
        None => Ok(()),
    }
}

/// 溜めた命令 `queue` を、面のビットマップ `held` の指す面の画素に描く。
///
/// # 契約
/// - 拒む: 画素を持てない大きさか、面を読み書きできなければ `End`
/// - 後: 面の画素は、今の画素に命令を順に描いたもの @test(sake::guests d2dswitch::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Shared, &mut Queue) -> Result<(), End>)]
pub(super) fn run(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, held: Shared, queue: &mut Queue) -> Result<(), End> {
    let mut image = Image::new(held.pixels, held.format).ok_or(unsupported(api, D2d1Case::HugeImage))?;
    needs::load_pixels(ctx, held.surface, &mut image)?;
    queue.run(&mut image);
    needs::store_pixels(ctx, held.surface, &image)
}
