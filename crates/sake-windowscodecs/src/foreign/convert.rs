//! ゲストの作った源の上の、形式の変換器の初期化の殻。core の [`sake_windowscodecs_core::converting::outside`] の頼みを運ぶ。
//!
//! 全て Windows 実機 (guest/wicguestconv.golden) で測った。

use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::concluded;
use sake_image::Format;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Step as Outcome;
use sake_windowscodecs_core::converting::initializing::Asked;
use sake_windowscodecs_core::converting::outside::{self, Init, Supplied, Wanted};
pub use sake_windowscodecs_core::converting::outside::Next;

use super::calls::invoked;
use super::create::dropped;
use super::sample;
use crate::Windowscodecs;
use crate::factory::format_at;
use crate::loads::inked;
use crate::objects::{Halt, counting, made};

/// 呼んでいる方法の名前。
const API: &str = "IWICFormatConverter::Initialize";

/// 初期化を始める。
///
/// # 契約
/// - 拒む: core の [`outside::start`] の拒むもの
/// - 後: 始めの源の呼び出し @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, format: Va, asked: Asked) -> Result<Reply, Halt> {
    let step = outside::start(counting(ctx), Init { this, source, format, asked, chosen: 0 });
    drive(ctx, step)
}

/// 源の色を読み終えた (`value` はその答え) 後の、初期化の続き。
///
/// # 契約
/// - 拒む: core の [`outside::resume`] の拒むもの
/// - 後: 次の呼び出しか、初期化の答え @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub(super) fn colors_read(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: Next, value: u32) -> Result<Reply, Halt> {
    let step = outside::resume(counting(ctx), next, Supplied::Colors(value));
    drive(ctx, step)
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: core の [`outside::resume`] の拒むもの
/// - 後: 次の呼び出しか、初期化の答え @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let supplied = Supplied::Returned(Returned { value: result, blocks: contents.to_vec() });
    let step = outside::resume(counting(ctx), next, supplied);
    drive(ctx, step)
}

/// 頼みがゲストの呼び出しになるか、初期化が答えるまで進める。
///
/// # 契約
/// - 拒む: 頼みの拒むもの
/// - 後: ゲストの呼び出しか、初期化の答え @test(sake::guests wicguestconv::the_default_host_matches_windows)
fn drive(ctx: &mut Ctx<'_, '_, Windowscodecs>, mut step: Result<Outcome<Wanted, Next>, sake_winapi::step::Halt>) -> Result<Reply, Halt> {
    loop {
        let (wanted, next) = match step {
            Ok(Outcome::Ask(wanted, next)) => (wanted, next),
            Ok(Outcome::Done(answer)) => return Ok(concluded(ctx, API, Ok(answer))?),
            Err(halt) => return Ok(concluded(ctx, API, Err(halt))?),
        };
        let supplied = match wanted {
            Wanted::Call(invoke) => return Ok(invoked(ctx, invoke, super::Step::Convert(next))),
            Wanted::Sample { start, size } => {
                return match size {
                    Some(size) => sample::inked_from(ctx, start, size, next),
                    None => sample::start(ctx, start, Some(next)),
                };
            }
            Wanted::Object(object) => Supplied::Made(made(ctx, *object)?),
            Wanted::Format(format) => Supplied::Format(looked(ctx, format)?),
            Wanted::Inked => {
                inked(ctx)?;
                Supplied::Done
            }
            Wanted::Drop(palette) => {
                dropped(ctx, palette)?;
                Supplied::Done
            }
        };
        step = outside::resume(counting(ctx), next, supplied);
    }
}

/// 番地の GUID の形式。失敗の答えは HRESULT にする。
///
/// # 契約
/// - 拒む: HRESULT でない止まり方はそのまま
/// - 後: 形式か失敗の HRESULT @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 部品の表を引いたことを覚える
fn looked(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Va) -> Result<Result<Format, u32>, Halt> {
    match format_at(ctx, API, format) {
        Ok(format) => Ok(Ok(format)),
        Err(Halt::Answer(Reply::Return(code))) => Ok(Err(code)),
        Err(halt) => Err(halt),
    }
}
