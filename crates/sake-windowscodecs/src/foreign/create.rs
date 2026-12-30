//! ゲストの作った源からのビットマップの殻: core の [`sake_windowscodecs_core::making`] の頼みを運ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::step::concluded;
use sake_image::{Format, Size};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::Step;
pub use sake_windowscodecs_core::making::Next;
use sake_windowscodecs_core::making::{self, Fill, Part, Start, Supplied, Wanted};

use super::lazy;
use crate::Windowscodecs;
use crate::bitmap::{self, Held};
use crate::objects::{Halt, counting, drop_reference, made};

/// 呼んでいる方法の名前。
const API: &str = "IWICImagingFactory::CreateBitmapFromSource";

/// 源に聞き始める。
///
/// # 契約
/// - 前: 工場と出力先と源は確かめた後 @caller
/// - 拒む: core の [`making::start`] の拒むもの
/// - 後: 始めの源の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, out: Va, part: Part) -> Result<Reply, Halt> {
    let step = making::start(counting(ctx), Start { source, out: out.get(), part });
    drive(ctx, step)
}

/// 写していないビットマップ `fill.this` を、源 `source` の全体から写し始める。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 変換の元のインターフェイスを尋ねる @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn filling(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, fill: Fill) -> Result<Reply, Halt> {
    let step = making::start(counting(ctx), Start { source, out: 0, part: Part::Fill(fill) });
    drive(ctx, step)
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: core の [`making::resume`] の拒むもの
/// - 後: 次の呼び出しか、始めた方法の答え @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let supplied = Supplied::Returned(Returned { value: result, blocks: contents.to_vec() });
    let step = making::resume(counting(ctx), next, supplied);
    drive(ctx, step)
}

/// 頼みがゲストの呼び出しになるか、方法が答えるまで進める。
///
/// # 契約
/// - 拒む: 頼みの拒むもの
/// - 後: ゲストの呼び出しか、始めた方法の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で止まる
fn drive(ctx: &mut Ctx<'_, '_, Windowscodecs>, mut step: Result<Step<Wanted, Next>, sake_winapi::step::Halt>) -> Result<Reply, Halt> {
    loop {
        let (wanted, next) = match step {
            Ok(Step::Ask(wanted, next)) => (wanted, next),
            Ok(Step::Done(answer)) => return Ok(concluded(ctx, API, Ok(answer))?),
            Err(halt) => return Ok(concluded(ctx, API, Err(halt))?),
        };
        let supplied = match wanted {
            Wanted::Call(invoke) => return Ok(called(ctx, invoke, next)),
            Wanted::Use(fill) => return lazy::used(ctx, fill),
            Wanted::Placed { format, size } => Supplied::Placed(placed(ctx, format, size)?),
            Wanted::Object { drop, object } => {
                dropped(ctx, drop)?;
                Supplied::Made(made(ctx, *object)?)
            }
            Wanted::Release { palette, block } => {
                dropped(ctx, palette)?;
                freed(ctx, block)?;
                Supplied::Done
            }
        };
        step = making::resume(counting(ctx), next, supplied);
    }
}

/// ゲストの呼び出しの頼み `invoke` を、戻ったら `next` を続けて呼ぶ。
///
/// # 契約
/// - 後: 呼び出しの答え @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの続きを積むために借りる
fn called(ctx: &mut Ctx<'_, '_, Windowscodecs>, invoke: Invoke, next: Next) -> Reply {
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Arg::Value(value),
        Argument::LongPtr(value) => Arg::Exact(value),
        Argument::Block(bytes) => Arg::Block(bytes),
    });
    sake::win::leaf::call(ctx, invoke.target, args.collect(), &crate::Next::Source(super::Step::Create(next)))
}

/// 大きさ `size` のビットマップのブロック。取れない訳は HRESULT にする。
///
/// # 契約
/// - 拒む: HRESULT でない止まり方はそのまま
/// - 後: ブロックか失敗の HRESULT @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープを取る
fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Format, size: Size) -> Result<Result<Held, u32>, Halt> {
    match bitmap::placed(ctx, format, size) {
        Ok(held) => Ok(Ok(held)),
        Err(Halt::Answer(Reply::Return(code))) => Ok(Err(code)),
        Err(halt) => Err(halt),
    }
}

/// 源に渡したパレットの物を離す。
///
/// # 契約
/// - 拒む: WIC の物でなければ `End`
/// - 後: 0 は何もしない @test(sake::guests wicguestbmp::the_default_host_matches_windows)
pub(crate) fn dropped(ctx: &mut Ctx<'_, '_, Windowscodecs>, palette: u32) -> Result<(), Halt> {
    if palette != 0 {
        drop_reference(ctx, API, palette)?;
    }
    Ok(())
}

/// 写しを捨てるときに、取ったブロックを返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `End`
/// - 後: 0 は何もしない @test(sake::guests wiclazy::the_default_host_matches_windows)
fn freed(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32) -> Result<(), End> {
    if block == 0 {
        return Ok(());
    }
    ctx.heap_return(block, "ビットマップの置き場")
}
