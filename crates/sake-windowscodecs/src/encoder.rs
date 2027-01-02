//! IWICBitmapEncoder・IWICBitmapFrameEncode・絵の設定の IPropertyBag2 の表と、頼みの運び方。順番と計算は
//! [`sake_windowscodecs_core::encoder`]。

use crate::disk::{self, Put};
use sake::end::End;
use sake::win::api::{Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep, concluded};
use sake_oleaut32_core::safearray::bytes::{self, Shape};
use sake_oleaut32_core::safearray::make::Heap;
use sake_oleaut32_core::safearray::Fail;
use sake_save::Save;
use sake_winapi::word::Word;
use sake_windowscodecs_core::encoder::calls::{self, Notice, State, Supplied, Wanted};
use sake_windowscodecs_core::encoder::options::Bag;
use sake_windowscodecs_core::seek::Origin;
use sake_windowscodecs_core::encoder::{Encoding, FrameId, bag, frame, sourcing, writing};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::object::releasing;

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::flow::{self, Flow, Tap};
use super::objects::{Halt, Object, carried, counting, made, releasing};
use sake_windowscodecs_core::listed::Listed;
use sake_windowscodecs_core::refusal::Refusal;

/// IWICBitmapEncoder。並びは wincodec.h の宣言の順。
pub static IWICBITMAPENCODER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapEncoder",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::Initialize", step(encoding) calls::Initialize)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::GetContainerFormat", pure(encoding) calls::get_container_format)),
        Slot::Missing("IWICBitmapEncoder::GetEncoderInfo"),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::SetColorContexts", pure(encoding) calls::set_color_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::SetPalette", pure(encoding) calls::set_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::SetThumbnail", pure(encoding) calls::set_picture)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::SetPreview", pure(encoding) calls::set_picture)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::CreateNewFrame", step(encoding) calls::CreateNewFrame)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::Commit", step(encoding) calls::Commit)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapEncoder::GetMetadataQueryWriter", pure(encoding) calls::get_metadata_query_writer)),
    ],
};

/// IWICBitmapFrameEncode。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFRAMEENCODE: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFrameEncode",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::Initialize", pure(encoding) frame::initialize)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetSize", pure(encoding) frame::set_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetResolution", pure(encoding) frame::set_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetPixelFormat", step(encoding) frame::SetPixelFormat)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetColorContexts", pure(encoding) frame::set_color_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetPalette", pure(encoding) frame::set_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::SetThumbnail", pure(encoding) frame::set_thumbnail)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::WritePixels", step(encoding) writing::WritePixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::WriteSource", step(encoding) sourcing::WriteSource)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::Commit", step(encoding) frame::Commit)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameEncode::GetMetadataQueryWriter", pure(encoding) frame::get_metadata_query_writer)),
    ],
};

/// 絵の設定の IPropertyBag2。
pub static IPROPERTYBAG2: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IPropertyBag2",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IPropertyBag2::Read", step(encoding) bag::Read)),
        Slot::Api(api!(Windowscodecs, "IPropertyBag2::Write", step(encoding) bag::Write)),
        Slot::Api(api!(Windowscodecs, "IPropertyBag2::CountProperties", pure(encoding) bag::count_properties)),
        Slot::Api(api!(Windowscodecs, "IPropertyBag2::GetPropertyInfo", step(encoding) bag::GetPropertyInfo)),
        Slot::Missing("IPropertyBag2::LoadObject"),
    ],
};

/// エンコーダーと絵の方法の借りる状態。
pub(crate) fn encoding<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let (windowscodecs, guest, word) = crate::reached(ctx);
    State { objects: &mut windowscodecs.objects, guest, word }
}

/// 番地 `stream` の流れを書き先にして、参照を一つ持つ。
fn attached(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32) -> Result<Tap, Halt> {
    const API: &str = "IWICBitmapEncoder::Initialize";
    let tap = flow::tap(ctx, API, stream)?;
    if let Tap::Inner(number) = tap {
        match flow::flow(ctx.dll(), number)? {
            Flow::New => return Err(Refusal::NotInitialized.into()),
            Flow::File(_) => return Err(unsupported(API, WindowscodecsCase::FileAccess).into()),
            Flow::Memory { .. } | Flow::Over(_) | Flow::Region { .. } | Flow::Out(_) => {}
        }
    }
    flow::keep(ctx, API, tap)?;
    Ok(tap)
}

/// `header` が空でなければ今の位置へ書き、位置を `at` にして `bytes` を書く。
fn emit(ctx: &mut Ctx<'_, '_, Windowscodecs>, tap: Tap, header: &[u8], at: u64, bytes: &[u8]) -> Result<Vec<Put>, Halt> {
    const API: &str = "IWICBitmapFrameEncode::WritePixels";
    let mut puts = Vec::new();
    if !header.is_empty() {
        puts.extend(flow::write_all(ctx, API, tap, header)?);
    }
    flow::placed_at(ctx, API, tap, at)?;
    puts.extend(flow::write_all(ctx, API, tap, bytes)?);
    Ok(puts)
}

/// 位置 `at` へ `bytes` を書き、位置を戻す。
fn patched(ctx: &mut Ctx<'_, '_, Windowscodecs>, tap: Tap, at: u64, bytes: &[u8]) -> Result<Vec<Put>, Halt> {
    const API: &str = "IWICBitmapEncoder::Commit";
    let before = flow::go(ctx, API, tap, Origin::Here, 0)?;
    flow::placed_at(ctx, API, tap, at)?;
    let put = flow::write_all(ctx, API, tap, bytes)?;
    flow::placed_at(ctx, API, tap, before)?;
    Ok(put.into_iter().collect())
}

/// PNG と JPEG の書き手の書き出し。流れの失敗は、どれも STREAMWRITE になる。
fn appended(ctx: &mut Ctx<'_, '_, Windowscodecs>, tap: Tap, bytes: &[u8]) -> Result<Vec<Put>, Halt> {
    match flow::write_all(ctx, "IWICBitmapFrameEncode::WritePixels", tap, bytes) {
        Ok(put) => Ok(put.into_iter().collect()),
        Err(Halt::Answer(_)) => Err(Refusal::StreamWrite.into()),
        Err(Halt::End(end)) => Err(Halt::End(end)),
    }
}

/// 初めての `notice` なら最後のエラーを変える。
fn noticed(ctx: &mut Ctx<'_, '_, Windowscodecs>, notice: Notice) -> Result<(), Halt> {
    let listed = ctx.dll().listed == Listed::Everything;
    if let Some(error) = ctx.dll_mut().noticed.first(notice, listed) {
        ctx.set_last_error(error)?;
    }
    Ok(())
}

/// Read が返す配列を作る。作れなければ `None`。
fn array(ctx: &mut Ctx<'_, '_, Windowscodecs>, shape: Shape, contents: &[u8]) -> Result<Option<u32>, Halt> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    match bytes::make(Heap { machine: ctx, word }, shape, contents) {
        Ok(made) => Ok(Some(made)),
        Err(Fail::Code(_)) => Ok(None),
        Err(Fail::Halt(halt)) => match concluded(ctx, "IPropertyBag2::Read", Err(halt)) {
            Ok(reply) => Err(Halt::Answer(reply)),
            Err(end) => Err(Halt::End(end)),
        },
    }
}

fn supplied(ctx: &mut Ctx<'_, '_, Windowscodecs>, wanted: Wanted) -> Result<Supplied, Halt> {
    Ok(match wanted {
        Wanted::Notice(notice) => {
            noticed(ctx, notice)?;
            Supplied::Done
        }
        Wanted::Encoder(container) => Supplied::Made(made(ctx, Object::Encoder(Box::new(Encoding { container, ..Encoding::default() })))?),
        Wanted::Frame { encoder, bag } => {
            super::objects::retain(ctx, "IWICBitmapEncoder::CreateNewFrame", encoder)?;
            let number = match ctx.dll_mut().objects.kind_mut(encoder) {
                Some(Object::Encoder(held)) => held.adopt(),
                _ => return Err(state("絵を作るエンコーダーが無い").into()),
            };
            let frame = made(ctx, Object::EncodeFrame(FrameId { encoder, number }))?;
            let bag = match ctx.dll().objects.kind_ref(encoder) {
                Some(Object::Encoder(held)) if bag => {
                    let options = Bag::new(held.container);
                    made(ctx, Object::Options(options))?
                }
                _ => 0,
            };
            Supplied::Framed { frame, bag }
        }
        Wanted::Block(size) => Supplied::Block(ctx.heap_alloc_zeroed(size)?),
        Wanted::Array { element, lower, bytes } => Supplied::Array(array(ctx, Shape::Bare { size: element, low: lower }, &bytes)?),
        Wanted::Row { source, rect } => Supplied::Row(crate::source::rows(ctx, "IWICBitmapFrameEncode::WriteSource", source, rect)?.bytes),
        Wanted::Attach { stream } => Supplied::Attached(attached(ctx, stream)?),
        // 書き出す中身は [`emitted`] が運ぶ。
        Wanted::Emit { .. } | Wanted::Append { .. } | Wanted::Patch { .. } | Wanted::Offer { .. } => return Err(state("書き出しは別に運ぶ").into()),
    })
}

/// 書き出した結果を答えにする。書くだけのファイルの流れは、ホストへ書き終えるまで呼び出しを止める。
fn emitted<N: Save + Clone + core::fmt::Debug + 'static>(ctx: &mut Ctx<'_, '_, Windowscodecs>, written: Result<Vec<Put>, Halt>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
    match written {
        Ok(puts) if puts.is_empty() => Ok(Carried::Now(Supplied::Done, keep)),
        Ok(puts) => Ok(Carried::Later(disk::blocked(ctx, puts, keep.resume(), Vec::new())?)),
        Err(halt) => carried(Err(halt), keep),
    }
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Wanted::Emit { tap, header, at, bytes } => {
                let written = emit(ctx, tap, &header, at, &bytes);
                return emitted(ctx, written, keep);
            }
            Wanted::Append { tap, bytes } => {
                let written = appended(ctx, tap, &bytes);
                return emitted(ctx, written, keep);
            }
            Wanted::Patch { tap, at, bytes } => {
                let written = patched(ctx, tap, at, &bytes);
                return emitted(ctx, written, keep);
            }
            Wanted::Offer { tap, bytes } => {
                return match appended(ctx, tap, &bytes) {
                    Err(Halt::Answer(_)) => Ok(Carried::Now(Supplied::Lost, keep)),
                    written => emitted(ctx, written, keep),
                };
            }
            Wanted::Notice(_) | Wanted::Block(_) | Wanted::Array { .. } | Wanted::Encoder(_) | Wanted::Frame { .. } | Wanted::Row { .. } | Wanted::Attach { .. } => {}
        }
        carried(supplied(ctx, self), keep)
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        let Arrived::Returned(..) = arrived else { return Err(state("書き出しを待つ続きに、違う知らせが届いた")) };
        Ok(Supplied::Done)
    }
}
