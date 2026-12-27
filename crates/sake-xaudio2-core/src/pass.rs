//! 一回の拍の進み。
//!
//! 順は、エンジンの OnProcessingPassStart (登録した順)、頼まれた変更 (掃き出したバッファの終わりを含む)、新しい順のソース声の番、
//! 混ぜる声の番、OnProcessingPassEnd (登録した順) (guest/xaudiocb.golden)。知らせの中の操作が同じ拍に効くのは、まだ始まっていない声だけ。
//! [`Engine::step`] は呼ぶ側のすること ([`Step`]) に当たるまで進み、呼ぶ側はそれを行ってからもう一度呼ぶ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::adpcm::Unmeasured;
use crate::engine::Engine;
use crate::mix::{Fault, Mixing, Piece};
use crate::rack::Job;
use crate::pace::Pace;
use crate::queue::Event;
use crate::units::{Context, SampleData};
use crate::voice::{Course, Listener, Send, Voice, VoiceId};

/// 知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// IXAudio2EngineCallback::OnProcessingPassStart。
    PassOpens,
    /// IXAudio2EngineCallback::OnProcessingPassEnd。
    PassCloses,
    /// OnVoiceProcessingPassStart (足りないバイトの数)。
    VoiceOpens(u32),
    /// OnVoiceProcessingPassEnd。
    VoiceCloses,
    /// OnStreamEnd。
    StreamEnd,
    /// OnBufferStart。
    BufferStart(Context),
    /// OnBufferEnd。
    BufferEnd(Context),
    /// OnLoopEnd。
    LoopEnd(Context),
}

impl Notice {
    /// 受け手の関数の表の欄。
    #[must_use]
    pub const fn slot(self) -> u32 {
        match self {
            Notice::PassOpens | Notice::VoiceOpens(_) => 0,
            Notice::PassCloses | Notice::VoiceCloses => 1,
            Notice::StreamEnd => 2,
            Notice::BufferStart(_) => 3,
            Notice::BufferEnd(_) => 4,
            Notice::LoopEnd(_) => 5,
        }
    }

    /// 手続きに渡す、受け手の後の引数。
    #[must_use]
    pub const fn value(self) -> Option<u32> {
        match self {
            Notice::VoiceOpens(bytes) => Some(bytes),
            Notice::BufferStart(context) | Notice::BufferEnd(context) | Notice::LoopEnd(context) => Some(context.0),
            Notice::PassOpens | Notice::PassCloses | Notice::VoiceCloses | Notice::StreamEnd => None,
        }
    }
}

/// 受け手への一つの知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tell {
    /// 受け手。
    pub listener: Listener,
    /// 知らせ。
    pub notice: Notice,
}

/// 呼ぶ側のすること。
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// 受け手の手続きを呼ぶ。
    Tell(Tell),
    /// ゲストのバイトを読んで、[`Engine::took`] に渡す。
    Read {
        /// 読む声。
        voice: VoiceId,
        /// 読み始める番地。
        at: SampleData,
        /// 読むバイトの数。
        bytes: u32,
    },
    /// 効果に音を通して、結果を [`Engine::processed`] に渡す。
    Effect(Job),
    /// この拍で使った標本を鳴らす。
    Play(Vec<Piece>),
    /// 拍は終わった。
    Rest,
}

/// 声の番の一歩。
enum Turn {
    /// 呼ぶ側のすることがある。
    Step(Step),
    /// 受け手の無い知らせだった。
    Silent,
    /// 番は終わった。
    Over,
}

/// 拍のどこまで進んだか。
#[derive(Clone, Debug, PartialEq, Save)]
enum Stage {
    /// 拍の始めを、この番号の受け手から知らせる。
    #[save(1)]
    Opening(#[save(1)] usize),
    /// 頼まれた変更を、残りのこの数だけ行う。行う間に頼まれたものは次の拍へ残す。
    #[save(2)]
    Orders(#[save(1)] usize),
    /// 声を後ろ (新しい声) から進める。
    #[save(3)]
    Voices {
        /// 残りの声 (作った順)。
        #[save(1)]
        rest: Vec<VoiceId>,
        /// 進めている声。
        #[save(2)]
        now: Option<VoiceId>,
    },
    /// 拍の終わりを、この番号の受け手から知らせる。
    #[save(4)]
    Closing(#[save(1)] usize),
    /// 使った標本の音を作る。
    #[save(5)]
    Mixing(#[save(1)] Box<Mixing>),
}

/// 行っている拍。知らせの受け手は拍の始めに写す。
#[derive(Clone, Debug, PartialEq, Save)]
pub(crate) struct Pass {
    /// エンジンの知らせの受け手。
    #[save(1)]
    listeners: Vec<Listener>,
    /// どこまで進んだか。
    #[save(2)]
    stage: Stage,
}

impl Pass {
    /// 始まる拍。
    pub(crate) const fn new(listeners: Vec<Listener>) -> Pass {
        Pass { listeners, stage: Stage::Opening(0) }
    }
}

impl Engine {
    /// 拍を、呼ぶ側のすることがあるまで進める。拍の外では [`Step::Rest`]。
    ///
    /// # Errors
    /// 鳴らし方の分からない音を混ぜる所まで来たら [`Fault`]。
    pub fn step(&mut self) -> Result<Step, Fault> {
        loop {
            let Some(Pass { listeners, stage }) = self.pass.take() else { return Ok(Step::Rest) };
            let (stage, step) = match stage {
                Stage::Opening(at) => self.open(&listeners, at),
                Stage::Orders(left) => self.carry_out(left),
                Stage::Voices { rest, now } => self.run_voices(rest, now)?,
                Stage::Mixing(mixing) => self.run_mixing(*mixing)?,
                Stage::Closing(at) => {
                    let Some(listener) = listeners.get(at).copied() else { return Ok(Step::Rest) };
                    (Stage::Closing(at.saturating_add(1)), Some(Step::Tell(Tell { listener, notice: Notice::PassCloses })))
                }
            };
            self.pass = Some(Pass { listeners, stage });
            if let Some(step) = step {
                return Ok(step);
            }
        }
    }

    /// 使った標本の音を、効果に通す頼みがあるまで作る。
    fn run_mixing(&mut self, mut mixing: Mixing) -> Result<(Stage, Option<Step>), Fault> {
        if let Some(job) = self.mix(&mut mixing)? {
            return Ok((Stage::Mixing(Box::new(mixing)), Some(Step::Effect(job))));
        }
        let pieces = mixing.pieces();
        Ok((Stage::Closing(0), (!pieces.is_empty()).then_some(Step::Play(pieces))))
    }

    /// [`Step::Effect`] の結果を受ける。`silent` は出力の旗が XAPO_BUFFER_SILENT か。
    pub fn processed(&mut self, samples: Vec<f32>, silent: bool) {
        if let Some(Pass { stage: Stage::Mixing(mixing), .. }) = &mut self.pass {
            mixing.processed(samples, silent);
        }
    }

    /// 拍の始めを、`at` 番の受け手から知らせる。
    fn open(&self, listeners: &[Listener], at: usize) -> (Stage, Option<Step>) {
        match listeners.get(at).copied() {
            Some(listener) => (Stage::Opening(at.saturating_add(1)), Some(Step::Tell(Tell { listener, notice: Notice::PassOpens }))),
            None => (Stage::Orders(self.orders.len()), None),
        }
    }

    /// 頼まれた変更を、残りの `left` 個のうち一つ行う。
    fn carry_out(&mut self, left: usize) -> (Stage, Option<Step>) {
        if left == 0 {
            return (Stage::Voices { rest: self.made.clone(), now: None }, None);
        }
        if let Some(tell) = self.order() {
            return (Stage::Orders(left), Some(Step::Tell(tell)));
        }
        // 知らせの中で声が片付けば、列は数えた数より短い。
        (Stage::Orders(if self.orders.is_empty() { 0 } else { left.saturating_sub(1) }), None)
    }

    /// 声の番を一つ進める。全ての声が済めば、使った標本の音を作る。
    fn run_voices(&mut self, mut rest: Vec<VoiceId>, now: Option<VoiceId>) -> Result<(Stage, Option<Step>), Fault> {
        if let Some(voice) = now {
            let (now, step) = match self.turn(voice) {
                Turn::Step(step) => (Some(voice), Some(step)),
                Turn::Silent => (Some(voice), None),
                Turn::Over => (None, None),
            };
            return Ok((Stage::Voices { rest, now }, step));
        }
        if let Some(voice) = rest.pop() {
            self.enter(voice);
            return Ok((Stage::Voices { rest, now: Some(voice) }, None));
        }
        Ok((Stage::Mixing(Box::new(self.mixing()?)), None))
    }

    /// 列の先頭の変更を行う。掃き出しは、知らせを返す間は列に残る。
    fn order(&mut self) -> Option<Tell> {
        let order = self.orders.front().cloned()?;
        let tell = self.act(order.voice, &order.change);
        if tell.is_none() {
            self.orders.pop_front();
        }
        tell
    }

    /// ソース声の番を始める: 待っていた比を使い始め、鳴っていれば、待ち行列の拍を始める。
    fn enter(&mut self, voice: VoiceId) {
        let quantum = self.quantum;
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if let Some(source) = found.source_mut() {
            source.pass_ratio();
        }
        if found.source().is_some_and(|source| !source.running()) {
            return;
        }
        let target = found.sends().first().map(Send::to);
        let out = target.and_then(|target| self.voices.get(&target)).map(Voice::rate);
        let source = self.voices.get_mut(&voice).and_then(|found| found.source_mut());
        if let (Some(source), Some(out)) = (source, out) {
            let pace = Pace::new(source.format.rate(), source.ratio, out, quantum.frames(out), source.format.walk());
            source.course = Some(Course { pace, from: source.queue.position() });
            source.queue.begin(pace, source.format.grain());
        }
    }

    /// 声の番を一歩進める。
    fn turn(&mut self, voice: VoiceId) -> Turn {
        let source = self.voices.get_mut(&voice).and_then(|found| found.source_mut());
        let (event, listener, format) = match source {
            Some(source) => {
                let event = source.queue.advance();
                if let Event::PassEnd(served) = event {
                    self.loud |= source.serve(served);
                }
                (event, source.listener, Some(source.format))
            }
            None => (Event::Rest, None, None),
        };
        let bytes = |frames| format.map(|format| format.bytes(frames)).absent(Absent::Unset, 0);
        let notice = match event {
            Event::Rest => {
                // 混ぜる声の番は、全てのソース声の後で終える ([`Engine::mix`])。
                if let Some(found) = self.voices.get_mut(&voice)
                    && found.source().is_some()
                {
                    found.finish_turn();
                }
                return Turn::Over;
            }
            Event::Take(span) => {
                let at = SampleData(span.data.0.wrapping_add(bytes(span.first)));
                return Turn::Step(Step::Read { voice, at, bytes: bytes(span.frames) });
            }
            Event::PassStart(missing) => Notice::VoiceOpens(bytes(missing)),
            Event::PassEnd(_) => Notice::VoiceCloses,
            Event::StreamEnd => Notice::StreamEnd,
            Event::BufferStart(context) => Notice::BufferStart(context),
            Event::BufferEnd(context) => Notice::BufferEnd(context),
            Event::LoopEnd(context) => Notice::LoopEnd(context),
        };
        listener.map(|listener| Turn::Step(Step::Tell(Tell { listener, notice }))).absent(Absent::Omitted, Turn::Silent)
    }

    /// [`Step::Read`] で読んだバイトを、拍の終わりまで持つ。
    ///
    /// # Errors
    /// ADPCM のブロックの係数の番号が分からなければ [`Unmeasured`]。
    pub fn took(&mut self, voice: VoiceId, bytes: &[u8]) -> Result<(), Unmeasured> {
        let Some(source) = self.voices.get_mut(&voice).and_then(|found| found.source_mut()) else { return Ok(()) };
        let sample = source.format.sample();
        let decoded = source.format.decoded(bytes)?;
        let unpacked = decoded.as_deref().absent(Absent::Declined, bytes);
        self.loud |= !sample.silent(unpacked);
        source.taken.extend(sample.values(unpacked));
        Ok(())
    }
}
