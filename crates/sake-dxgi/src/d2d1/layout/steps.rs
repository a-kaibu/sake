//! DirectWrite を呼び返しながら文字の並びを描く手順。

use sake_d2d1_core::places::{Placed, word_at};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_vector::paint::Clip;
use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::factory::reals;
use crate::d2d1::object::{Object, create, release};
use crate::d2d1::queue::Step as Drawn;
use crate::d2d1::target::change;
use super::{CLIP, DRAW, GET_METRICS, Job, LAYOUT, NO_SNAP, Painter, RELEASE, Step, TEXT, creation, unmeasured};

/// ゲストのオブジェクト `object` の `slot` 番の方法を呼び、`step` で続ける。
///
/// # 契約
/// - 拒む: 仮想関数の表が読めなければ access violation
/// - 後: 方法を呼んでいる
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, D2d1>, object: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(ComObject(object), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(object)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &crate::d2d1::Next::Layout(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// レイアウトのできた `job` を描き始める。
///
/// # 契約
/// - 拒む: 測っていない選択肢なら `UnmeasuredText`
/// - 後: 切り抜くならレイアウトの寸法を聞き、他は描き手で描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job) -> Result<Reply, End>)]
pub(super) fn begun(ctx: &mut Ctx<'_, '_, D2d1>, job: Job) -> Result<Reply, End> {
    if job.options & !(NO_SNAP | CLIP) != 0 {
        return Err(unmeasured(LAYOUT));
    }
    if job.options & CLIP != 0 {
        return asked(ctx, job.layout, GET_METRICS, vec![Arg::Block(vec![0; 36])], Step::Measured(job));
    }
    drawn(ctx, job)
}

/// 描き手を作って、レイアウトの Draw を呼ぶ。
///
/// # 契約
/// - 拒む: 描き手の区画を作れなければ `End`
/// - 後: Draw を呼んでいる @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job) -> Result<Reply, End>)]
fn drawn(ctx: &mut Ctx<'_, '_, D2d1>, job: Job) -> Result<Reply, End> {
    let painter = Painter { target: job.target, brush: job.brush, unsnapped: job.options & NO_SNAP != 0 };
    let renderer = create(ctx, LAYOUT, Object::Renderer(painter))?;
    let [x, y] = job.origin;
    asked(ctx, job.layout, DRAW, vec![Arg::Value(0), Arg::Value(renderer), Arg::Value(x), Arg::Value(y)], Step::Painted { job, renderer })
}

/// 渡した寸法の区画の `at` 番目の語。
fn metric(contents: &[Vec<u8>], at: usize) -> Option<u32> {
    word_at(contents.first()?, at)
}

/// レイアウトの寸法 `metrics` (DWRITE_TEXT_METRICS) の幅と高さで切り抜きを積んでから描く。
///
/// # 契約
/// - 拒む: 寸法が足りないか、切り抜きの作れない原点なら `End`
/// - 後: 切り抜きを積んで、Draw を呼んでいる @test(sake::guests d2dlayout::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, &[Vec<u8>]) -> Result<Reply, End>)]
fn clipped(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let (Some(width), Some(height)) = (metric(contents, 5), metric(contents, 6)) else { return Err(state("レイアウトの寸法を書く場所")) };
    let [x, y] = reals(job.origin);
    let [width, height] = reals([width, height]);
    let held = change(ctx, LAYOUT, job.target)?;
    let canvas = held.canvas();
    let clip = Clip::new(&canvas, Placed { origin: [x, y], size: [width, height] }.edges()).map_err(|case| unsupported(LAYOUT, D2d1Case::from(case)))?;
    held.scene.push();
    held.queue.add(Drawn::Push(clip));
    drawn(ctx, job)
}

/// 呼んだ方法の答え `result` と、引数の中身 `contents` を受けて続ける。
///
/// # 契約
/// - 拒む: 失敗した HRESULT は `UnmeasuredText`
/// - 後: 次の方法を呼ぶか、呼び出し元へ戻る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 続きの失敗
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::d2d1) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let made = |at: usize| contents.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).filter(|_| result & 0x8000_0000 == 0).ok_or(unmeasured(TEXT));
    match step {
        Step::Factory(job, text) => {
            let factory = made(1)?;
            let (slot, args) = creation(text);
            asked(ctx, factory, slot, args, Step::Made(Job { factory: Some(factory), ..job }))
        }
        Step::Made(job) => {
            // 作ったレイアウトは、終わりの引数。
            let layout = contents.last().and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).filter(|_| result & 0x8000_0000 == 0).ok_or(unmeasured(TEXT))?;
            begun(ctx, Job { layout, ..job })
        }
        Step::Measured(job) => {
            if result & 0x8000_0000 != 0 {
                return Err(unmeasured(LAYOUT));
            }
            clipped(ctx, job, contents)
        }
        Step::Painted { job, renderer } => {
            if result & 0x8000_0000 != 0 {
                return Err(unmeasured(LAYOUT));
            }
            release(ctx, (ComObject(renderer),))?;
            if job.options & CLIP != 0 {
                let held = change(ctx, LAYOUT, job.target)?;
                if held.scene.pop(held.state.tags) {
                    held.queue.add(Drawn::Pop);
                }
            }
            match job.factory {
                Some(factory) => asked(ctx, job.layout, RELEASE, Vec::new(), Step::Released(factory)),
                None => Ok(Reply::Return(0)),
            }
        }
        Step::Released(factory) => asked(ctx, factory, RELEASE, Vec::new(), Step::Finished),
        Step::Finished => Ok(Reply::Return(0)),
    }
}
