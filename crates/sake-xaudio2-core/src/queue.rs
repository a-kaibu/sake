//! ソース声の待ち行列と、一回の拍で起こることの順。
//!
//! 知らせる関数はゲストの手続きなので、拍は一つの出来事ごとに止まり、手続きから戻ったら続きへ進む ([`SourceQueue::next`])。手続きの中で
//! 足したバッファは同じ拍で使われ、他のスレッドの足したバッファは次の拍から使われ (guest/xaudiocross.golden)、止める・掃き出す・流れを終える頼みは次の拍から効く (guest/xaudiocb.golden と
//! guest/xaudioend.golden)。使う標本は [`Event::Take`] の範囲で返し、読むのは呼ぶ側。

mod playback;
mod buffer;
pub use self::buffer::{Region, Asked, Place, Buffer};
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
}

#[cfg(test)]
mod tests;
