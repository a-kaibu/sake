//! 参照の数と QueryInterface。

use sake_winapi::portable::WordOut;
use super::*;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_windowscodecs_core::encoder::Setup;
use sake_windowscodecs_core::object::releasing;
use sake_windowscodecs_core::object::releasing::{Supplied, Wanted};

/// 面の仮想関数の表。
///
/// # 契約
/// - 後: 面ごとの表 @test(sake::guests wicfactory::the_default_host_matches_windows)
pub(super) const fn interface(face: Face) -> &'static Interface {
    match face {
        Face::Factory => &factory::IWICIMAGINGFACTORY,
        Face::Factory2 => &factory::IWICIMAGINGFACTORY2,
        Face::Unknown | Face::FrameUnknown(_) => &factory::WIC_UNKNOWN,
        Face::Palette => &palette::IWICPALETTE,
        Face::ColorContext => &crate::color::IWICCOLORCONTEXT,
        Face::Bitmap => &bitmap::IWICBITMAP,
        Face::Lock => &bitmap::IWICBITMAPLOCK,
        Face::Converter => &converter::IWICFORMATCONVERTER,
        Face::Clipper => &transform::IWICBITMAPCLIPPER,
        Face::Turner => &transform::IWICBITMAPFLIPROTATOR,
        Face::Scaler => &scaler::IWICBITMAPSCALER,
        Face::Stream => &stream::IWICSTREAM,
        Face::Decoder => &decoder::IWICBITMAPDECODER,
        Face::Frame(_) => &frame::IWICBITMAPFRAMEDECODE,
        Face::Reader => &reader::IWICMETADATAQUERYREADER,
        Face::Names => &names::IENUMSTRING,
        Face::Info => &info::IWICCOMPONENTINFO,
        Face::FormatInfo => &info::IWICPIXELFORMATINFO2,
        Face::Encoder => &crate::encoder::IWICBITMAPENCODER,
        Face::EncodeFrame => &crate::encoder::IWICBITMAPFRAMEENCODE,
        Face::Options => &crate::encoder::IPROPERTYBAG2,
    }
}

/// 新しい物を参照 1 で作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`
/// - 後: 物を作ったときの面のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Object) -> Result<u32, End>)]
pub(crate) fn made(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: Object) -> Result<u32, End> {
    let face = object.face();
    let addr = ctx.com_object(interface(face))?;
    ctx.dll_mut().objects.insert(face, addr, object);
    Ok(addr)
}

/// `this` の物の `iid` の面のポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: 測っていない IID と、WIC の物でないポインタなら `End`
/// - 後: 面ごとに決まった一つのポインタ。答えない IID は `None` @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn face_of(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let Some(face) = faces::answering(&ctx.dll().objects, this, iid).map_err(|case| unsupported(api, case))? else { return Ok(None) };
    shown(ctx, this, face).map(Some)
}

/// `this` の物の面 `face` のポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`
/// - 後: 面ごとに決まった一つのポインタ @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Face) -> Result<u32, End>)]
pub(crate) fn shown(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, face: Face) -> Result<u32, End> {
    if let Some(addr) = ctx.dll().objects.face(this, face) {
        return Ok(addr);
    }
    let addr = ctx.com_object(interface(face))?;
    ctx.dll_mut().objects.add_face(ComObject(this), face, addr).ok_or(sake::win::state("面を足す COM のオブジェクトが無い"))?;
    Ok(addr)
}

/// 参照を一つ増やす。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる。数があふれれば `Limit`
/// - 後: 増やした後の数 @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<u32, End>)]
pub(crate) fn retain(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<u32, End> {
    ctx.dll_mut().objects.add_ref(addr, unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 参照を一つ減らし、最後なら物を消して、持っていた参照も順に減らす。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 減らした後の数。0 になった物のブロックと区画は空き、据え付けは書き戻して外す @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<u32, End>)]
pub(crate) fn drop_reference(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<u32, End> {
    dropped(ctx, api, addr).map(|(left, _)| left)
}

/// [`drop_reference`] と、消えたデコーダーの持つゲームの流れ (呼んだ側が Release する)。
///
/// # 契約
/// - 拒む: [`drop_reference`] と同じ
/// - 後: 減らした後の数と、消えたデコーダーの流れ @test(sake::guests wicincoming::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(u32, Vec<u32>), End>)]
pub(super) fn dropped(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<(u32, Vec<u32>), End> {
    let mut streams = Vec::new();
    let mut left = None;
    let mut dropping = vec![addr];
    // 物は作った順にだけ互いを指すので、たどる先は必ず尽きる。
    while let Some(next) = dropping.pop() {
        let (dropped, object) = ctx.dll_mut().objects.release_kind(next).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))?;
        let count = match dropped {
            Dropped::Left(count) => count,
            Dropped::Last(faces) => {
                for face in faces {
                    ctx.free_com_object(face)?;
                }
                0
            }
        };
        left = left.or(Some(count));
        if let Some(object) = object {
            dropping.extend(object.holds());
            match object {
                Object::Bitmap(bitmap) => bitmap::discard(ctx, &bitmap)?,
                Object::Lock(lock) => bitmap::unlock(ctx, api, &lock)?,
                Object::Stream(number) => dropping.extend(flow::loosen(ctx, api, Tap::Inner(number))?),
                Object::Decoder(decoding) => {
                    if let Tap::Guest(stream) = decoding.tap {
                        streams.push(stream);
                    }
                    dropping.extend(decoder::discard(ctx, api, &decoding)?);
                }
                Object::Encoder(encoding) => {
                    if let Setup::Writing(tap) = encoding.setup {
                        dropping.extend(flow::loosen(ctx, api, tap)?);
                    }
                }
                Object::EncodeFrame(_) | Object::Options(_) | Object::Factory | Object::Palette(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => {}
            }
        }
    }
    left.map(|left| (left, streams)).ok_or_else(|| unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 作った物のポインタを、確かめた出力先へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 出力先に新しい物のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Object, WordOut) -> Result<(), Halt>)]
pub(crate) fn hand_out(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: Object, out: WordOut) -> Result<(), Halt> {
    let addr = made(ctx, object)?;
    write(ctx, out.at(), &out.width().address(addr))
}

/// Release の行が借りる状態。
pub(crate) fn releasing<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> releasing::State<'a> {
    let (_, guest, word) = crate::reached(ctx);
    releasing::State { guest, word }
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Self::Drop { this } => {
                let held = ctx.dll().objects.kind_ref(this).into_iter().flat_map(foreign::held).collect::<Vec<_>>();
                let (left, streams) = dropped(ctx, "IWICUnknown::Release", this)?;
                Ok(Carried::Now(Supplied::Dropped { left, held, streams }, keep))
            }
            Self::Call(invoke) => Ok(match Carry::<Windowscodecs>::carry(invoke, ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(Supplied::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        <Invoke as Carry<Windowscodecs>>::received(arrived).map(Supplied::Returned)
    }
}
