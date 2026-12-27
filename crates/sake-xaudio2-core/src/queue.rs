//! ソース声の待ち行列と、一回の拍で起こることの順。
//!
//! 知らせる関数はゲストの手続きなので、拍は一つの出来事ごとに止まり、手続きから戻ったら続きへ進む ([`SourceQueue::next`])。手続きの中で
//! 足したバッファは同じ拍で使われ、他のスレッドの足したバッファは次の拍から使われ (guest/xaudiocross.golden)、止める・掃き出す・流れを終える頼みは次の拍から効く (guest/xaudiocb.golden と
//! guest/xaudioend.golden)。使う標本は [`Event::Take`] の範囲で返し、読むのは呼ぶ側。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use std::collections::VecDeque;

use sake_save::Save;

use crate::adpcm::Block;
use crate::pace::{Pace, Position};
use crate::units::{Context, Frames, SampleData};

/// 待てるバッファの数 (XAUDIO2_MAX_QUEUED_BUFFERS)。
const MOST_BUFFERS: usize = 64;
/// 終わりの無い繰り返しの回数 (XAUDIO2_LOOP_INFINITE)。
const ENDLESS: u8 = 255;

/// 鳴らす範囲と繰り返す範囲 (標本の番号)。[`Region::new`] が確かめる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = Region::ordered)]
pub struct Region {
    /// 鳴らす範囲。
    #[save(1)]
    play: (u32, u32),
    /// 繰り返す範囲 (繰り返さなければ鳴らす範囲)。
    #[save(2)]
    looped: (u32, u32),
    /// 繰り返す回数。
    #[save(3)]
    loops: u8,
}

/// XAUDIO2_BUFFER の範囲の欄。確かめる前の、アプリの書いた語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// PlayBegin。
    pub begin: u32,
    /// PlayLength。
    pub length: u32,
    /// LoopBegin。
    pub loop_begin: u32,
    /// LoopLength。
    pub loop_length: u32,
    /// LoopCount。
    pub loops: u32,
}

impl Asked {
    /// 範囲の欄がどれも `grain` 標本の区切りの上にあるか (ADPCM のブロックの区切り)。
    #[must_use]
    pub fn on(self, grain: u32) -> bool {
        [self.begin, self.length, self.loop_begin, self.loop_length].into_iter().all(|frames| frames.checked_rem(grain) == Some(0))
    }
}

impl Region {
    /// `frames` 標本のバッファの、頼まれた範囲。
    ///
    /// # 契約
    /// - 拒む: 範囲がバッファの外、繰り返さないのに範囲を頼んだ、繰り返しの範囲が空・鳴らす範囲の終わりの外・鳴らし始めまでに終わる、255 を越える回数なら `None`
    /// - 後: 長さ 0 はそれぞれの終わりまで。鳴らす範囲も繰り返す範囲も空でなく、繰り返す範囲は鳴らし始めより後に終わる @kani(xaudio2_regions_are_ordered)
    #[must_use]
    pub fn new(Frames(frames): Frames, Asked { begin, length, loop_begin, loop_length, loops }: Asked) -> Option<Region> {
        let end = if length == 0 { frames } else { begin.checked_add(length)? };
        if begin >= end || end > frames {
            return None;
        }
        let loops = u8::try_from(loops).ok()?;
        if loops == 0 {
            return (loop_begin == 0 && loop_length == 0).then_some(Region { play: (begin, end), looped: (begin, end), loops });
        }
        let loop_end = if loop_length == 0 { end } else { loop_begin.checked_add(loop_length)? };
        (loop_begin < loop_end && loop_end <= end && loop_end > begin).then_some(Region { play: (begin, end), looped: (loop_begin, loop_end), loops })
    }

    /// 範囲の順が [`Region::new`] の答えの通りか。
    const fn ordered(&self) -> bool {
        let ((begin, end), (first, turn)) = (self.play, self.looped);
        begin < end && first < turn && turn <= end && turn > begin
    }
}

/// 流れの中の、バッファの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// 後に続くバッファがある。
    #[save(1)]
    Middle,
    /// 流れの最後 (XAUDIO2_END_OF_STREAM)。
    #[save(2)]
    Last,
}

/// 待っているバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = Buffer::inside)]
pub struct Buffer {
    /// 標本の番地。
    #[save(1)]
    data: SampleData,
    /// 知らせに渡す値。
    #[save(2)]
    context: Context,
    /// 流れの中の位置。
    #[save(3)]
    place: Place,
    /// 範囲。
    #[save(4)]
    region: Region,
    /// 次に使う標本の番号。
    #[save(5)]
    at: u32,
    /// 鳴らし始めたか。
    #[save(6)]
    begun: bool,
}

impl Buffer {
    /// 鳴らす範囲の頭にいる、まだ鳴らし始めていないバッファ。
    #[must_use]
    pub const fn new(data: SampleData, context: Context, place: Place, region: Region) -> Buffer {
        Buffer { data, context, place, region, at: region.play.0, begun: false }
    }

    /// 次に使う標本が、鳴らす範囲か繰り返す範囲にあるか。
    fn inside(&self) -> bool {
        self.at >= self.region.play.0.min(self.region.looped.0) && self.at <= self.turn()
    }

    /// 今の範囲の終わり (繰り返しが残っていれば繰り返す範囲の終わり)。
    const fn turn(&self) -> u32 {
        if self.region.loops == 0 { self.region.play.1 } else { self.region.looped.1 }
    }

    /// 残る標本の数。
    ///
    /// # 契約
    /// - 後: 残りの繰り返しも合わせた数 (32 ビットの端で止まる)。終わりの無い繰り返しなら端 @kani(xaudio2_loops_add_up_to_the_rest)
    fn rest(&self) -> u32 {
        let (first, end) = self.region.looped;
        match self.region.loops {
            0 => self.region.play.1.saturating_sub(self.at),
            ENDLESS => u32::MAX,
            loops => {
                let turns = end.saturating_sub(first).saturating_mul(u32::from(loops.saturating_sub(1)));
                end.saturating_sub(self.at).saturating_add(turns).saturating_add(self.region.play.1.saturating_sub(first))
            }
        }
    }
}

/// 使う標本の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// バッファの標本の番地。
    pub data: SampleData,
    /// バッファの頭から、初めの標本までの数。
    pub first: Frames,
    /// 標本の数。
    pub frames: Frames,
}

/// 拍の中で次に起こること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// OnVoiceProcessingPassStart (足りない標本の数)。
    PassStart(Frames),
    /// OnVoiceProcessingPassEnd (この拍で声の出す標本の数)。
    PassEnd(Frames),
    /// OnStreamEnd。
    StreamEnd,
    /// OnBufferStart。
    BufferStart(Context),
    /// OnBufferEnd。
    BufferEnd(Context),
    /// OnLoopEnd。
    LoopEnd(Context),
    /// 標本を使う。
    Take(Span),
    /// この声の拍は終わった。
    Rest,
}

/// 鳴っている拍の途中。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(valid = |playing: &Playing| playing.left <= playing.need.0.saturating_add(Block::MOST))]
struct Playing {
    /// 進み。
    #[save(1)]
    pace: Pace,
    /// 要る標本の数。
    #[save(2)]
    need: Frames,
    /// まだ使っていない標本の数。
    #[save(3)]
    left: u32,
    /// OnStreamEnd を知らせる所か。
    #[save(4)]
    ends: bool,
}

/// 拍のどこにいるか。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
enum Stage {
    /// 拍の外。
    #[save(1)]
    Resting,
    /// 始めたばかり。
    #[save(2)]
    Due(#[save(1)] Pace),
    /// 標本を使っている。
    #[save(3)]
    Playing(#[save(1)] Playing),
}

/// 待ち行列に空きが無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// 足したバッファを使い始める時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    /// すぐ (鳴らすスレッドか、止めたエンジンで足したもの)。
    Now,
    /// [`SourceQueue::join`] の時 (他のスレッドが足したもの)。数には足した時から入る。
    Later,
}

/// 掃き出すバッファの選び方 (FlushSourceBuffers)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// 全て (止まっている声)。
    All,
    /// 鳴らし始めたバッファを残す (鳴らしている声)。
    Waiting,
}

/// ソース声の待ち行列。
#[derive(Clone, Debug, PartialEq, Save)]
#[save(valid = |queue: &SourceQueue| queue.joined <= queue.buffers.len() && queue.buffers.len() <= MOST_BUFFERS)]
pub struct SourceQueue {
    /// 待っているバッファ。
    #[save(1)]
    buffers: VecDeque<Buffer>,
    /// 使えるバッファの数。後ろの残りは [`SourceQueue::join`] を待っている。
    #[save(6)]
    joined: usize,
    /// 拍のどこにいるか。
    #[save(2)]
    stage: Stage,
    /// 再生の位置。
    #[save(3)]
    position: Position,
    /// 流れの初めから使った標本の数。
    #[save(4)]
    used: u64,
    /// GetState の見せる、拍の終わりに写した標本の数。
    #[save(5)]
    played: u64,
    /// 標本を使う単位 (ADPCM のブロックの標本の数、他は 1)。
    #[save(7, absent = 1)]
    grain: u32,
    /// 使った (復号した) が、まだ出していない標本の数。
    #[save(8, absent = 0)]
    held: u32,
}

impl Default for SourceQueue {
    fn default() -> SourceQueue {
        SourceQueue::new()
    }
}

impl SourceQueue {
    /// 空の待ち行列。
    #[must_use]
    pub const fn new() -> SourceQueue {
        SourceQueue { buffers: VecDeque::new(), joined: 0, stage: Stage::Resting, position: Position::START, used: 0, played: 0, grain: 1, held: 0 }
    }

    /// 使えるバッファ。
    fn usable(&mut self) -> impl DoubleEndedIterator<Item = &mut Buffer> {
        self.buffers.iter_mut().take(self.joined)
    }

    /// 待っているバッファの数 (鳴っているバッファも、まだ使えないバッファも合わせて、多くて 64)。
    #[must_use]
    pub fn queued(&self) -> u32 {
        self.buffers.iter().fold(0, |count, _| count.saturating_add(1))
    }

    /// 先頭のバッファの値 (GetState の pCurrentBufferContext)。空なら 0。
    #[must_use]
    pub fn current(&self) -> Context {
        self.buffers.front().map(|buffer| buffer.context).absent(Absent::Empty, Context(0))
    }

    /// GetState の SamplesPlayed: 終わった拍までに使った、流れの初めからの標本の数。
    #[must_use]
    pub const fn played(&self) -> u64 {
        self.played
    }

    /// 次の拍を始める位置。
    #[must_use]
    pub(crate) const fn position(&self) -> Position {
        self.position
    }

    /// バッファを足す (SubmitSourceBuffer)。すぐ使うものは使えるバッファの後ろに、他は列の終わりに並ぶ。
    ///
    /// # Errors
    /// 既に 64 個 (XAUDIO2_MAX_QUEUED_BUFFERS) なら足さずに [`Full`]。
    ///
    /// # 契約
    /// - 後: 64 個を越えない @test(the_sixty_fifth_buffer_is_refused)
    pub fn submit(&mut self, buffer: Buffer, joining: Joining) -> Result<(), Full> {
        if self.buffers.len() >= MOST_BUFFERS {
            return Err(Full);
        }
        match joining {
            Joining::Now => {
                self.buffers.insert(self.joined, buffer);
                self.joined = self.joined.saturating_add(1);
            }
            Joining::Later => self.buffers.push_back(buffer),
        }
        Ok(())
    }

    /// まだ使えないバッファのうち、先に足した一つを使えるようにする。
    pub fn join(&mut self) {
        self.joined = self.joined.saturating_add(1).min(self.buffers.len());
    }

    /// 鳴らし始めた先頭のバッファの、残りの繰り返しをやめる (ExitLoop)。
    pub(crate) fn exit_loop(&mut self) {
        if let Some(buffer) = self.usable().next()
            && buffer.begun
        {
            buffer.region.loops = 0;
        }
    }

    /// 使ったが出していない標本の数。
    #[must_use]
    pub const fn held(&self) -> u32 {
        self.held
    }

    /// バッファも残りの標本も無く、位置が初めにあるか (受け手が無ければ、拍を行っても何も変わらない)。
    #[must_use]
    pub fn starved(&self) -> bool {
        self.buffers.is_empty() && self.held == 0 && self.position == Position::START
    }

    /// 使えるバッファの最後のものを、流れの最後にする (Discontinuity)。
    pub(crate) fn mark(&mut self) {
        if let Some(buffer) = self.usable().next_back() {
            buffer.place = Place::Last;
        }
    }

    /// 掃き出すバッファを一つ外して、その値を返す (FlushSourceBuffers)。
    ///
    /// # 契約
    /// - 拒む: 外すバッファが無ければ `None`
    #[flux_rs::spec(fn(&mut Self, Flush) -> Option<Context>)]
    pub fn dropped(&mut self, flush: Flush) -> Option<Context> {
        let kept = flush == Flush::Waiting && self.buffers.front().is_some_and(|buffer| buffer.begun);
        let at = usize::from(kept);
        if at >= self.joined {
            return None;
        }
        self.joined = self.joined.saturating_sub(1);
        self.buffers.remove(at).map(|buffer| buffer.context)
    }

    /// 鳴らしている声の拍を、進み `pace` で始める。標本は `grain` 個ずつ使う。
    pub const fn begin(&mut self, pace: Pace, grain: u32) {
        self.grain = grain;
        self.stage = Stage::Due(pace);
    }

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
    fn open(&mut self, pace: Pace) -> Event {
        let need = pace.need(self.position);
        let want = self.want(need);
        self.stage = Stage::Playing(Playing { pace, need, left: want, ends: false });
        let ready = self.buffers.iter().take(self.joined).map(Buffer::rest).fold(0, u32::saturating_add);
        Event::PassStart(Frames(want.saturating_sub(ready)))
    }

    /// `need` 標本を出すのに、残りの他に使う標本の数 (単位の区切りに切り上げる)。
    fn want(&self, need: Frames) -> u32 {
        let missing = need.0.saturating_sub(self.held);
        missing.checked_next_multiple_of(self.grain).absent(Absent::OutOfRange, missing)
    }

    /// 鳴っている拍を一歩進める。
    fn play(&mut self, mut playing: Playing) -> Event {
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
    fn close(&mut self, playing: Playing) -> Event {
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

#[cfg(test)]
mod tests;
