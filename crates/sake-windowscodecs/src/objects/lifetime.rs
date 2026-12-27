//! 参照の数と QueryInterface。

use super::*;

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
    }
}

/// 作ったときの面が `main` の物が、IID `iid` に答える面。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface`
/// - 後: 答える面。答えないと測った IID は `None` @kani(wic_faces_answer_themselves) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
pub(super) fn wanted(main: Face, iid: [u8; 16]) -> Result<Option<Face>, WindowscodecsCase> {
    let asked = match iid {
        IID_IUNKNOWN => {
            if let Face::Frame(number) = main {
                return Ok(Some(Face::FrameUnknown(number)));
            }
            // 工場と名前の並びは IUnknown も同じポインタ。
            return Ok(Some(if matches!(main, Face::Factory | Face::Names) { main } else { Face::Unknown }));
        }
        IID_COMPONENTS | IID_FACTORY => Face::Factory,
        IID_FACTORY2 => return Ok(if matches!(main, Face::Factory) { Some(Face::Factory2) } else { None }),
        IID_SOURCE => {
            return Ok(match main {
                Face::Bitmap | Face::Converter | Face::Clipper | Face::Turner | Face::Scaler | Face::Frame(_) => Some(main),
                Face::Factory | Face::Factory2 | Face::Unknown | Face::Palette | Face::Lock | Face::Stream | Face::Decoder | Face::FrameUnknown(_) | Face::Reader | Face::Names | Face::Info | Face::FormatInfo => None,
            });
        }
        IID_PALETTE => Face::Palette,
        IID_BITMAP => Face::Bitmap,
        IID_LOCK => Face::Lock,
        IID_CONVERTER => Face::Converter,
        IID_SCALER => Face::Scaler,
        IID_CLIPPER => Face::Clipper,
        IID_TURNER => Face::Turner,
        IID_DECODER => Face::Decoder,
        IID_READER => Face::Reader,
        IID_STRINGS => Face::Names,
        IID_FRAME => return Ok(if matches!(main, Face::Frame(_)) { Some(main) } else { None }),
        // 部品の情報でない物は、どれもこの四つを尋ねて測っていない。
        IID_COMPONENT_INFO | IID_FORMAT_INFO | IID_FORMAT_INFO2 | IID_CODEC_INFO if !matches!(main, Face::Info) => return Err(WindowscodecsCase::UnmeasuredInterface),
        IID_COMPONENT_INFO => Face::Info,
        IID_FORMAT_INFO | IID_FORMAT_INFO2 => return Ok(Some(Face::FormatInfo)),
        IID_CODEC_INFO => return Ok(None),
        IID_WICSTREAM | IID_ISTREAM | IID_ISEQUENTIAL_STREAM => Face::Stream,
        // Direct2D の CreateBitmapFromWicBitmap が尋ねる面。絵の源はどれも答えない (guest/d2dwic.golden)。
        IID_D2D_FIRST | IID_D2D_SECOND | IID_D2D_LAST if matches!(main, Face::Bitmap | Face::Converter | Face::Scaler | Face::Clipper | Face::Turner) => return Ok(None),
        _ => return Err(WindowscodecsCase::UnmeasuredInterface),
    };
    Ok(if main == asked { Some(main) } else { None })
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
    let object = object(ctx, api, this)?;
    // 絵のポインタに尋ねれば、絵の面が答える。
    let main = match ctx.dll().objects.face_at(this) {
        Some(Face::Frame(number) | Face::FrameUnknown(number)) => Face::Frame(number),
        _ => object.face(),
    };
    if let Object::Decoder(decoding) = object
        && decoding.denies(main != Face::Decoder, iid).map_err(|case| unsupported(api, case))?
    {
        return Ok(None);
    }
    let Some(face) = wanted(main, iid).map_err(|case| unsupported(api, case))? else { return Ok(None) };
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
                Object::Factory | Object::Palette(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => {}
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
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Object, Va) -> Result<(), Halt>)]
pub(crate) fn hand_out(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: Object, out: Va) -> Result<(), Halt> {
    let addr = made(ctx, object)?;
    write(ctx, out, &addr.to_le_bytes())
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: WIC の物でないポインタと、測っていない IID なら `End`。読めないか書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。答える IID なら面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn query_interface(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    settled(queried(ctx, this.0, iid, out))
}

/// [`query_interface`] の中身。
///
/// # 契約
/// - 拒む: [`query_interface`] の拒むもの
/// - 後: 出力先にポインタを書いた @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Va) -> Result<(), Halt>)]
pub(super) fn queried(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, iid: Va, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICUnknown::QueryInterface";
    given(out)?;
    let iid = read::<[u8; 16]>(ctx, iid)?;
    let addr = face_of(ctx, API, this, iid)?;
    write(ctx, out, &addr.absent(Absent::NotFound, 0).to_le_bytes())?;
    if addr.is_none() {
        return Err(Refusal::NoInterface.into());
    }
    retain(ctx, API, this)?;
    Ok(())
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: WIC の物でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn add_ref(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    retain(ctx, "IWICUnknown::AddRef", this.0).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: WIC の物でないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら物を消し、ゲストの作った源を持っていればその Release を呼ぶ @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    let held = ctx.dll().objects.kind_ref(this.0).into_iter().flat_map(foreign::held).collect::<Vec<_>>();
    let (left, streams) = dropped(ctx, "IWICUnknown::Release", this.0)?;
    // 消えた物がゲストの作った源かゲームの流れを持っていれば、持つ数だけ Release を呼んでから数を返す。
    let mut released = if left == 0 { held } else { Vec::new() };
    released.extend(streams);
    if !released.is_empty() {
        return series::methods(ctx, released.into_iter().map(Method::release).collect(), left);
    }
    Ok(Reply::Return(left))
}
