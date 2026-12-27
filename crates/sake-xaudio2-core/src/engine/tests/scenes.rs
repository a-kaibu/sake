//! Windows の記録と同じ順で声を操作する場面。

use crate::units::Ratio;
use crate::voice::Filter;
use super::super::*;
use super::*;

/// 知らせの中の手順 (拍の番号) か、知らせを見た時の手順。
pub(super) type Steps = fn(&mut Run, u32);

pub(super) type Seen = fn(&mut Run, char, u32);

pub(super) fn nothing(_: &mut Run, _: char, _: u32) {}

pub(super) fn both(run: &mut Run, at: u32) {
    if at == 1 {
        for voice in 0..2 {
            for context in 1..=3 {
                run.submit(voice, 5000, 0, context, Caller::Sound);
            }
            run.start(voice);
        }
    }
    if at == 3 {
        for voice in 0..2 {
            run.change(voice, None, Change::Flush, Caller::Sound);
        }
    }
}

pub(super) fn first(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 5000, 0, 1, Caller::Sound);
        run.submit(0, 5000, 0, 2, Caller::Sound);
        run.start(0);
    }
}

pub(super) fn waiting(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 5000, 0, 1, Caller::Sound);
    }
}

pub(super) fn hungry(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.start(0);
    }
}

pub(super) fn looping(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 600, 255, 1, Caller::Sound);
        run.start(0);
    }
}

/// 声 1 の四つ目の拍の始めの知らせか。
pub(super) fn now(run: &Run, kind: char, voice: u32) -> bool {
    kind == 'P' && voice == 1 && run.step == 4
}

/// 四つ目の拍の終わりの知らせか。
pub(super) fn closing(run: &Run, kind: char) -> bool {
    kind == 'F' && run.step == 4
}

pub(super) fn ratio(run: &mut Run, caller: Caller) {
    run.change(0, None, Change::Ratio(Ratio::new(2.0).expect("2")), caller);
}

pub(super) fn ratio_bits(run: &Run) -> u32 {
    run.engine.voice(VoiceId(0)).and_then(Voice::source).expect("source").ratio().value().to_bits() >> 16
}

pub(super) fn filter_bits(run: &Run) -> u32 {
    run.engine.voice(VoiceId(0)).expect("voice").filter().words()[1] >> 16
}

pub(super) const OTHER: Caller = Caller::Other;

pub(super) fn flush_first(run: &mut Run) {
    run.change(0, None, Change::Flush, OTHER);
    run.look(0);
}

pub(super) fn stop_first(run: &mut Run) {
    run.change(0, None, Change::Stop, OTHER);
    run.look(0);
}

pub(super) fn mark_first(run: &mut Run) {
    run.change(0, None, Change::Discontinuity, OTHER);
}

pub(super) fn exit_first(run: &mut Run) {
    run.change(0, None, Change::ExitLoop, OTHER);
}

pub(super) fn submit_first(run: &mut Run) {
    run.submit(0, 5000, 0, 7, OTHER);
    run.look(0);
}

pub(super) fn submit_flush_first(run: &mut Run) {
    run.submit(0, 5000, 0, 7, OTHER);
    run.change(0, None, Change::Flush, OTHER);
    run.submit(0, 5000, 0, 8, OTHER);
    run.look(0);
}

pub(super) fn look_ratio(run: &mut Run) {
    ratio(run, OTHER);
    let bits = ratio_bits(run);
    run.result(bits);
}

pub(super) fn filter_first(run: &mut Run) {
    let low = Filter::new(0, 0.5, 1.0).expect("filter");
    run.change(0, None, Change::Filter(low), OTHER);
    run.result(0);
    let bits = filter_bits(run);
    run.result(bits);
}

/// 他のスレッドが操作を終えるまで、知らせの中で待つ。
pub(super) fn across(run: &mut Run, what: fn(&mut Run)) {
    what(run);
    run.result(1);
}

pub(super) fn filter_seen(run: &mut Run, kind: char, voice: u32) {
    let opening = kind == 'P' && voice == 1 && run.step > 3;
    let closed = kind == 'Q' && voice == 0 && run.step > 3;
    if opening || closed {
        let bits = filter_bits(run);
        run.result(bits);
    }
    if opening && run.step == 4 {
        across(run, filter_first);
    }
}
