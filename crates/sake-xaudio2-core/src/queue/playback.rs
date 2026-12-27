//! 一回の処理で待ち行列を進める。

use sake_num::{Absent, OrAbsent as _};
use crate::pace::{Pace, Position};
use crate::units::Frames;
use super::*;

impl SourceQueue {
    /// 次の出来事まで進む。
    ///
    /// # 契約
    /// - 後: 始めた拍なら PassStart、使う範囲とバッファの始めと終わり、PassEnd の順。終われば Rest @kani(xaudio2_takes_add_up_to_the_rest) @test(passes_follow_the_list_of_samples)
    pub fn advance(&mut self) -> Event {
        match self.stage {
            Stage::Resting => Event::Rest,
            Stage::Due(pace) => self.open(pace),
            Stage::Playing(playing) => self.play(playing),
        }
    }

    /// 要る標本を数えて使い始める。答えは、待っているバッファで足りない数。
    pub(super) fn open(&mut self, pace: Pace) -> Event {
        let need = pace.need(self.position);
        let want = self.want(need);
        self.stage = Stage::Playing(Playing { pace, need, left: want, ends: false });
        let ready = self.buffers.iter().take(self.joined).map(Buffer::rest).fold(0, u32::saturating_add);
        Event::PassStart(Frames(want.saturating_sub(ready)))
    }

    /// `need` 標本を出すのに、残りの他に使う標本の数 (単位の区切りに切り上げる)。
    pub(super) fn want(&self, need: Frames) -> u32 {
        let missing = need.0.saturating_sub(self.held);
        missing.checked_next_multiple_of(self.grain).absent(Absent::OutOfRange, missing)
    }

    /// 鳴っている拍を一歩進める。
    pub(super) fn play(&mut self, mut playing: Playing) -> Event {
        if playing.ends {
            playing.ends = false;
            self.used = 0;
            self.stage = Stage::Playing(playing);
            return Event::StreamEnd;
        }
        let Some(buffer) = self.buffers.front_mut().filter(|_| self.joined != 0) else { return self.close(playing) };
        let turn = buffer.turn();
        if buffer.begun && buffer.at >= turn {
            let context = buffer.context;
            if buffer.region.loops != 0 {
                if buffer.region.loops != ENDLESS {
                    buffer.region.loops = buffer.region.loops.saturating_sub(1);
                }
                buffer.at = buffer.region.looped.0;
                return Event::LoopEnd(context);
            }
            playing.ends = buffer.place == Place::Last;
            self.buffers.pop_front();
            self.joined = self.joined.saturating_sub(1);
            self.stage = Stage::Playing(playing);
            return Event::BufferEnd(context);
        }
        if playing.left == 0 {
            return self.close(playing);
        }
        if !buffer.begun {
            buffer.begun = true;
            return Event::BufferStart(buffer.context);
        }
        let frames = playing.left.min(turn.saturating_sub(buffer.at));
        let span = Span { data: buffer.data, first: Frames(buffer.at), frames: Frames(frames) };
        buffer.at = buffer.at.saturating_add(frames);
        playing.left = playing.left.saturating_sub(frames);
        self.used = self.used.saturating_add(u64::from(frames));
        self.stage = Stage::Playing(playing);
        Event::Take(span)
    }

    /// 拍を終える: 使った標本の数を GetState に写し、位置を進め、出す標本の数を答える。標本の要る拍で使うバッファが無くて一つも
    /// 使えなければ、残りが足りる数でも捨てて何も出さず、次は初めの位置から (guest/xaudioadpcm.golden の eight と late)。
    pub(super) fn close(&mut self, playing: Playing) -> Event {
        let want = self.want(playing.need);
        let got = want.saturating_sub(playing.left);
        let starved = playing.need != Frames(0) && got == 0 && self.joined == 0;
        let ready = if starved { 0 } else { self.held.saturating_add(got) };
        let served = ready.min(playing.need.0);
        self.held = ready.saturating_sub(served);
        self.position = if starved { Position::START } else { playing.pace.after(self.position, playing.need) };
        self.played = self.used;
        self.stage = Stage::Resting;
        Event::PassEnd(Frames(served))
    }
}
