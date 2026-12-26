//! エンジンの性質: でたらめな順の頼みと拍を、小さな模型と一歩ずつ突き合わせる。

#[cfg(test)]
mod engine {
    use proptest::prelude::*;
    use sake_save::{read, write};
    use sake_xaudio2_core::engine::{Caller, Census, Change, Engine, Idle, Idling, OperationSet, Sender, SendsError, Target, Time};
    use sake_xaudio2_core::format::{Format, Verdict, Wave};
    use sake_xaudio2_core::levels::Matrix;
    use sake_xaudio2_core::pass::{Notice, Step, Tell};
    use sake_xaudio2_core::quantum::Quantum;
    use sake_xaudio2_core::queue::{Asked, Buffer, Place, Region, SourceQueue};
    use sake_xaudio2_core::units::{Channels, Context, Frames, Rate, Ratio, SampleData};
    use sake_xaudio2_core::voice::{Kind, Listener, Send, SendFiltering, Source, Voice, VoiceId};
    use std::collections::{BTreeMap, VecDeque};
    use std::num::NonZeroU32;

    /// 一回の拍の長さ (ナノ秒) と標本の数。
    const PASS: u64 = 10_000_000;
    const NEED: u32 = 480;
    /// 音量が変わり終える標本の数 (1 ミリ秒)。
    const SETTLED: usize = 48;
    /// 主の声。
    const MASTER: u32 = 0;
    /// 終わらない繰り返し。
    const ENDLESS: u32 = 255;
    /// 声の知らせの受け手の番号に足す数。
    const VOICES: u32 = 1000;

    /// 一つの頼み。声は、今ある声の番号で選ぶ。
    #[derive(Clone, Debug)]
    enum Action {
        MakeSource { targets: Vec<usize>, silent: bool },
        MakeSubmix { stage: u32, targets: Vec<usize> },
        Destroy(usize),
        Sends(usize, Vec<usize>),
        Submit { voice: usize, frames: u32, loops: u32, last: bool, value: f32 },
        Flush(usize),
        Mark(usize),
        Plain(usize, Simple, Option<NonZeroU32>),
        Volume(usize, f32, Option<NonZeroU32>),
        Level(usize, f32, Option<NonZeroU32>),
        Matrix(usize, usize, f32, Option<NonZeroU32>),
        Commit(Option<NonZeroU32>),
        Halt,
        Resume,
        Register(u32),
        Unregister(u32),
        Poke,
    }

    /// 組に溜められる、引数の無い頼み。
    #[derive(Clone, Copy, Debug)]
    enum Simple {
        Start,
        Stop,
        Exit,
    }

    /// 台本の一行。
    #[derive(Clone, Debug)]
    enum Line {
        /// 拍の間に、他のスレッドが頼む。
        Main(Action),
        /// 次に来た知らせの中で頼む。
        Inside(Action),
        /// 時を進めて、一回拍を回すか眠る。
        Pass(u64),
    }

    fn set() -> impl Strategy<Value = Option<NonZeroU32>> {
        prop_oneof![3 => Just(None), 2 => (1..3u32).prop_map(NonZeroU32::new)]
    }

    fn gain() -> impl Strategy<Value = f32> {
        prop::sample::select(vec![0.0, 0.25, 0.5, 1.0, 1.5, 2.0])
    }

    fn action() -> impl Strategy<Value = Action> {
        let voice = || 0..8usize;
        let targets = || prop::collection::vec(0..8usize, 0..3);
        prop_oneof![
            2 => (targets(), any::<bool>()).prop_map(|(targets, silent)| Action::MakeSource { targets, silent }),
            1 => (0..3u32, targets()).prop_map(|(stage, targets)| Action::MakeSubmix { stage, targets }),
            1 => voice().prop_map(Action::Destroy),
            1 => (voice(), targets()).prop_map(|(voice, targets)| Action::Sends(voice, targets)),
            6 => (voice(), prop_oneof![1..1500u32, Just(NEED)], prop_oneof![5 => Just(0), 2 => 1..4u32, 1 => Just(ENDLESS)], any::<bool>(), -1.0f32..1.0)
                .prop_map(|(voice, frames, loops, last, value)| Action::Submit { voice, frames, loops, last, value }),
            1 => voice().prop_map(Action::Flush),
            1 => voice().prop_map(Action::Mark),
            5 => (voice(), prop::sample::select(vec![Simple::Start, Simple::Start, Simple::Start, Simple::Stop, Simple::Exit]), set()).prop_map(|(voice, what, set)| Action::Plain(voice, what, set)),
            2 => (voice(), gain(), set()).prop_map(|(voice, value, set)| Action::Volume(voice, value, set)),
            1 => (voice(), gain(), set()).prop_map(|(voice, value, set)| Action::Level(voice, value, set)),
            1 => (voice(), voice(), gain(), set()).prop_map(|(voice, to, value, set)| Action::Matrix(voice, to, value, set)),
            2 => set().prop_map(Action::Commit),
            1 => prop_oneof![Just(Action::Halt), Just(Action::Resume), Just(Action::Resume), Just(Action::Poke)],
            2 => (prop::bool::weighted(0.7), 0..3u32).prop_map(|(joins, who)| if joins { Action::Register(who) } else { Action::Unregister(who) }),
        ]
    }

    fn script() -> impl Strategy<Value = Vec<Line>> {
        let wait = prop_oneof![4 => Just(0), 1 => 1..45_000_000u64];
        let line = prop_oneof![4 => action().prop_map(Line::Main), 1 => action().prop_map(Line::Inside), 3 => wait.prop_map(Line::Pass)].prop_map(|line| vec![line]);
        let lines = prop::collection::vec(prop_oneof![12 => line, 1 => idiom()], 0..60).prop_map(|lines| lines.concat());
        (any::<bool>(), lines).prop_map(|(furnished, lines)| if furnished { furnished_first().into_iter().chain(lines).collect() } else { lines })
    }

    /// でたらめに並べるだけでは出にくい、続けて効く頼みの組。
    fn idiom() -> impl Strategy<Value = Vec<Line>> {
        let voice = || 0..8usize;
        prop_oneof![
            // 頼んだ行列が効く前に、送り先を替える。
            (voice(), voice(), gain()).prop_map(|(voice, to, value)| vec![Line::Main(Action::Matrix(voice, to, value, None)), Line::Main(Action::Sends(voice, vec![to]))]),
            // 聞こえない間に頼んだチャンネルの音量も、聞こえるようになれば効いている。
            (voice(), gain(), gain()).prop_map(|(voice, level, volume)| vec![Line::Main(Action::Volume(voice, 0.0, None)), Line::Main(Action::Level(voice, level, None)), Line::Main(Action::Volume(voice, volume, None))]),
            // 掃き出しの知らせの中で頼む。
            (voice(), action()).prop_map(|(voice, action)| vec![Line::Main(Action::Submit { voice, frames: NEED, loops: 0, last: false, value: 1.0 }), Line::Main(Action::Flush(voice)), Line::Inside(action), Line::Pass(0)]),
        ]
    }

    /// 二段の混ぜる声を通って主の声へ届くソース声を、鳴らし始めるまでの台本。
    fn furnished_first() -> Vec<Line> {
        [
            Action::MakeSubmix { stage: 1, targets: Vec::new() },
            Action::MakeSubmix { stage: 0, targets: vec![1] },
            Action::MakeSource { targets: vec![2], silent: false },
            Action::Submit { voice: 3, frames: NEED, loops: ENDLESS, last: false, value: 0.5 },
            Action::Plain(3, Simple::Start, None),
        ].map(Line::Main).into()
    }

    /// 模型の、声への変更。
    #[derive(Clone, Copy, Debug)]
    enum Op {
        Start,
        Stop,
        Exit,
        Flush,
        Mark,
        Join,
        Gain(u32, f32),
        Nothing,
    }

    /// 模型の、待っているバッファ。
    #[derive(Clone, Copy, Debug)]
    struct Waiting {
        context: u32,
        frames: u32,
        loops: u32,
        at: u32,
        begun: bool,
        last: bool,
        value: f32,
    }

    impl Waiting {
        /// まだ使っていない標本の数。
        fn rest(&self) -> u32 {
            if self.loops == ENDLESS { u32::MAX } else { self.frames.saturating_sub(self.at).saturating_add(self.frames.saturating_mul(self.loops)) }
        }
    }

    /// 模型のソース声。
    #[derive(Clone, Debug, Default)]
    struct Sounding {
        silent: bool,
        running: bool,
        queue: Vec<Waiting>,
        /// 先頭から数えて、使えるバッファの数。
        joined: usize,
    }

    /// 模型の送り。
    #[derive(Clone, Copy, Debug)]
    struct Link {
        to: u32,
        matrix: f32,
        waiting: Option<f32>,
        used: f32,
    }

    /// 模型の声。
    #[derive(Clone, Debug)]
    struct Modeled {
        source: Option<Sounding>,
        /// 混ぜる声の段。
        stage: Option<u32>,
        links: Vec<Link>,
        volume: f32,
        level: f32,
    }

    impl Modeled {
        /// 番を終える: 後から届いた音量を使い始める。
        fn settle(&mut self) {
            for link in &mut self.links {
                link.used = link.waiting.take().unwrap_or(link.used);
            }
        }
    }

    /// 模型のエンジンと、突き合わせる本物。
    struct Pair {
        engine: Engine,
        now: Time,
        voices: BTreeMap<u32, Modeled>,
        made: Vec<u32>,
        orders: VecDeque<(u32, Op)>,
        deferred: Vec<(NonZeroU32, u32, Op)>,
        listeners: Vec<u32>,
        halted: bool,
        asleep: bool,
        /// 知らせの中で頼むこと。
        inside: VecDeque<Action>,
        /// バッファの標本の値 (文脈の番号の順)。
        values: Vec<f32>,
        passes: u64,
    }

    /// 単精度 1 チャンネル 48000 Hz。
    fn mono() -> Option<Format> {
        let wave = Wave { tag: 3, channels: 1, rate: 48_000, average: 192_000, align: 4, bits: 32, extra: 0, wide: None, adpcm: None };
        match wave.verdict() {
            Verdict::Accepted(format) => Some(format),
            Verdict::Refused | Verdict::Compressed(_) => None,
        }
    }

    fn one() -> Option<Channels> {
        Channels::new(1)
    }

    /// 進められないときの失敗。
    fn lost(what: &str) -> TestCaseError {
        TestCaseError::fail(what.to_owned())
    }

    impl Pair {
        fn new() -> Option<Pair> {
            let mut engine = Engine::new(Quantum::Hundredth, Idling::Stops);
            engine.add(VoiceId(MASTER), Voice::new(0, one()?, Rate::DEFAULT, Vec::new(), Kind::Master), Time(0));
            let master = Modeled { source: None, stage: None, links: Vec::new(), volume: 1.0, level: 1.0 };
            Some(Pair { engine, now: Time(0), voices: BTreeMap::from([(MASTER, master)]), made: vec![MASTER], orders: VecDeque::new(), deferred: Vec::new(), listeners: Vec::new(), halted: false, asleep: false, inside: VecDeque::new(), values: Vec::new(), passes: 0 })
        }

        /// 今ある声の、`at` 番目 (一周して数える)。
        fn pick(&self, at: usize) -> u32 {
            at.checked_rem(self.made.len()).and_then(|at| self.made.get(at)).copied().unwrap_or(MASTER)
        }

        fn sounding(&mut self, voice: u32) -> Option<&mut Sounding> {
            self.voices.get_mut(&voice)?.source.as_mut()
        }

        /// 送り先 `targets` (空なら既定) を頼み、模型の答えと比べる。7 番目の送り先は無い声。
        fn sends(&self, stage: Option<u32>, targets: &[usize]) -> Result<Option<(Vec<Send>, Vec<u32>)>, TestCaseError> {
            let Some(channels) = one() else { return Err(lost("1 チャンネル")) };
            let asked: Vec<u32> = targets.iter().map(|at| if *at == 7 { u32::MAX } else { self.pick(*at) }).collect();
            let sender = Sender { stage, channels, speakers: sake_xaudio2_core::format::Speakers::Usual, fixed: None };
            let list: Vec<Target> = asked.iter().map(|to| Target { to: VoiceId(*to), filtering: SendFiltering::Without }).collect();
            let answer = self.engine.sends(sender, if asked.is_empty() { None } else { Some(&list) });
            // 断る理由は、初めに合わない送り先のもの。
            let wrong = asked.iter().enumerate().find_map(|(at, to)| {
                let Some(target) = self.voices.get(to) else { return Some(SendsError::NotVoice) };
                let climbs = target.source.is_none() && (*to == MASTER || stage.is_none_or(|from| target.stage.is_some_and(|to| from < to)));
                let twice = asked.iter().take(at).any(|other| other == to);
                (!climbs || twice).then_some(SendsError::Refused)
            });
            prop_assert_eq!(answer.as_ref().err().copied(), wrong);
            prop_assert_eq!(self.engine.sends(sender, Some(&[])).err(), Some(SendsError::Refused));
            Ok(answer.ok().map(|sends| (sends, if asked.is_empty() { vec![MASTER] } else { asked })))
        }

        /// `from` から `to` への、今の音量。
        fn gain(&self, from: u32, to: u32) -> Option<f32> {
            let (sender, target) = (self.voices.get(&from)?, self.voices.get(&to)?);
            let own = if sender.source.is_some() { sender.volume } else { 1.0 };
            let link = sender.links.iter().find(|link| link.to == to)?;
            Some(sender.level * own * link.matrix * target.volume)
        }

        fn link(&mut self, voice: u32, targets: &[u32]) {
            let links: Vec<Link> = targets.iter().map(|to| Link { to: *to, matrix: 1.0, waiting: None, used: 0.0 }).collect();
            if let Some(found) = self.voices.get_mut(&voice) {
                found.links = links;
            }
            for to in targets {
                let gain = self.gain(voice, *to);
                self.waiting(voice, *to, gain);
            }
        }

        fn waiting(&mut self, voice: u32, to: u32, gain: Option<f32>) {
            if let Some(link) = self.voices.get_mut(&voice).and_then(|found| found.links.iter_mut().find(|link| link.to == to)) {
                link.waiting = gain;
            }
        }

        fn make(&mut self, source: Option<Sounding>, stage: Option<u32>, targets: &[usize]) -> Result<(), TestCaseError> {
            let Some((sends, to)) = self.sends(stage, targets)? else { return Ok(()) };
            let (Some(format), Some(channels)) = (mono(), one()) else { return Err(lost("形式")) };
            let id = self.made.iter().max().copied().unwrap_or(MASTER).saturating_add(1);
            let kind = match (&source, stage) {
                (Some(source), _) => Kind::Source(Box::new(Source::new(format, Ratio::ONE, (!source.silent).then_some(Listener(id.saturating_add(VOICES)))))),
                (None, stage) => Kind::Submix { stage: stage.unwrap_or(0) },
            };
            self.engine.add(VoiceId(id), Voice::new(0, channels, Rate::DEFAULT, sends, kind), self.now);
            self.voices.insert(id, Modeled { source, stage, links: Vec::new(), volume: 1.0, level: 1.0 });
            self.made.push(id);
            self.link(id, &to);
            Ok(())
        }

        /// 模型の変更 `op` を行う。掃き出しは一つずつで、外したバッファの番号を返す (`None` になるまで続ける)。
        fn act(&mut self, voice: u32, op: Op) -> Option<u32> {
            if let Op::Gain(to, gain) = op {
                self.waiting(voice, to, Some(gain));
            }
            let source = self.sounding(voice)?;
            match op {
                Op::Start => source.running = true,
                Op::Stop => source.running = false,
                Op::Join => source.joined = source.joined.saturating_add(1).min(source.queue.len()),
                Op::Exit => {
                    if let Some(front) = source.queue.first_mut().filter(|front| front.begun) {
                        front.loops = 0;
                    }
                }
                Op::Mark => {
                    if let Some(back) = source.queue.iter_mut().take(source.joined).next_back() {
                        back.last = true;
                    }
                }
                Op::Flush => {
                    let kept = usize::from(source.running && source.queue.first().is_some_and(|front| front.begun)).min(source.joined);
                    if kept < source.joined {
                        source.joined = source.joined.saturating_sub(1);
                        return Some(source.queue.remove(kept).context);
                    }
                }
                Op::Gain(..) | Op::Nothing => {}
            }
            None
        }

        /// 声 `voice` の、次に届くはずの掃き出しの知らせ。無ければ `None`。
        fn told_by(&mut self, voice: u32, op: Op) -> Option<Tell> {
            while let Some(context) = self.act(voice, op) {
                if self.sounding(voice).is_some_and(|source| !source.silent) {
                    return Some(Tell { listener: Listener(voice.saturating_add(VOICES)), notice: Notice::BufferEnd(Context(context)) });
                }
            }
            None
        }

        /// 頼み `op` を模型で受ける。`waits` は、鳴らすスレッドの頼みでも次の拍まで待つか。すぐの知らせを返す。
        fn ask(&mut self, voice: u32, op: Op, set: Option<NonZeroU32>, caller: Caller, waits: bool) -> Vec<Tell> {
            if let Some(set) = set {
                self.deferred.push((set, voice, op));
            } else if self.halted || (caller == Caller::Sound && !waits) {
                return std::iter::from_fn(|| self.told_by(voice, op)).collect();
            } else {
                self.orders.push_back((voice, op));
            }
            Vec::new()
        }

        /// 本物に変更を頼み、すぐの知らせまで模型と比べる。
        fn change(&mut self, voice: u32, change: Change, op: Op, set: Option<NonZeroU32>, caller: Caller) -> Result<(), TestCaseError> {
            let waits = !matches!(op, Op::Exit);
            let expected = self.ask(voice, op, set, caller, waits);
            let mut told: Vec<Tell> = self.engine.change(VoiceId(voice), set.map(OperationSet), change, caller, self.now).into_iter().collect();
            while !told.is_empty() && let Some(tell) = self.engine.flush(VoiceId(voice)) {
                told.push(tell);
            }
            prop_assert_eq!(told, expected);
            Ok(())
        }

        /// 送り `links` の音量を作り直して頼む (模型)。
        fn renew(&mut self, links: Vec<(u32, u32)>, set: Option<NonZeroU32>, caller: Caller, waits: bool) {
            for (from, to) in links {
                if let Some(gain) = self.gain(from, to) {
                    self.ask(from, Op::Gain(to, gain), set, caller, waits);
                }
            }
        }

        fn outward(&self, voice: u32) -> Vec<(u32, u32)> {
            self.voices.get(&voice).into_iter().flat_map(|found| found.links.iter().map(|link| (voice, link.to))).collect()
        }

        fn inward(&self, voice: u32) -> Vec<(u32, u32)> {
            self.made.iter().flat_map(|from| self.outward(*from)).filter(|(_, to)| *to == voice).collect()
        }

        fn quiet(&self) -> bool {
            self.listeners.is_empty() && self.orders.is_empty() && self.voices.values().filter_map(|voice| voice.source.as_ref()).all(|source| !source.running || (source.silent && source.queue.is_empty()))
        }

        fn submit(&mut self, voice: u32, (frames, loops): (u32, u32), last: bool, value: f32, caller: Caller) -> Result<(), TestCaseError> {
            let halted = self.halted;
            let Ok(context) = u32::try_from(self.values.len()) else { return Err(lost("番号")) };
            let Some(source) = self.sounding(voice) else { return Ok(()) };
            let buffer = Waiting { context, frames, loops, at: 0, begun: false, last, value };
            let Some(region) = Region::new(Frames(frames), Asked { loops, ..Asked::default() }) else { return Err(lost("範囲")) };
            let place = if last { Place::Last } else { Place::Middle };
            let room = source.queue.len() < 64;
            let now = caller == Caller::Sound || halted;
            if room {
                if now {
                    source.queue.insert(source.joined, buffer);
                    source.joined = source.joined.saturating_add(1);
                } else {
                    source.queue.push(buffer);
                    self.orders.push_back((voice, Op::Join));
                }
            }
            self.values.push(value);
            let answer = self.engine.submit(VoiceId(voice), Buffer::new(SampleData(context << 16), Context(context), place, region), caller, self.now);
            prop_assert_eq!(answer.is_ok(), room);
            Ok(())
        }

        fn perform(&mut self, action: &Action, caller: Caller) -> Result<(), TestCaseError> {
            let between = caller == Caller::Other;
            match action {
                Action::MakeSource { targets, silent } if between => self.make(Some(Sounding { silent: *silent, ..Sounding::default() }), None, targets)?,
                Action::MakeSubmix { stage, targets } if between => self.make(None, Some(*stage), targets)?,
                Action::Destroy(voice) if between => {
                    let voice = self.pick(*voice);
                    let fed = !self.inward(voice).is_empty();
                    prop_assert_eq!(self.engine.feeds(VoiceId(voice)), fed);
                    if voice != MASTER && !fed {
                        prop_assert!(self.engine.remove(VoiceId(voice)).is_some());
                        prop_assert!(self.engine.remove(VoiceId(voice)).is_none());
                        self.voices.remove(&voice);
                        self.made.retain(|made| *made != voice);
                        self.orders.retain(|(of, _)| *of != voice);
                        self.deferred.retain(|(_, of, _)| *of != voice);
                    }
                }
                Action::Halt if between => {
                    self.engine.stop(self.now);
                    self.halted = true;
                }
                Action::Resume if between => {
                    self.engine.start(self.now);
                    self.halted = false;
                }
                Action::Poke if between => {
                    let wakes = self.asleep && !self.halted && !self.quiet();
                    prop_assert_eq!(self.engine.poke(self.now), wakes);
                    self.asleep &= !wakes;
                }
                Action::Sends(voice, targets) if between => {
                    let voice = self.pick(*voice);
                    let stage = self.voices.get(&voice).and_then(|found| found.stage);
                    if voice != MASTER && let Some((sends, to)) = self.sends(stage, targets)? {
                        self.engine.set_sends(VoiceId(voice), sends, self.now);
                        let pending = self.orders.iter_mut().map(|(of, op)| (*of, op)).chain(self.deferred.iter_mut().map(|(_, of, op)| (*of, op)));
                        for (_, op) in pending.filter(|(of, op)| *of == voice && matches!(op, Op::Gain(..))) {
                            *op = Op::Nothing;
                        }
                        self.link(voice, &to);
                    }
                }
                // 知らせの中では、声を作る頼み・送り先を替える頼み・エンジンを止める頼みは届かない (Windows は断る)。
                Action::MakeSource { .. } | Action::MakeSubmix { .. } | Action::Destroy(_) | Action::Sends(..) | Action::Halt | Action::Resume | Action::Poke => {}
                Action::Submit { voice, frames, loops, last, value } => self.submit(self.pick(*voice), (*frames, *loops), *last, *value, caller)?,
                Action::Flush(voice) => self.change(self.pick(*voice), Change::Flush, Op::Flush, None, caller)?,
                Action::Mark(voice) => self.change(self.pick(*voice), Change::Discontinuity, Op::Mark, None, caller)?,
                Action::Plain(voice, what, set) => {
                    let (change, op) = match what {
                        Simple::Start => (Change::Start, Op::Start),
                        Simple::Stop => (Change::Stop, Op::Stop),
                        Simple::Exit => (Change::ExitLoop, Op::Exit),
                    };
                    self.change(self.pick(*voice), change, op, *set, caller)?;
                }
                Action::Volume(voice, value, set) => {
                    let voice = self.pick(*voice);
                    self.engine.set_volume(VoiceId(voice), *value, set.map(OperationSet), caller, self.now);
                    let Some(found) = self.voices.get_mut(&voice) else { return Ok(()) };
                    let old = std::mem::replace(&mut found.volume, *value);
                    // 変わらない音量は頼まない。
                    let links = match found.source {
                        Some(_) if found.level * old == found.level * value => Vec::new(),
                        Some(_) => self.outward(voice),
                        None if old == *value => Vec::new(),
                        None => self.inward(voice),
                    };
                    self.renew(links, *set, caller, true);
                }
                Action::Level(voice, value, set) => {
                    let voice = self.pick(*voice);
                    self.engine.set_levels(VoiceId(voice), vec![*value; 2], set.map(OperationSet), caller, self.now);
                    self.engine.set_levels(VoiceId(voice), vec![*value], set.map(OperationSet), caller, self.now);
                    let Some(found) = self.voices.get_mut(&voice) else { return Ok(()) };
                    let own = if found.source.is_some() { found.volume } else { 1.0 };
                    let old = std::mem::replace(&mut found.level, *value);
                    let links = if old * own == value * own { Vec::new() } else { self.outward(voice) };
                    self.renew(links, *set, caller, true);
                }
                Action::Matrix(voice, to, value, set) => {
                    let (voice, to) = (self.pick(*voice), self.pick(*to));
                    let Some(matrix) = one().and_then(|one| Matrix::new(one, one, vec![*value])) else { return Err(lost("行列")) };
                    self.engine.set_matrix(VoiceId(voice), VoiceId(to), matrix, set.map(OperationSet), caller, self.now);
                    let link = self.voices.get_mut(&voice).and_then(|found| found.links.iter_mut().find(|link| link.to == to));
                    if let Some(link) = link.filter(|link| link.matrix != *value) {
                        link.matrix = *value;
                        self.renew(vec![(voice, to)], *set, caller, false);
                    }
                }
                Action::Commit(set) => {
                    self.engine.commit(set.map(OperationSet), caller, self.now);
                    let (due, kept) = std::mem::take(&mut self.deferred).into_iter().partition(|(of, _, _)| set.is_none_or(|set| set == *of));
                    self.deferred = kept;
                    for (_, voice, op) in due {
                        self.ask(voice, op, None, caller, !matches!(op, Op::Exit));
                    }
                }
                Action::Register(who) => {
                    self.engine.register(Listener(*who));
                    self.listeners.push(*who);
                }
                Action::Unregister(who) => {
                    self.engine.unregister(Listener(*who));
                    if let Some(at) = self.listeners.iter().position(|known| known == who) {
                        self.listeners.remove(at);
                    }
                }
            }
            Ok(())
        }

        /// 知らせか音か終わりまで進める。標本は頼まれた通りに渡す。
        fn step(&mut self) -> Result<Step, TestCaseError> {
            loop {
                match self.engine.step() {
                    Ok(Step::Read { voice, at, bytes }) => {
                        let value = usize::try_from(at.0 >> 16).ok().and_then(|context| self.values.get(context)).copied();
                        let (Some(value), Ok(count)) = (value, usize::try_from(bytes / 4)) else { return Err(lost("無いバッファ")) };
                        prop_assert!(self.engine.took(voice, &value.to_le_bytes().repeat(count)).is_ok());
                    }
                    Ok(step) => return Ok(step),
                    Err(fault) => return Err(lost(&format!("{fault:?}"))),
                }
            }
        }

        fn told(&mut self, listener: u32, notice: Notice) -> Result<(), TestCaseError> {
            let step = self.step()?;
            prop_assert_eq!(step, Step::Tell(Tell { listener: Listener(listener), notice }));
            Ok(())
        }

        /// 知らせの中で頼むことを一つ行う。
        fn hook(&mut self) -> Result<(), TestCaseError> {
            match self.inside.pop_front() {
                Some(action) => self.perform(&action, Caller::Sound),
                None => Ok(()),
            }
        }

        /// 模型の声が一回の番で出す知らせと、使った標本の値。
        fn turn(source: &mut Sounding) -> (Vec<Notice>, Vec<f32>) {
            let (mut notices, mut samples, mut left) = (Vec::new(), Vec::new(), NEED);
            while source.joined != 0 && let Some(front) = source.queue.first_mut() {
                let context = Context(front.context);
                if front.begun && front.at >= front.frames {
                    if front.loops != 0 {
                        front.loops = if front.loops == ENDLESS { ENDLESS } else { front.loops.saturating_sub(1) };
                        front.at = 0;
                        notices.push(Notice::LoopEnd(context));
                        continue;
                    }
                    notices.push(Notice::BufferEnd(context));
                    if front.last {
                        notices.push(Notice::StreamEnd);
                    }
                    source.queue.remove(0);
                    source.joined = source.joined.saturating_sub(1);
                    continue;
                }
                if left == 0 {
                    break;
                }
                if !front.begun {
                    front.begun = true;
                    notices.push(Notice::BufferStart(context));
                }
                let frames = left.min(front.frames.saturating_sub(front.at));
                front.at = front.at.saturating_add(frames);
                left = left.saturating_sub(frames);
                samples.extend((0..frames).map(|_| front.value));
            }
            notices.push(Notice::VoiceCloses);
            (notices, samples)
        }

        /// 声から主の声まで届く音量。
        fn reach(&self, voice: u32) -> f32 {
            if voice == MASTER { 1.0 } else { self.voices.get(&voice).into_iter().flat_map(|found| &found.links).map(|link| link.used * self.reach(link.to)).sum() }
        }

        /// 一回の拍を、初めから終わりまで突き合わせる。
        fn pass(&mut self) -> Result<(), TestCaseError> {
            let listeners = self.listeners.clone();
            for listener in &listeners {
                self.told(*listener, Notice::PassOpens)?;
                self.hook()?;
            }
            for _ in 0..self.orders.len() {
                let Some((voice, op)) = self.orders.front().copied() else { break };
                // 掃き出しの知らせの中で頼んだことも、続きの掃き出しに効く。
                while let Some(tell) = self.told_by(voice, op) {
                    self.told(tell.listener.0, tell.notice)?;
                    self.hook()?;
                }
                self.orders.pop_front();
            }
            let mut sounds = Vec::new();
            for voice in self.made.clone().into_iter().rev() {
                let Some(source) = self.sounding(voice).filter(|source| source.running) else { continue };
                let silent = source.silent;
                if !silent {
                    let ready = source.queue.iter().take(source.joined).map(Waiting::rest).fold(0, u32::saturating_add);
                    self.told(voice.saturating_add(VOICES), Notice::VoiceOpens(NEED.saturating_sub(ready).saturating_mul(4)))?;
                    self.hook()?;
                }
                let Some(source) = self.sounding(voice) else { return Err(lost("消えた声")) };
                let (notices, samples) = Pair::turn(source);
                for notice in notices.into_iter().filter(|_| !silent) {
                    self.told(voice.saturating_add(VOICES), notice)?;
                }
                if let Some(found) = self.voices.get_mut(&voice) {
                    found.settle();
                }
                if !samples.is_empty() {
                    sounds.push((voice, samples));
                }
            }
            for found in self.voices.values_mut().filter(|found| found.source.is_none()) {
                found.settle();
            }
            if !sounds.is_empty() {
                let Step::Play(pieces) = self.step()? else { return Err(lost("鳴らない拍")) };
                prop_assert_eq!(pieces.iter().map(|piece| piece.voice.0).collect::<Vec<_>>(), sounds.iter().map(|(voice, _)| *voice).collect::<Vec<_>>());
                for (piece, (voice, samples)) in pieces.iter().zip(&sounds) {
                    prop_assert_eq!(piece.samples.len(), samples.len());
                    let gain = self.reach(*voice);
                    for (got, value) in piece.samples.iter().zip(samples).skip(SETTLED) {
                        prop_assert!((got - value * gain).abs() < 1e-4 * (1.0 + gain), "声 {} の {} は {}", voice, got, value * gain);
                    }
                }
            }
            for listener in &listeners {
                self.told(*listener, Notice::PassCloses)?;
            }
            prop_assert_eq!(self.step()?, Step::Rest);
            prop_assert!(!self.engine.passing());
            Ok(())
        }

        /// 時を `wait` 進めてから、一回拍を回すか眠る。
        fn drive(&mut self, wait: u64) -> Result<(), TestCaseError> {
            self.now = Time(self.now.0.saturating_add(wait));
            // 起こされて Ready、次の時刻で Until、その時刻で Ready の、多くても三回で拍になる。
            for _ in 0..3 {
                let sleeps = self.halted || self.quiet();
                match self.engine.idle(self.now) {
                    Idle::Sleep => {
                        prop_assert!(sleeps);
                        self.asleep = true;
                        return Ok(());
                    }
                    Idle::Until(due) => {
                        prop_assert!(!sleeps);
                        // 次の拍は、今より後の一番早い拍の時刻。
                        prop_assert_eq!(due.0, (self.now.0 / PASS).saturating_add(1).saturating_mul(PASS));
                        self.now = due;
                    }
                    Idle::Ready => {
                        prop_assert!(!sleeps);
                        prop_assert_eq!(self.engine.passing(), !self.asleep);
                        if self.asleep {
                            self.asleep = false;
                            continue;
                        }
                        self.passes = self.passes.saturating_add(1);
                        prop_assert!(self.passes <= self.now.0 / PASS, "拍は時刻より先に進まない");
                        return self.pass();
                    }
                }
            }
            Err(lost("回らない拍"))
        }

        /// 今の様子を数えた数と、待っているバッファを比べる。
        fn look(&self) -> Result<(), TestCaseError> {
            let mut fed: Vec<u32> = Vec::new();
            let mut census = Census { latency: Frames(NEED), ..Census::default() };
            for (voice, found) in &self.voices {
                let Some(source) = &found.source else { continue };
                census.sources = census.sources.saturating_add(1);
                if source.running && !source.queue.is_empty() {
                    census.active = census.active.saturating_add(1);
                    fed.push(*voice);
                }
                let real = self.engine.voice(VoiceId(*voice)).and_then(Voice::source).map(Source::queue);
                let front = source.queue.first().map_or(0, |front| front.context);
                prop_assert_eq!(real.map(|queue| (usize::try_from(queue.queued()).ok(), queue.current())), Some((Some(source.queue.len()), Context(front))));
                prop_assert_eq!(real.map(SourceQueue::starved), Some(source.queue.is_empty()));
            }
            // 鳴っている声から、送りをたどって届く声の全て。
            for _ in 0..self.made.len() {
                let next: Vec<u32> = fed.iter().flat_map(|voice| self.outward(*voice)).map(|(_, to)| to).filter(|to| !fed.contains(to)).collect();
                fed.extend(next);
                fed.sort_unstable();
                fed.dedup();
            }
            census.submixes = fed.iter().filter(|voice| self.voices.get(voice).is_some_and(|found| found.stage.is_some())).count();
            census.matrices = fed.iter().map(|voice| self.outward(*voice).len()).sum();
            prop_assert_eq!(self.engine.census(), census);
            prop_assert_eq!(self.engine.quiet(), self.quiet());
            Ok(())
        }
    }

    proptest! {
        /// どんな順の頼みでも、知らせ・使う標本・音量・眠るかどうかは模型と同じ。拍の間のどこで保存しても続けられる。
        #[test]
        fn random_calls_follow_the_model(script in script()) {
            let Some(mut pair) = Pair::new() else { return Err(lost("主の声")) };
            for line in script.iter().chain(std::iter::repeat_n(&Line::Pass(0), 4)) {
                match line {
                    Line::Main(action) => pair.perform(action, Caller::Other)?,
                    Line::Inside(action) => pair.inside.push_back(action.clone()),
                    Line::Pass(wait) => pair.drive(*wait)?,
                }
                pair.look()?;
                let saved = write(&pair.engine);
                let Ok(opened) = read(&saved) else { return Err(lost("開けない保存")) };
                pair.engine = opened;
            }
        }
    }
}
