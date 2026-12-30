//! DirectWrite を呼び返しながら描く手順。

use sake_num::guid;
use sake_vector::paint::Clip;
use sake_vector::queue::Step as Draw;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::step::{Halt, Step};
use sake_winapi::word::Word;

use super::{CLIP, Compatible, Job, Laying, NO_SNAP, Stepped, Text, Waiting, done};
use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::answers::succeeded;
use crate::paints::Painter;
use crate::places::{Placed, word_at};

/// IDWriteFactory::CreateTextLayout の番号。
const CREATE_TEXT_LAYOUT: Slot = Slot(18);
/// IDWriteFactory::CreateGdiCompatibleTextLayout の番号。
const CREATE_GDI_LAYOUT: Slot = Slot(19);
/// IDWriteTextLayout::Draw の番号。
const DRAW: Slot = Slot(58);
/// IDWriteTextLayout::GetMetrics の番号。
const GET_METRICS: Slot = Slot(60);

/// 4 バイトの場所。
fn room() -> Argument {
    Argument::Block(vec![0; 4])
}

/// 語の並びのバイト。
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// DWriteCreateFactory の引数 (共有の工場、IDWriteFactory の IID、出力先)。
pub(super) fn factory_arguments() -> Vec<Argument> {
    let factory = guid(0xB859EE5A_D838_4B5B_A2E8_1ADC7D93DB48);
    vec![Argument::Value(0), Argument::Block(factory.to_vec()), room()]
}

/// 物 `object` の `slot` 番目の方法を `rest` で呼び、戻ったら `next` を続ける。
fn calls(guest: &mut Guest<'_>, object: u32, slot: Slot, rest: Vec<Argument>, next: Waiting) -> Stepped {
    let invoke = Invoke::method(guest, (ComObject(object), Word::Narrow), slot, rest)?;
    Ok(Step::Ask(Laying::Call(invoke), next))
}

/// 工場 `factory` でレイアウトを作る。
fn creating(guest: &mut Guest<'_>, factory: u32, text: Text, next: Waiting) -> Stepped {
    let [width, height] = text.size;
    let mut args = [text.string, text.length, text.format, width, height].map(Argument::Value).to_vec();
    let slot = match text.gdi {
        None => CREATE_TEXT_LAYOUT,
        Some(Compatible { pixels, matrix, natural }) => {
            args.extend([Argument::Value(pixels), Argument::Block(bytes(&matrix)), Argument::Value(u32::from(natural))]);
            CREATE_GDI_LAYOUT
        }
    };
    args.push(room());
    calls(guest, factory, slot, args, next)
}

/// 成功した方法の書いた場所の語。
fn made(returned: &Returned, block: Option<&Vec<u8>>) -> Result<u32, Halt> {
    let word = block.and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word));
    word.filter(|_| returned.value & 0x8000_0000 == 0).ok_or_else(|| refused(D2d1Case::UnmeasuredText))
}

/// レイアウトのできた `job` を描き始める。切り抜くならレイアウトの寸法を聞き、他は描き手を作る。
pub(super) fn begun(painter: &mut Painter<'_>, job: Job) -> Stepped {
    if job.options & !(NO_SNAP | CLIP) != 0 {
        return Err(refused(D2d1Case::UnmeasuredText));
    }
    if job.options & CLIP != 0 {
        return calls(&mut painter.guest, job.layout, GET_METRICS, vec![Argument::Block(vec![0; 36])], Waiting::Measured(job));
    }
    Ok(renderer(job))
}

/// 描き手を作る頼み。
const fn renderer(job: Job) -> Step<Laying, Waiting> {
    let unsnapped = job.options & NO_SNAP != 0;
    Step::Ask(Laying::Renderer { target: job.target, brush: job.brush, unsnapped }, Waiting::Rendering(job))
}

/// レイアウトの寸法 (DWRITE_TEXT_METRICS) の幅と高さで切り抜きを積んでから描き手を作る。
fn clipped(painter: &mut Painter<'_>, job: Job, returned: &Returned) -> Stepped {
    let metric = |at| returned.blocks.first().and_then(|metrics| word_at(metrics, at)).ok_or_else(|| refused(D2d1Case::UnmeasuredText));
    let [width, height] = [metric(5)?, metric(6)?].map(Real::from_bits);
    let origin = job.origin.map(Real::from_bits);
    let held = painter.painting.drawn(job.target).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let canvas = held.canvas();
    let clip = Clip::new(&canvas, Placed { origin, size: [width, height] }.edges()).map_err(|case| refused(D2d1Case::from(case)))?;
    held.scene.push();
    held.queue.add(Draw::Push(clip));
    Ok(renderer(job))
}

/// 切り抜きを捨てて、作った物を放し始める。
fn unclipped(painter: &mut Painter<'_>, job: Job) -> Stepped {
    if job.options & CLIP != 0 {
        let held = painter.painting.drawn(job.target).ok_or_else(|| refused(D2d1Case::NotObject))?;
        if held.scene.pop(held.state.tags) {
            held.queue.add(Draw::Pop);
        }
    }
    match job.factory {
        Some(factory) => calls(&mut painter.guest, job.layout, Slot::RELEASE, Vec::new(), Waiting::Released(factory)),
        None => done(),
    }
}

/// 頼みの答えを受けて、次を決める。
pub(super) fn resume(mut painter: Painter<'_>, next: Waiting, returned: &Returned) -> Stepped {
    match next {
        Waiting::Factory(job, text) => {
            let factory = made(returned, returned.blocks.get(1))?;
            creating(&mut painter.guest, factory, text, Waiting::Made(Job { factory: Some(factory), ..job }))
        }
        Waiting::Made(job) => {
            // 作ったレイアウトは、終わりの引数。
            let layout = made(returned, returned.blocks.last())?;
            begun(&mut painter, Job { layout, ..job })
        }
        Waiting::Measured(job) => {
            succeeded(returned.value)?;
            clipped(&mut painter, job, returned)
        }
        Waiting::Rendering(job) => {
            let renderer = returned.value;
            let [x, y] = job.origin;
            let rest = [0, renderer, x, y].map(Argument::Value).to_vec();
            calls(&mut painter.guest, job.layout, DRAW, rest, Waiting::Painted { job, renderer })
        }
        Waiting::Painted { job, renderer } => {
            succeeded(returned.value)?;
            Ok(Step::Ask(Laying::Drop(renderer), Waiting::Dropped(job)))
        }
        Waiting::Dropped(job) => unclipped(&mut painter, job),
        Waiting::Released(factory) => calls(&mut painter.guest, factory, Slot::RELEASE, Vec::new(), Waiting::Finished),
        Waiting::Finished => done(),
    }
}
