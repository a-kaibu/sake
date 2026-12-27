//! IWICStream。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。流れの状態と読み書きの決まりは [`super::flow`]。
//! - 流れの状態だけで答える方法は [`sake_windowscodecs_core::stream`]。Stat は旗を見ず、名前はいつも NULL。
//! - 初期化は一度だけ。断られた初期化は数えない。

use super::Windowscodecs;
use super::objects::Object;
use sake_windowscodecs_core::stream::calls;
use super::cases::WindowscodecsCase;
use super::file::{Purpose, opened};
use super::flow::{self, Flow, Tap};
use sake_windowscodecs_core::seek::Origin;
use super::needs;
use super::objects::{Halt, given, release, settled, write, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{AccessMask, ComObject, DataLength, Flags, Offset, SeekOrigin};
use sake::win::ctx::Ctx;
use sake::win::ole32::flow::Spot;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::{Reply, state};

mod opening;

use opening::{from_filename, from_region, from_stream};

/// IWICStream (IStream の並びの後に、wincodec.h の宣言の順)。
pub static IWICSTREAM: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICStream",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Read", stream_read)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Write", stream_write)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Seek", stream_seek)),
        Slot::Api(api!(Windowscodecs, "IWICStream::SetSize", pure(streams) calls::set_size)),
        Slot::Api(api!(Windowscodecs, "IWICStream::CopyTo", pure(streams) calls::copy_to)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Commit", pure(streams) calls::commit)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Revert", pure(streams) calls::revert)),
        Slot::Api(api!(Windowscodecs, "IWICStream::LockRegion", pure(streams) calls::lock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::UnlockRegion", pure(streams) calls::lock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Stat", stream_stat)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Clone", pure(streams) calls::clone_stream)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStream", from_stream)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromFilename", from_filename)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromMemory", pure(opening) calls::initialize_from_memory)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStreamRegion", from_region)),
    ],
};

/// 出力先 `out` が NULL でなければ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: NULL なら何もしない。他は `bytes` を書いた @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8]) -> Result<(), Halt>)]
fn told(ctx: &mut Ctx<'_, '_, Windowscodecs>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() == 0 { Ok(()) } else { write(ctx, out, bytes) }
}

/// ISequentialStream::Read。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。書けなければ access violation
/// - 後: 置き場の NULL は 0 バイトでも E_INVALIDARG、初期化の前は WINCODEC_ERR_NOTINITIALIZED (読んだ数は書かない)。他は終わりまでの `count` バイトまでを写し、読んだ数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn stream_read(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Read";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(buffer).and_then(|()| {
        let bytes = flow::pull(ctx, API, tap, count.0)?;
        let len = len32(bytes.len()).ok_or(state("流れから読んだ長さ"))?;
        if !bytes.is_empty() {
            write(ctx, buffer, &bytes)?;
        }
        told(ctx, done, &len.to_le_bytes())
    }))
}

/// ISequentialStream::Write。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。読めないか書けなければ access violation
/// - 後: 入れ物の NULL は 0 バイトでも E_INVALIDARG、断りは [`flow::push`] (書いた数は書かない)。他は書いた数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 失敗: 変えうる ctx — 流れへ書いた後で数を書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn stream_write(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Write";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(buffer).and_then(|()| {
        let len = flow::push(ctx, API, tap, buffer, count.0)?;
        told(ctx, done, &len.to_le_bytes())
    }))
}

/// IStream::Seek。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。書けなければ access violation
/// - 後: 初期化の前は WINCODEC_ERR_NOTINITIALIZED、知らない起点は E_INVALIDARG、動けない位置は [`flow::go`] の答え (ole32 の流れの上なら、断るときも今の位置を書く)。他は動いた後の位置を (出力先が NULL でなければ) 64 ビットで書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 失敗: 変えうる ctx — 動かした後で位置を書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
fn stream_seek(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, low, high, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Seek";
    let number = flow::stream_number(ctx, API, this.0)?;
    if flow::flow(ctx.dll(), number)? == Flow::New {
        return Ok(Reply::Return(code(Refusal::NotInitialized)));
    }
    let origin = match Origin::of(origin.0) {
        Ok(origin) => origin,
        Err(refusal) => return Ok(Reply::Return(code(refusal))),
    };
    let tap = Tap::Inner(number);
    match flow::go(ctx, API, tap, origin, joined(low.0, high.0).cast_signed()) {
        Ok(at) => settled(told(ctx, out, &at.to_le_bytes())),
        Err(Halt::Answer(answer)) => match flow::outer_position(ctx, API, tap)? {
            Some(at) => match told(ctx, out, &at.to_le_bytes()) {
                Ok(()) => Ok(answer),
                Err(halt) => settled(Err(halt)),
            },
            None => Ok(answer),
        },
        Err(Halt::End(end)) => Err(end),
    }
}

/// 二つの語の 64 ビットの数。
///
/// # 契約
/// - 後: `low` が下の 32 ビット、`high` が上の 32 ビット @kani(wic_stream_moves)
pub(super) const fn joined(low: u32, high: u32) -> u64 {
    let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), high.to_le_bytes());
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

fn opening<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::Opening<'a> {
    let (windowscodecs, ..) = ctx.layers();
    calls::Opening { flows: windowscodecs }
}

impl calls::Flows for Windowscodecs {
    fn flow(&self, at: u32) -> Option<Flow> {
        let Some(Object::Stream(number)) = self.objects.kind_ref(at) else { return None };
        self.flows.counted_value(*number)
    }

    fn set(&mut self, at: u32, flow: Flow) -> bool {
        let Some(&Object::Stream(number)) = self.objects.kind_ref(at) else { return false };
        self.flows.counted_put(number, flow).is_ok()
    }
}

fn streams<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let (windowscodecs, ..) = ctx.layers();
    calls::State { streams: windowscodecs }
}

impl calls::Streams for Windowscodecs {
    fn initialized(&self, at: u32) -> Option<bool> {
        let Some(Object::Stream(number)) = self.objects.kind_ref(at) else { return None };
        self.flows.counted_value(*number).map(|flow: Flow| flow != Flow::New)
    }
}

/// IStream::Stat。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ファイルの流れ (時刻を持つ) なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、断りは [`flow::extent`]。他は旗によらず、種類と大きさの他が 0 の STATSTG を書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(ole_stream_status)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
fn stream_stat(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Stat";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(out).and_then(|()| flow::extent(ctx, API, tap)).and_then(|(size, times)| {
        if times {
            return Err(unsupported(API, WindowscodecsCase::FileStreamTimes).into());
        }
        let size = u32::try_from(size).map_err(|_| state("流れの大きさ"))?;
        write(ctx, out, &sake_ole32::stream::status(size))
    }))
}
