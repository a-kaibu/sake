//! でたらめに並べる頼みと、その作り方。

use proptest::prelude::*;
use std::num::NonZeroU32;

/// 一回の拍の長さ (ナノ秒) と標本の数。
pub(super) const PASS: u64 = 10_000_000;
pub(super) const NEED: u32 = 480;
/// 音量が変わり終える標本の数 (1 ミリ秒)。
pub(super) const SETTLED: usize = 48;
/// 主の声。
pub(super) const MASTER: u32 = 0;
/// 終わらない繰り返し。
pub(super) const ENDLESS: u32 = 255;
/// 声の知らせの受け手の番号に足す数。
pub(super) const VOICES: u32 = 1000;

/// 一つの頼み。声は、今ある声の番号で選ぶ。
#[derive(Clone, Debug)]
pub(super) enum Action {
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
pub(super) enum Simple {
    Start,
    Stop,
    Exit,
}

/// 台本の一行。
#[derive(Clone, Debug)]
pub(super) enum Line {
    /// 拍の間に、他のスレッドが頼む。
    Main(Action),
    /// 次に来た知らせの中で頼む。
    Inside(Action),
    /// 時を進めて、一回拍を回すか眠る。
    Pass(u64),
}

pub(super) fn set() -> impl Strategy<Value = Option<NonZeroU32>> {
    prop_oneof![3 => Just(None), 2 => (1..3u32).prop_map(NonZeroU32::new)]
}

pub(super) fn gain() -> impl Strategy<Value = f32> {
    prop::sample::select(vec![0.0, 0.25, 0.5, 1.0, 1.5, 2.0])
}

pub(super) fn action() -> impl Strategy<Value = Action> {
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

pub(super) fn script() -> impl Strategy<Value = Vec<Line>> {
    let wait = prop_oneof![4 => Just(0), 1 => 1..45_000_000u64];
    let line = prop_oneof![4 => action().prop_map(Line::Main), 1 => action().prop_map(Line::Inside), 3 => wait.prop_map(Line::Pass)].prop_map(|line| vec![line]);
    let lines = prop::collection::vec(prop_oneof![12 => line, 1 => idiom()], 0..60).prop_map(|lines| lines.concat());
    (any::<bool>(), lines).prop_map(|(furnished, lines)| if furnished { furnished_first().into_iter().chain(lines).collect() } else { lines })
}

/// でたらめに並べるだけでは出にくい、続けて効く頼みの組。
pub(super) fn idiom() -> impl Strategy<Value = Vec<Line>> {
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
pub(super) fn furnished_first() -> Vec<Line> {
    [
        Action::MakeSubmix { stage: 1, targets: Vec::new() },
        Action::MakeSubmix { stage: 0, targets: vec![1] },
        Action::MakeSource { targets: vec![2], silent: false },
        Action::Submit { voice: 3, frames: NEED, loops: ENDLESS, last: false, value: 0.5 },
        Action::Plain(3, Simple::Start, None),
    ].map(Line::Main).into()
}
