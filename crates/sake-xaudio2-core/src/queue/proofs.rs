//! 待ち行列の一歩の性質。知らせの順は guest/xaudiocb.golden と guest/xaudioend.golden が確かめる。

use super::*;
use crate::pace::Walk;
use crate::units::{Rate, Ratio};

/// 任意の頼み。
fn asked() -> Asked {
    Asked { begin: kani::any(), length: kani::any(), loop_begin: kani::any(), loop_length: kani::any(), loops: kani::any() }
}

/// 確かめを通った任意の範囲。
fn region(frames: u32) -> Region {
    let region = Region::new(Frames(frames), asked());
    kani::assume(region.is_some());
    region.unwrap()
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_regions_are_ordered() {
    let (frames, asked): (u32, Asked) = (kani::any(), asked());
    if let Some(Region { play: (begin, end), looped: (first, turn), loops }) = Region::new(Frames(frames), asked) {
        assert!(begin < end && end <= frames);
        assert!(first < turn && turn <= end && turn > begin);
        assert_eq!(u32::from(loops), asked.loops);
        assert!(asked.length == 0 && end == frames || end - begin == asked.length);
    }
}

/// 任意の所まで使ったバッファ。
fn buffer() -> Buffer {
    let region = region(1 << 6);
    let mut buffer = Buffer::new(SampleData(kani::any()), Context(kani::any()), if kani::any() { Place::Last } else { Place::Middle }, region);
    buffer.at = kani::any();
    buffer.begun = kani::any();
    kani::assume(if buffer.begun { buffer.at <= buffer.turn() } else { buffer.at == region.play.0 });
    buffer
}

/// `buffer` だけの待ち行列の、任意の拍の途中の次の出来事。
fn stepped(buffer: Buffer, left: u32) -> (Event, SourceQueue) {
    let need = kani::any();
    kani::assume(left <= need);
    let mut queue = SourceQueue::new();
    queue.buffers.push_back(buffer);
    queue.joined = 1;
    let pace = Pace::new(Rate::DEFAULT, Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Single);
    queue.stage = Stage::Playing(Playing { pace, need: Frames(need), left, ends: false });
    (queue.advance(), queue)
}

#[kani::proof]
#[kani::unwind(3)]
fn xaudio2_takes_add_up_to_the_rest() {
    let (buffer, left) = (buffer(), kani::any());
    let (event, queue) = stepped(buffer, left);
    let after = queue.buffers.front().copied();
    match event {
        Event::Take(span) => {
            let after = after.unwrap();
            assert!(span.frames.0 != 0 && span.frames.0 <= left && span.first.0 == buffer.at && queue.used == u64::from(span.frames.0));
            assert!(after.at == buffer.at + span.frames.0 && after.at <= buffer.turn() && after.region == buffer.region);
        }
        Event::BufferStart(context) => assert!(context == buffer.context && after.unwrap().begun && after.unwrap().at == buffer.at),
        Event::LoopEnd(context) => {
            let after = after.unwrap();
            assert!(context == buffer.context && buffer.at == buffer.turn() && after.at == buffer.region.looped.0);
            assert_eq!(after.region.loops, if buffer.region.loops == ENDLESS { ENDLESS } else { buffer.region.loops - 1 });
        }
        Event::BufferEnd(context) => assert!(context == buffer.context && buffer.rest() == 0 && after.is_none()),
        Event::PassEnd(_) => assert!(left == 0 && after.unwrap().at == buffer.at),
        Event::PassStart(_) | Event::StreamEnd | Event::Rest => unreachable!(),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_loops_add_up_to_the_rest() {
    let mut buffer = buffer();
    let (rest, frames): (_, u32) = (buffer.rest(), kani::any());
    kani::assume(buffer.at <= buffer.turn() && frames <= buffer.turn() - buffer.at);
    buffer.at += frames;
    if buffer.region.loops == ENDLESS {
        assert_eq!(buffer.rest(), u32::MAX);
        return;
    }
    assert_eq!(buffer.rest(), rest - frames);
    if buffer.at == buffer.turn() && buffer.region.loops != 0 {
        buffer.at = buffer.region.looped.0;
        buffer.region.loops -= 1;
        assert_eq!(buffer.rest(), rest - frames);
    }
}
