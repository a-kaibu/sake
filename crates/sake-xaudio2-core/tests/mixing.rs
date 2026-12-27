//! 一つの声の鳴る音の性質: 主の声まで届く値は、音量と行列をそのまま掛けたもの。

#[cfg(test)]
mod mixing {
    use proptest::prelude::*;
    use std::num::NonZeroU32;

    use sake_xaudio2_core::effects::{Object, Opened};
    use sake_xaudio2_core::engine::{Caller, Change, Engine, Idle, Idling, Sender, Target, Time};
    use sake_xaudio2_core::rack::{Job, Rack};
    use sake_xaudio2_core::format::{Speakers, Verdict, Wave};
    use sake_xaudio2_core::levels::Matrix;
    use sake_xaudio2_core::mix::{Fault, Piece};
    use sake_xaudio2_core::pass::{Notice, Step};
    use sake_xaudio2_core::quantum::Quantum;
    use sake_xaudio2_core::queue::{Asked, Buffer, Place, Region};
    use sake_xaudio2_core::units::{Channels, Context, Frames, Rate, Ratio, SampleData};
    use sake_xaudio2_core::voice::{Filter, Kind, SendFiltering, Source, Voice, VoiceId};

    /// 主の声と、鳴らす声。
    const MASTER: VoiceId = VoiceId(1);
    const SOURCE: VoiceId = VoiceId(2);
    const SUBMIX: VoiceId = VoiceId(3);

    /// 声のフィルタを使う旗 (XAUDIO2_VOICE_USEFILTER)。
    const FILTERED: u32 = 8;

    /// 頼む音量。声の音量・主の声の音量・声のチャンネルごとの音量・行列。
    #[derive(Clone, Debug)]
    struct Loudness {
        volume: f32,
        master: f32,
        levels: Vec<f32>,
        gains: Option<Vec<f32>>,
    }

    /// 声 `from` チャンネル、主の声 `to` チャンネルの音量と、声の標本。
    fn voices() -> impl Strategy<Value = (u32, u32, Loudness, Vec<f32>)> {
        let gain = || 0.0f32..2.0;
        (1..=8u32, 1..=8u32).prop_flat_map(move |(from, to)| {
            let (row, cells) = (usize::try_from(from).unwrap_or(0), usize::try_from(from.saturating_mul(to)).unwrap_or(0));
            let loudness = (gain(), gain(), prop::collection::vec(gain(), row), prop::option::of(prop::collection::vec(-1.0f32..1.0, cells))).prop_map(|(volume, master, levels, gains)| Loudness { volume, master, levels, gains });
            (Just(from), Just(to), loudness, prop::collection::vec(-1.0f32..1.0, row))
        })
    }

    /// 一つの声の鳴る用意をしたエンジン。
    fn engine((from, to): (u32, u32), rate: Rate) -> Option<Engine> {
        let (from, to) = (Channels::new(from)?, Channels::new(to)?);
        let align = from.count().checked_mul(4)?;
        let wave = Wave { tag: 3, channels: from.count(), rate: 48_000, average: u32::from(align).checked_mul(48_000)?, align, bits: 32, extra: 0, wide: None, adpcm: None };
        let Verdict::Accepted(format) = wave.verdict() else { return None };
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        engine.add(MASTER, Voice::new(0, to, rate, Vec::new(), Kind::Master), Time(0));
        let sends = engine.sends(Sender { stage: None, channels: from, speakers: Speakers::Usual, fixed: None }, None).ok()?;
        engine.add(SOURCE, Voice::new(FILTERED, from, Rate::DEFAULT, sends, Kind::Source(Box::new(Source::new(format, Ratio::ONE, None)))), Time(0));
        Some(engine)
    }

    /// 標本 `frame` の繰り返しを鳴らし、一回目の拍の音を返す。
    fn played(engine: &mut Engine, frame: &[f32]) -> Option<Result<Vec<Piece>, Fault>> {
        heard(engine, frame, |job| (job.samples, job.silent))
    }

    /// [`played`] と同じで、効果の結果は `effect` が返す。
    fn heard(engine: &mut Engine, frame: &[f32], effect: impl Fn(Job) -> (Vec<f32>, bool)) -> Option<Result<Vec<Piece>, Fault>> {
        let region = Region::new(Frames(4800), Asked::default())?;
        engine.submit(SOURCE, Buffer::new(SampleData(0), Context(0), Place::Middle, region), Caller::Sound, Time(0)).ok()?;
        engine.change(SOURCE, None, Change::Start, Caller::Sound, Time(0));
        let Idle::Until(due) = engine.idle(Time(0)) else { return None };
        if engine.idle(due) != Idle::Ready {
            return None;
        }
        let one: Vec<u8> = frame.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        loop {
            let step = match engine.step() {
                Ok(step) => step,
                Err(fault) => return Some(Err(fault)),
            };
            match step {
                Step::Read { voice, bytes, .. } => engine.took(voice, &one.repeat(usize::try_from(bytes).ok()?.checked_div(one.len())?)).ok()?,
                Step::Play(pieces) => return Some(Ok(pieces)),
                Step::Effect(job) => {
                    let (samples, silent) = effect(job);
                    engine.processed(samples, silent);
                }
                Step::Tell(_) => {}
                Step::Rest => return None,
            }
        }
    }

    /// 番号 `number` の効果を一つ持つ列。
    fn rack(number: u32) -> Rack {
        let Some(xapo) = NonZeroU32::new(number) else { return Rack::default() };
        Rack::new([(Opened { xapo: Object(xapo), parameters: None }, true)])
    }

    /// 全ての標本に `add` を足す効果。
    fn adding(add: f32) -> impl Fn(Job) -> (Vec<f32>, bool) {
        move |job| (job.samples.iter().map(|sample| sample + add).collect(), false)
    }

    /// 混ぜる声を通る声の鳴る用意をしたエンジン。
    fn submixed() -> Option<Engine> {
        let channels = Channels::new(1)?;
        let wave = Wave { tag: 3, channels: 1, rate: 48_000, average: 192_000, align: 4, bits: 32, extra: 0, wide: None, adpcm: None };
        let Verdict::Accepted(format) = wave.verdict() else { return None };
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        engine.add(MASTER, Voice::new(0, channels, Rate::DEFAULT, Vec::new(), Kind::Master), Time(0));
        let sends = engine.sends(Sender { stage: Some(0), channels, speakers: Speakers::Usual, fixed: None }, None).ok()?;
        engine.add(SUBMIX, Voice::new(0, channels, Rate::DEFAULT, sends, Kind::Submix { stage: 0 }), Time(0));
        let into = [Target { to: SUBMIX, filtering: SendFiltering::Without }];
        let sends = engine.sends(Sender { stage: None, channels, speakers: Speakers::Usual, fixed: None }, Some(&into)).ok()?;
        engine.add(SOURCE, Voice::new(0, channels, Rate::DEFAULT, sends, Kind::Source(Box::new(Source::new(format, Ratio::ONE, None)))), Time(0));
        Some(engine)
    }

    proptest! {
        /// ソース声の効果は声の音量の前に、混ぜる声の効果は混ぜる声の音量の後に掛かる。
        #[test]
        fn effects_sit_between_the_volumes(value in -1.0f32..1.0, add in -1.0f32..1.0, volume in 0.0f32..2.0, deeper: bool) {
            let Some(mut engine) = submixed() else { return Err(TestCaseError::fail("声")) };
            let (racked, wanted) = if deeper { (SUBMIX, value * volume + add) } else { (SOURCE, (value + add) * volume) };
            engine.seat(racked, rack(7));
            engine.set_volume(racked, volume, None, Caller::Other, Time(0));
            let Some(Ok(pieces)) = heard(&mut engine, &[value], adding(add)) else { return Err(TestCaseError::fail("音")) };
            let [piece] = pieces.as_slice() else { return Err(TestCaseError::fail("一つの流れ")) };
            prop_assert_eq!(piece.samples.len(), 480);
            for got in &piece.samples {
                prop_assert!((got - wanted).abs() < 1e-4, "{} は {}", got, wanted);
            }
        }

        /// 主の声の効果は、主の音量を掛けて足した後の流れに掛かる。
        #[test]
        fn a_master_effect_follows_the_master_volume(value in -1.0f32..1.0, add in -1.0f32..1.0, volume in 0.0f32..2.0) {
            let Some(mut engine) = submixed() else { return Err(TestCaseError::fail("声")) };
            engine.seat(MASTER, rack(7));
            engine.set_volume(MASTER, volume, None, Caller::Other, Time(0));
            let Some(Ok(pieces)) = heard(&mut engine, &[value], adding(add)) else { return Err(TestCaseError::fail("音")) };
            let [piece] = pieces.as_slice() else { return Err(TestCaseError::fail("一つの流れ")) };
            prop_assert_eq!(piece.voice, MASTER);
            for got in &piece.samples {
                prop_assert!((got - (value * volume + add)).abs() < 1e-4, "{}", got);
            }
        }

        /// 無音の印の付いた混ぜる声の出力は、主の声の入力にならず、主の声の効果も無音の印を受ける。
        #[test]
        fn a_silent_output_is_not_an_input(value in 0.1f32..1.0, quiet: bool) {
            let Some(mut engine) = submixed() else { return Err(TestCaseError::fail("声")) };
            engine.seat(SUBMIX, rack(7));
            engine.seat(MASTER, rack(8));
            let seen = std::cell::Cell::new(None);
            let effect = |job: Job| {
                if job.voice == MASTER {
                    seen.set(Some(job.silent));
                    return (job.samples, job.silent);
                }
                (job.samples, quiet)
            };
            // 主の声の出力も無音なら、渡す流れは無い。
            let played = heard(&mut engine, &[value], effect);
            prop_assert!(!matches!(played, Some(Err(_))));
            prop_assert_eq!(seen.get(), Some(quiet));
        }

        /// 混ぜる声の効果は、入力が無い拍も、無音の旗を立てて通る。
        #[test]
        fn an_unfed_submix_still_runs_its_effects(add in 0.1f32..1.0) {
            let Some(mut engine) = submixed() else { return Err(TestCaseError::fail("声")) };
            engine.seat(SUBMIX, rack(7));
            let Idle::Until(due) = engine.idle(Time(0)) else { return Err(TestCaseError::fail("拍")) };
            prop_assert_eq!(engine.idle(due), Idle::Ready);
            let mut silences = Vec::new();
            while engine.passing() {
                match engine.step() {
                    Ok(Step::Effect(job)) => {
                        silences.push(job.silent);
                        engine.processed(job.samples.iter().map(|sample| sample + add).collect(), false);
                    }
                    Ok(_) => {}
                    Err(fault) => return Err(TestCaseError::fail(format!("{fault:?}"))),
                }
            }
            prop_assert_eq!(silences, vec![true]);
        }

        /// 列は、足した効果の順に、掛けるかを持つ。
        #[test]
        fn a_rack_keeps_its_switches(flags in prop::collection::vec(any::<bool>(), 0..8)) {
            let Some(xapo) = NonZeroU32::new(7) else { return Err(TestCaseError::fail("番地")) };
            let rack = Rack::new(flags.iter().map(|on| (Opened { xapo: Object(xapo), parameters: None }, *on)));
            prop_assert_eq!(rack.is_empty(), flags.is_empty());
            prop_assert_eq!(rack.opened().len(), flags.len());
            for (at, on) in (0..).zip(&flags) {
                prop_assert_eq!(rack.enabled(at), Some(*on));
            }
            prop_assert_eq!(rack.enabled(u32::try_from(flags.len()).unwrap()), None);
        }

        /// 主の声のチャンネルの値は、声のチャンネルの値に、チャンネルの音量・声の音量・行列・主の声の音量を掛けて足したもの。頼まなければ既定の行列。
        #[test]
        fn every_volume_is_multiplied((from, to, asked, frame) in voices(), order: [bool; 2]) {
            let Some(mut engine) = engine((from, to), Rate::DEFAULT) else { return Err(TestCaseError::fail("声")) };
            let (Some(sender), Some(target)) = (Channels::new(from), Channels::new(to)) else { return Err(TestCaseError::fail("チャンネル")) };
            let usual = Matrix::default_for(sender, target);
            let matrix = asked.gains.clone().and_then(|gains| Matrix::new(sender, target, gains));
            // 頼む順は、鳴る音を変えない。
            let [early, swapped] = order;
            if let Some(matrix) = matrix.clone().filter(|_| early) {
                engine.set_matrix(SOURCE, MASTER, matrix, None, Caller::Other, Time(0));
            }
            if swapped {
                engine.set_volume(MASTER, asked.master, None, Caller::Other, Time(0));
            }
            engine.set_levels(SOURCE, asked.levels.clone(), None, Caller::Other, Time(0));
            engine.set_volume(SOURCE, asked.volume, None, Caller::Other, Time(0));
            if !swapped {
                engine.set_volume(MASTER, asked.master, None, Caller::Other, Time(0));
            }
            if let Some(matrix) = matrix.clone().filter(|_| !early) {
                engine.set_matrix(SOURCE, MASTER, matrix, None, Caller::Other, Time(0));
            }
            let Some(gains) = matrix.or(usual) else { return Err(TestCaseError::fail("行列")) };
            let Some(Ok(pieces)) = played(&mut engine, &frame) else { return Err(TestCaseError::fail("音")) };
            let [piece] = pieces.as_slice() else { return Err(TestCaseError::fail("一つの流れ")) };
            prop_assert_eq!((piece.voice, piece.channels, piece.samples.len()), (SOURCE, target, usize::from(target.count()).saturating_mul(480)));
            let row = usize::from(sender.count());
            let expected: Vec<f32> = gains.gains().chunks_exact(row).map(|row| row.iter().zip(&asked.levels).zip(&frame).map(|((gain, level), value)| gain * level * value).sum::<f32>() * asked.volume * asked.master).collect();
            for (got, wanted) in piece.samples.iter().zip(expected.iter().cycle()) {
                prop_assert!((got - wanted).abs() < 1e-4, "{} は {}", got, wanted);
            }
        }

        /// 声の周波数を替えると、使う標本の数も流れの周波数もその通りになり、主の声は変わらない。
        #[test]
        fn the_source_rate_sets_the_pace(hertz in 1_000..=200_000u32) {
            let Some(rate) = Rate::new(hertz) else { return Err(TestCaseError::fail("周波数")) };
            let Some(mut engine) = engine((1, 1), Rate::DEFAULT) else { return Err(TestCaseError::fail("声")) };
            engine.set_source_rate(MASTER, rate);
            prop_assert_eq!(engine.voice(MASTER).map(Voice::rate), Some(Rate::DEFAULT));
            engine.set_source_rate(SOURCE, rate);
            let source = engine.voice(SOURCE);
            prop_assert_eq!(source.map(Voice::rate), Some(rate));
            prop_assert_eq!(source.and_then(Voice::source).map(|source| source.format().rate()), Some(rate));
            let Some(Ok(pieces)) = played(&mut engine, &[0.5]) else { return Err(TestCaseError::fail("音")) };
            let [piece] = pieces.as_slice() else { return Err(TestCaseError::fail("一つの流れ")) };
            prop_assert_eq!(piece.rate, rate);
            // 一回の拍は 100 分の 1 秒。
            let used = u32::try_from(piece.samples.len()).unwrap_or(u32::MAX);
            prop_assert!(used.abs_diff(hertz / 100) <= 1, "{} 標本", used);
        }

        /// 周波数を変える声のフィルタは測っていないので、無音でない標本を鳴らすときだけ止まる。
        #[test]
        fn only_silence_passes_an_unmeasured_filter(value in prop_oneof![Just(0.0f32), -1.0f32..1.0], frequency in 0.0f32..0.9) {
            let (Some(rate), Some(filter)) = (Rate::new(44_100), Filter::new(0, frequency, 1.0)) else { return Err(TestCaseError::fail("値")) };
            let Some(mut engine) = engine((1, 1), rate) else { return Err(TestCaseError::fail("声")) };
            engine.change(SOURCE, None, Change::Filter(filter), Caller::Other, Time(0));
            let answer = played(&mut engine, &[value]).map(Result::err);
            prop_assert_eq!(answer, Some((value.to_bits() != 0).then_some(Fault::FilteredSound)));
        }

        /// 知らせごとの手続きの位置は、受け手の表の順。声と、エンジンの知らせは別の表。
        #[test]
        fn notices_have_their_own_slots(bytes: u32, context: u32) {
            let context = Context(context);
            let voice = [Notice::VoiceOpens(bytes), Notice::VoiceCloses, Notice::StreamEnd, Notice::BufferStart(context), Notice::BufferEnd(context), Notice::LoopEnd(context)];
            prop_assert_eq!(voice.map(Notice::slot), [0, 1, 2, 3, 4, 5]);
            prop_assert_eq!([Notice::PassOpens, Notice::PassCloses].map(Notice::slot), [0, 1]);
            prop_assert_eq!(voice.map(Notice::value), [Some(bytes), None, None, Some(context.0), Some(context.0), Some(context.0)]);
        }
    }
}
