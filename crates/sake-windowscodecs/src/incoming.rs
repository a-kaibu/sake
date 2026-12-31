//! ゲームの作った流れ (IStream) からのデコーダー作り。
//!
//! 作り方は core の [`sake_windowscodecs_core::incoming::creating`] が決め、ここは流れを呼び、置き場を扱い、物を作る。画素の写し
//! ([`copy`]) は流れの呼び出しを待つ間の状態を番号で DLL の状態に持つ。

mod bmp;
pub(super) mod copy;
pub(super) mod gif;
mod jpg;
mod pulled;

use sake::win::args::ComObject;
use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::Guest;
use sake::end::End;
use sake_save::Save;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Step as Outcome;
use sake_windowscodecs_core::incoming::creating::{self, Extra, Found, Request, Supplied, Wanted};
use sake_windowscodecs_core::incoming::{Answer, Ask};

use super::Windowscodecs;
use super::foreign::{called, pending};
use core::ops::ControlFlow;
use super::loads;
use super::decoder;
use sake_windowscodecs_core::refusal::Refusal;
use super::objects::{Halt, Object, hand_out};

/// 呼ばれた関数。
const API: &str = "IWICImagingFactory::CreateDecoderFromStream";
/// IStream の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// ISequentialStream の Read。
const READ: u32 = 3;
/// IStream の Seek。
const SEEK: u32 = 5;
/// IStream の Stat。
const STAT: u32 = 12;
/// STATSTG の大きさ。
const STATSTG: usize = 72;
/// STATFLAG_NONAME。
const NO_NAME: u32 = 1;

/// 呼んだ方法の答えの受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Waiting {
    /// HRESULT だけ。
    Plain,
    /// Seek の書いた位置。
    Here,
    /// Stat の書いた STATSTG。
    Stat,
    /// Read の書いたブロックと読んだ数。
    Read {
        /// ヒープのブロック。
        block: u32,
        /// 頼んだ大きさ。
        len: u32,
    },
}

/// ゲームの流れ `stream` のデコーダーを作り始め、出力先 `out` へ書く。`on_load` は WICDecodeMetadataCacheOnLoad。
///
/// # 契約
/// - 拒む: core の [`creating::start`] の拒むもの
/// - 後: 流れの方法の呼び出し @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, out: Va, on_load: bool) -> Result<Reply, Halt> {
    let step = creating::start(lending(ctx), Request { stream, out, on_load });
    drive(ctx, step)
}

/// 流れの方法が `result` を返した後。
///
/// # 契約
/// - 拒む: core の [`creating::resume`] の拒むもの
/// - 後: 次の呼び出しか、作ったデコーダーを書いた答え @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: creating::Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let supplied = Supplied::Returned(Returned { value: result, blocks: contents.to_vec() });
    let step = creating::resume(lending(ctx), next, supplied);
    drive(ctx, step)
}

/// デコーダー作りに貸すもの。
///
/// # 契約
/// - 後: 次の名乗りの大きさとゲストのメモリ @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 借りる
fn lending<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> creating::State<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    creating::State { sniffing: &mut dll.sniffing, guest: Guest::new(env, process) }
}

/// 頼みがゲストの呼び出しになるか、呼び出しが答えるまで進める。
///
/// # 契約
/// - 拒む: 頼みの拒むもの
/// - 後: ゲストの呼び出しか、呼び出しの答え @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn drive(ctx: &mut Ctx<'_, '_, Windowscodecs>, mut step: Result<Outcome<Wanted, creating::Next>, sake_winapi::step::Halt>) -> Result<Reply, Halt> {
    loop {
        let (wanted, next) = match pending(ctx, API, step)? {
            ControlFlow::Continue(asked) => asked,
            ControlFlow::Break(reply) => return Ok(reply),
        };
        let supplied = match wanted {
            Wanted::Call(invoke) => return Ok(called(ctx, invoke, &super::Next::Opening(next))),
            Wanted::Alloc(len) => Supplied::Block(ctx.heap_alloc_zeroed(len)?),
            Wanted::Take { block, count } => Supplied::Taken(taken(ctx, block, count)?),
            Wanted::Searched => {
                decoder::searched(ctx)?;
                Supplied::Done
            }
            Wanted::Hand(found) => {
                handed(ctx, *found)?;
                Supplied::Done
            }
        };
        step = creating::resume(lending(ctx), next, supplied);
    }
}

/// 読みの置き場の先頭 `count` バイトを読んで、置き場を返す。
///
/// # 契約
/// - 拒む: 置き場を読めなければ access violation の答え、返せなければ `End`
/// - 後: 読んだバイト @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読んだ後で置き場を返せずに止まる
fn taken(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32, count: u32) -> Result<Vec<u8>, Halt> {
    let count = usize::try_from(count).map_err(|_| state("流れから読んだ数"))?;
    let bytes = ctx.read_vec_or_raise(Va::new(block), count)?.map_err(Halt::Answer)?;
    if !ctx.heap_free(block) {
        return Err(state("流れの読みの置き場").into());
    }
    Ok(bytes)
}

/// 読み終えた見出し `found` のデコーダーを作って出力先に書く。
///
/// # 契約
/// - 拒む: 出力先に書けなければ [`hand_out`] と同じ
/// - 後: 出力先に新しいデコーダー @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn handed(ctx: &mut Ctx<'_, '_, Windowscodecs>, found: Found) -> Result<(), Halt> {
    let Found { stream, out, base, data, file, extra } = found;
    decoder::searched(ctx)?;
    let (idat, scan, animation) = match extra {
        Extra::Png(idat) => (Some(*idat), None, None),
        Extra::Bitmap => (None, None, None),
        Extra::Jpeg(scan) => (None, Some(*scan), None),
        Extra::Gif(animation) => {
            loads::automation(ctx, Deed::ImagingGif)?;
            (None, None, Some(*animation))
        }
    };
    let mut decoding = decoder::of_stream(ctx, stream, (base, idat, scan), Rc::from(data), file)?;
    decoding.animation = animation;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), out)?;
    Ok(())
}

/// 流れ `stream` の方法 `ask` の呼び先と引数と、答えの受け取り方。
///
/// # 契約
/// - 拒む: 流れの表を読めなければ access violation の答え、置き場が取れなければ E_OUTOFMEMORY
/// - 後: 呼び先と引数 @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
fn prepared(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, ask: Ask) -> Result<(u32, Vec<Arg>, Waiting), Halt> {
    let (slot, args, waiting) = match ask {
        Ask::Query { iid } => (QUERY_INTERFACE, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], Waiting::Plain),
        Ask::AddRef => (ADD_REF, Vec::new(), Waiting::Plain),
        Ask::Release => (RELEASE, Vec::new(), Waiting::Plain),
        Ask::Here => (SEEK, vec![Arg::Value(0), Arg::Value(0), Arg::Value(1), Arg::Block(vec![0; 8])], Waiting::Here),
        Ask::Back { at } => (SEEK, sought(at, Arg::Value(0))?, Waiting::Plain),
        Ask::Go { at } => (SEEK, sought(at, Arg::Block(vec![0; 8]))?, Waiting::Plain),
        Ask::Read { len } => {
            let block = ctx.heap_alloc_zeroed(len)?.ok_or(Refusal::OutOfMemory)?;
            (READ, vec![Arg::Value(block), Arg::Value(len), Arg::Block(vec![0; 4])], Waiting::Read { block, len })
        }
        Ask::Stat => (STAT, vec![Arg::Block(vec![0; STATSTG]), Arg::Value(NO_NAME)], Waiting::Stat),
    };
    let target = ctx.method_at(ComObject(stream), slot)?.map_err(Halt::Answer)?;
    let args = core::iter::once(Arg::Value(stream)).chain(args).collect();
    Ok((target, args, waiting))
}

/// Seek(`at`, STREAM_SEEK_SET, `out`) の引数。
///
/// # 契約
/// - 拒む: 無い (`Result` は語に分ける失敗だけ)
/// - 後: 下の語、上の語、起点、受け取り先 @test(sake::guests wicincoming::the_default_host_matches_windows)
fn sought(at: u64, out: Arg) -> Result<Vec<Arg>, End> {
    let [a, b, c, d, e, f, g, h] = at.to_le_bytes();
    Ok(vec![Arg::Value(u32::from_le_bytes([a, b, c, d])), Arg::Value(u32::from_le_bytes([e, f, g, h])), Arg::Value(0), out])
}

/// 方法の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`、置き場を読めなければ access violation の答え
/// - 後: 読みは読んだ数だけのバイトで、置き場は返す @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読んだ後で置き場を返せずに止まる
fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, waiting: Waiting, result: u32, contents: &[Vec<u8>]) -> Result<Answer, Halt> {
    let first = || contents.first().ok_or(state("流れに渡した場所"));
    let quad = |bytes: &[u8], at: usize| bytes.get(at..).and_then(<[u8]>::first_chunk).map(|word| u64::from_le_bytes(*word)).ok_or(state("流れに渡した場所"));
    let mut answer = Answer { result, value: 0, bytes: Vec::new() };
    match waiting {
        Waiting::Plain => {}
        Waiting::Here => answer.value = quad(first()?, 0)?,
        Waiting::Stat => answer.value = quad(first()?, 8)?,
        Waiting::Read { block, len } => {
            let done = first()?.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or(state("流れに渡した場所"))?;
            let count = usize::try_from(done.min(len)).map_err(|_| state("流れから読んだ数"))?;
            answer.bytes = ctx.read_vec_or_raise(Va::new(block), count)?.map_err(Halt::Answer)?;
            if !ctx.heap_free(block) {
                return Err(state("流れの読みの置き場").into());
            }
        }
    }
    Ok(answer)
}
