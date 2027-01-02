//! Windows のゲストの決定的シミュレーション試験 (DST)。種から一つの世界 ([`Plan`]: 時計、転送の遅れと分け方、実行の区切り、失敗、資源の上限、利用者の
//! 操作、保存して開き直す所) を決め、ゲストをその中で動かして、次の性質を確かめる。
//!
//! - panic しない。
//! - 同じ指定なら、終わり方もホストから見える全て ([`Seen`]) も同じ。
//! - 途中で実行の全体を保存して開き直しても、同じ。
//! - 終わった後に、ホストのファイルを開いたままにしない。
//!
//! 破れた指定は小さくしてから、種と一緒に返す ([`explore`])。使い方は docs/dst.md。失敗と遅れを差し込む台本は偽のホストが持つ
//! ([`sake_host_fake::Script`])。世界を種から作って小さくする骨組みは sake-dst。

use std::collections::BTreeMap;
use std::ops::Range;

use kome::{Budget, Duration, Instant, Limits};

use sake::host::{InputEvent, Output, Shown, StorageError, WallClock, deliver};
use sake::run::{Options, Outcome, Program, Reference, Slice, Wait};
use sake::session::{Advanced, Flow, Session, Started};
use sake::win::leaf::Leaves;
use sake_dst::{Failure, Rng, World, chance, first_difference, guarded, scaled};
use sake_num::{Clamped, host_len, len64};
use sake_save::Save;

use sake_host_fake::{Behavior, Call, CancelPolicy, Fault, FakeHost, Script, Seen, Timing};

mod input;
mod plan;
pub use plan::Plan;


/// 一つの指定で実行する命令の数の上限。失敗の後で終わらなくなるゲストも、ここで終わる。
const STEP_LIMIT: u64 = 20_000_000;

/// 動かすゲスト。
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// プログラム。
    pub program: Program<'a>,
    /// 初めから記憶域に置くファイル (道筋と中身)。
    pub files: &'a [(&'a str, &'a [u8])],
    /// 実行の設定。命令の数の上限と資源の上限は、指定が決める。
    pub options: Options,
}

impl<'a> Subject<'a> {
    /// ファイルを置かず、既定の設定で動かすゲスト。
    #[must_use]
    pub fn new(program: impl Into<Program<'a>>) -> Subject<'a> {
        Subject { program: program.into(), files: &[], options: Options::default() }
    }
}

/// 実行が終わった形。
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
    /// 終わり方。
    pub outcome: Outcome,
    /// ホストから見える全て。
    pub seen: Seen,
}

/// `subject` を `plan` の世界で終わるまで動かす。`saves` の命令の数ごとに、実行の全体を保存して開き直す。
///
/// # Errors
///
/// 保存できないか、開き直せない。
pub fn run<L: Leaves + Save + Default>(subject: &Subject<'_>, plan: &Plan, saves: &[u64]) -> Result<Ran, String> {
    let mut host = FakeHost::new(plan.behavior);
    for (path, contents) in subject.files {
        host.add_file(path, contents);
    }
    host.set_script(plan.script.clone());
    for (at, event) in &plan.inputs {
        host.add_input(*at, event.clone());
    }
    let options = Options { step_limit: STEP_LIMIT, limits: plan.limits, ..subject.options };
    let fonts = subject.program.fonts;
    let mut saves = saves.iter().copied();
    let mut steps = saves.next();
    let mut session = match Session::<_, _, L>::start(host, Reference, subject.program, options, Flow::default()) {
        Started::Running(session) => session,
        Started::Ended(ended) => return Ok(Ran { outcome: ended.outcome, seen: ended.host.seen() }),
    };
    loop {
        match session.advance(Slice { steps: steps.unwrap_or(u64::MAX), wait: Wait::Sleep }) {
            Advanced::Ended(mut ended) => {
                for output in ended.outputs {
                    deliver(&mut ended.host, output);
                }
                return Ok(Ran { outcome: ended.outcome, seen: ended.host.seen() });
            }
            Advanced::Paused(mut paused, _) => {
                while let Some(output) = paused.output() {
                    deliver(paused.host_mut(), output);
                }
                if steps.is_none() {
                    session = paused;
                    continue;
                }
                steps = saves.next();
                let saved = paused.save().map_err(|error| format!("保存できない: {error:?}"))?;
                let mut world = paused.host().clone();
                world.detach();
                drop(paused.cancel());
                session = Session::<_, _, L>::open(world, Reference, &saved, fonts, Flow::default()).map_err(|(error, _)| format!("開けない: {error:?}"))?;
                session.host_mut().attach();
                // 開いたときにもう一度伝える出力のうち、画面は渡す (保存の時にまだ見せていなかった画素が入りうる)。音と HTML の部品は
                // ホストが既に受けている。
                while let Some(output) = session.output() {
                    if let Output::Frame(_) | Output::Border(_) = output {
                        deliver(session.host_mut(), output);
                    }
                }
            }
        }
    }
}

/// ウィンドウごとの、画面 (偽) と枠 (真) に順に現れた様子 (位置、大きさ、画素)。同じ様子が続けば一つにする。時刻は見ない。
fn screens(outputs: &[Output]) -> BTreeMap<(u32, bool), Vec<(i32, i32, u32, u32, &Shown)>> {
    let mut screens: BTreeMap<(u32, bool), Vec<_>> = BTreeMap::new();
    for output in outputs {
        let (key, screen) = match output {
            Output::Frame(frame) => ((frame.window, false), (frame.left, frame.top, frame.width, frame.height, &frame.shown)),
            Output::Border(border) => ((border.window, true), (border.left, border.top, border.width, border.height, &border.shown)),
            Output::Sound(_) | Output::Page(_) => continue,
        };
        let shown = screens.entry(key).or_default();
        if shown.last() != Some(&screen) {
            shown.push(screen);
        }
    }
    screens
}

/// 画面の他の出力 (音と HTML の部品)。
fn others(outputs: &[Output]) -> impl Iterator<Item = &Output> {
    outputs.iter().filter(|output| !matches!(output, Output::Frame(_) | Output::Border(_)))
}

/// 開き直した実行の画面が、通しの実行の画面の様子を順に全て含むか。保存の時にまだ見せていなかった画素は開いた時に見せる
/// ので、途中の様子は増えうる (見せる前に実行が終われば、最後にも増え、通しの実行では一度も現れないウィンドウも現れる)。
fn same_screens(straight: &[Output], reopened: &[Output]) -> bool {
    let (straight, reopened) = (screens(straight), screens(reopened));
    straight.iter().all(|(window, shown)| {
        reopened.get(window).is_some_and(|again| {
            let mut rest = again.iter();
            shown.iter().all(|screen| rest.any(|other| other == screen))
        })
    })
}

/// 保存して開き直した実行が、通しの実行と違うか。出力の他は全て同じで、出力は、音と HTML の部品が同じで、画面が [`same_screens`]。
fn differs_after_reopening(straight: &Ran, reopened: &Ran) -> bool {
    let outputs_match = others(&straight.seen.outputs).eq(others(&reopened.seen.outputs)) && same_screens(&straight.seen.outputs, &reopened.seen.outputs);
    let mut comparable = Ran { outcome: reopened.outcome.clone(), seen: reopened.seen.clone() };
    comparable.seen.outputs.clone_from(&straight.seen.outputs);
    !outputs_match || comparable != *straight
}

/// 二つの実行の違う所。
fn differences(first: &Ran, second: &Ran) -> String {
    let mut differences = String::new();
    if first.outcome != second.outcome {
        differences.push_str(&format!("\n終わり方: {:?}\n    と {:?}", first.outcome, second.outcome));
    }
    let Seen { now, files, directories, open, waiting, stdout, stderr, submitted, cancels, outputs, rings, inputs, ran } = &second.seen;
    let fields = [
        ("時刻", first.seen.now == *now),
        ("ファイル", first.seen.files == *files),
        ("ディレクトリ", first.seen.directories == *directories),
        ("開いたファイル", first.seen.open == *open),
        ("終端していない転送", first.seen.waiting == *waiting),
        ("標準出力", first.seen.stdout == *stdout),
        ("標準エラー", first.seen.stderr == *stderr),
        ("要求の数", first.seen.submitted == *submitted),
        ("取消の数", first.seen.cancels == *cancels),
        ("音と画面", first.seen.outputs == *outputs),
        ("音の列", first.seen.rings == *rings),
        ("入力", first.seen.inputs == *inputs),
        ("命令の数", first.seen.ran == *ran),
    ];
    for (name, same) in fields {
        if !same {
            differences.push(' ');
            differences.push_str(name);
        }
    }
    if first.seen.stdout != *stdout {
        differences.push_str(&first_difference(&first.seen.stdout, stdout));
    }
    differences
}

/// `subject` が `plan` の世界で性質を守るか確かめる。
///
/// # Errors
///
/// 破れた性質。
pub fn check<L: Leaves + Save + Default>(subject: &Subject<'_>, plan: &Plan) -> Result<Ran, String> {
    let straight = guarded(|| run::<L>(subject, plan, &[]))?;
    let again = guarded(|| run::<L>(subject, plan, &[]))?;
    if again != straight {
        return Err(format!("同じ指定で違う実行になる:{}", differences(&straight, &again)));
    }
    if !plan.saves.is_empty() {
        let reopened = guarded(|| run::<L>(subject, plan, &plan.saves))?;
        if differs_after_reopening(&straight, &reopened) {
            return Err(format!("保存して開き直すと違う実行になる:{}", differences(&straight, &reopened)));
        }
    }
    if !straight.seen.open.is_empty() {
        return Err(format!("ホストのファイルが開いたまま: {:?}", straight.seen.open));
    }
    Ok(straight)
}

/// `subject` を、種 `seeds` の世界で順に確かめる。
///
/// # Errors
///
/// 初めに性質を破った世界。
pub fn explore<L: Leaves + Save + Default>(subject: &Subject<'_>, seeds: Range<u64>) -> Result<(), Box<Failure<Plan>>> {
    sake_dst::explore(seeds, |plan| check::<L>(subject, plan).map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_names_one_world() {
        for seed in 0..200 {
            assert_eq!(Plan::from_seed(seed), Plan::from_seed(seed));
        }
        // 種は、失敗の無い世界も、全ての呼び出しの失敗も作る。
        let plans: Vec<Plan> = (0..2000).map(Plan::from_seed).collect();
        assert!(plans.iter().any(|plan| plan.script.faults.is_empty()));
        for call in Call::ALL {
            assert!(plans.iter().any(|plan| plan.script.faults.iter().any(|fault| fault.call == call)), "{call:?}");
        }
    }

    #[test]
    fn screens_may_be_added_but_not_lost() {
        let of = |window: u32, shade: u8| {
            Output::Frame(sake::host::Frame { window, left: 0, top: 0, width: 1, height: 1, at: kome::Instant::ZERO, shown: Shown::Pixels(vec![shade; 4]), shape: None, alpha: 255 })
        };
        let frame = |shade: u8| of(1, shade);
        assert!(same_screens(&[frame(1), frame(1), frame(2)], &[frame(1), frame(2), frame(2)]));
        assert!(same_screens(&[frame(1), frame(3)], &[frame(1), frame(2), frame(3)]));
        assert!(!same_screens(&[frame(1), frame(2)], &[frame(1)]));
        assert!(!same_screens(&[frame(1), frame(2)], &[frame(2), frame(1)]));
        assert!(same_screens(&[], &[frame(1)]));
        assert!(same_screens(&[frame(1)], &[of(2, 3), frame(1)]));
        assert!(!same_screens(&[of(2, 3)], &[frame(3)]));
    }
}
