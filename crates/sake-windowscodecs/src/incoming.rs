//! ゲームの作った流れ (IStream) からのデコーダー作りと画素の写し。
//!
//! 作り方は core の [`sake_windowscodecs_core::incoming::creating`] が決め、ここは流れを呼び、置き場を扱い、物を作る。画素の写し
//! は [`copy`]。

pub(super) mod copy;

use std::rc::Rc;
use core::ops::ControlFlow;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::Guest;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Step as Outcome;
use sake_windowscodecs_core::incoming::creating::{self, Extra, Found, Request, Supplied, Wanted};

use super::Windowscodecs;
use super::foreign::{called, pending};
use super::loads;
use super::decoder;
use super::objects::{Halt, Object, hand_out};

/// 呼ばれた関数。
const API: &str = "IWICImagingFactory::CreateDecoderFromStream";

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
            // OnLoad は作成で塊を読むので、塊の読み手のクラスも作られている。
            if animation.listed().is_some() {
                loads::reader(ctx, false)?;
            }
            (None, None, Some(*animation))
        }
    };
    let mut decoding = decoder::of_stream(ctx, stream, (base, idat, scan), Rc::from(data), file)?;
    decoding.animation = animation;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), out)?;
    Ok(())
}
