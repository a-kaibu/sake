//! Mac のゲストの決定的シミュレーション試験 (docs/dst.md): 種で決めた世界 (sake-dst-unix) で、macOS の答えのある動的リンクの
//! 実行ファイル (kikizake の組 dynamic) を全て動かす。

#[cfg(test)]
#[path = "common/start.rs"]
mod start;

use proptest::prelude::*;
use sake_core::exec::Reference;
use sake_dst_unix::{Faulty, Invariance, Plan, Ran, explore};
use sake_files::store::InMemory;
use sake_files::{Files, Path};
use sake_mac::end::End;
use sake_mac::run::{Options, Program, Progress, run, run_between};
use sake_mac::stack::Contents;
use sake_process::abort::Abort;

/// PR で確かめる種の数。毎朝の CI は環境変数 `SAKE_DST_SEEDS` で増やす。
const SEEDS: u64 = 6;
const STEP_LIMIT: u64 = 10_000_000;
/// 試験を分ける数。
const PARTS: usize = 4;

type Seen = Ran<End, Files<Faulty<InMemory>>>;

fn execute(exe: &[u8], plan: &Plan) -> Result<Seen, String> {
    let mut host = plan.host();
    let (store, arm) = plan.files();
    let mut files = start::files_on(store);
    for directory in ["/private", "/private/tmp"] {
        files.make_directory(Path::here(directory.as_bytes()), 0o777).map_err(|error| format!("{directory} を作れない: {error:?}"))?;
    }
    arm.arm();
    let mut input = plan.feed(b"");
    let defaults = Options::default();
    let slide = plan.slide.map_or(defaults.slide, |pages| pages.saturating_mul(0x1000));
    let options = Options { step_limit: STEP_LIMIT, limits: plan.limits(defaults.limits), slide };
    let contents = Contents { path: b"/private/tmp/guest", arguments: &[b"guest"], environment: &[] };
    let outcome = run(&mut host, &mut input, &mut Reference, &mut files, exe, contents, options);
    let broken = matches!(outcome.end, End::Aborted(Abort::Broken(_)));
    let (now, out, err) = host.seen();
    Ok(Ran { end: outcome.end, broken, steps: outcome.steps, now, out, err, files })
}

/// 組の一つを `run` と `run_between` で実行した、終わり方と出力と、区切りで見た最後の進み具合。
fn both(exe: &[u8]) -> Result<(), TestCaseError> {
    let plan = Plan::default();
    let seen = execute(exe, &plan).map_err(TestCaseError::fail)?;
    let mut host = plan.host();
    let (store, arm) = plan.files();
    let mut files = start::files_on(store);
    for directory in ["/private", "/private/tmp"] {
        files.make_directory(Path::here(directory.as_bytes()), 0o777).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
    }
    arm.arm();
    let options = Options { step_limit: STEP_LIMIT, ..Options::default() };
    let contents = Contents { path: b"/private/tmp/guest", arguments: &[b"guest"], environment: &[] };
    let mut last = None;
    let outcome = run_between(&mut host, &mut plan.feed(b""), &mut Reference, &mut files, Program { exe, contents }, options, |_, _, progress| {
        last = Some(*progress);
        Ok(())
    });
    let (_, out, err) = host.seen();
    prop_assert_eq!((outcome.end, outcome.steps, out, err), (seen.end, seen.steps, seen.out, seen.err));
    prop_assert_eq!(last, Some(Progress::Over(outcome.end)));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn running_between_slices_changes_nothing(index: prop::sample::Index) {
        let all = sake_testkit::mac::dynamic_files().map_err(TestCaseError::fail)?;
        both(&all[index.index(all.len())].1)?;
    }
}

/// 一つのゲストの種を、既存の試験の組に重複なく分ける。
fn seed_part(seeds: std::ops::Range<u64>, part: usize) -> std::ops::Range<u64> {
    assert!(part < PARTS);
    // PARTS は 4、part はその未満なので変換は飽和しない。
    let parts = u64::try_from(PARTS).unwrap_or(u64::MAX);
    let part = u64::try_from(part).unwrap_or(u64::MAX);
    let count = seeds.end.saturating_sub(seeds.start);
    let (each, extra) = (count.div_euclid(parts), count.rem_euclid(parts));
    let start = seeds.start.saturating_add(each.saturating_mul(part)).saturating_add(extra.min(part));
    let end = start.saturating_add(each).saturating_add(u64::from(part < extra));
    start..end
}

/// 一つの実行ファイルを、その種で確かめる。
fn fixture(index: usize, name: &str, exe: &[u8], seeds: std::ops::Range<u64>, trace: bool) -> Result<(), String> {
    let timing = trace.then(std::time::Instant::now);
    let max_steps = std::cell::Cell::new(0);
    if timing.is_some() {
        eprintln!("dst mac start {index} {name} seeds={}..{}", seeds.start, seeds.end);
    }
    let result = explore(seeds.clone(), Invariance::Schedule, |plan| {
        let ran = execute(exe, plan)?;
        if trace {
            max_steps.set(max_steps.get().max(ran.steps));
        }
        Ok(ran)
    });
    if let Some(start) = timing {
        eprintln!("dst mac end {index} {name} seeds={}..{} elapsed_ms={} max_steps={}", seeds.start, seeds.end, start.elapsed().as_millis(), max_steps.get());
    }
    result.map_err(|failure| format!("{name} (SAKE_DST_SEED={} で再現): {failure}", failure.seed))
}

/// 全件を走らせる毎朝の検査だけで分担する。種を指定した再現と、試験を選ぶ通常の CI は従来の組を守る。
fn shared_seeds(seeds: std::ops::Range<u64>, part: usize, nightly: bool, replay: bool) -> Option<std::ops::Range<u64>> {
    (nightly && !replay).then(|| seed_part(seeds, part))
}

/// thread_both は 300 万回のループを持つため、全件の検査では既存の四つの試験で種を分担する。
fn holds(part: usize) -> Result<(), String> {
    let all = sake_testkit::mac::dynamic_files()?;
    let seeds = sake_dst::seeds(SEEDS)?;
    let trace = std::env::var_os("SAKE_DST_TIMING").is_some();
    let nightly = std::env::var_os("SAKE_DST_SHARE_MAC_SLOW").is_some();
    let replay = std::env::var_os("SAKE_DST_SEED").is_some();
    let shared = shared_seeds(seeds.clone(), part, nightly, replay);
    let slow_index = if let Some(shared) = shared {
        let mut slow = all.iter().enumerate().filter(|(_, (name, _, _))| *name == "thread_both");
        let (index, (name, exe, _)) = slow.next().ok_or("thread_both が無い")?;
        if slow.next().is_some() {
            return Err("thread_both が重複している".to_owned());
        }
        if !shared.is_empty() {
            fixture(index, name, exe, shared, trace)?;
        }
        Some(index)
    } else {
        None
    };
    for (index, (name, exe, _)) in all.iter().enumerate().skip(part).step_by(PARTS) {
        if Some(index) != slow_index {
            fixture(index, name, exe, seeds.clone(), trace)?;
        }
    }
    Ok(())
}

#[test]
fn shared_seeds_are_covered_once_in_order() {
    for seeds in [0..0, 0..1, 0..6, 0..1000, 42..43, u64::MAX.saturating_sub(11)..u64::MAX] {
        let actual: Vec<_> = (0..PARTS).flat_map(|part| seed_part(seeds.clone(), part)).collect();
        assert_eq!(actual, seeds.collect::<Vec<_>>());
    }
    let whole = 0..u64::MAX;
    let ranges: Vec<_> = (0..PARTS).map(|part| seed_part(whole.clone(), part)).collect();
    assert_eq!(ranges.first().unwrap().start, whole.start);
    assert_eq!(ranges.last().unwrap().end, whole.end);
    assert!(ranges.windows(2).all(|pair| pair[0].end == pair[1].start));
}

#[test]
fn only_full_nightly_exploration_shares_seeds() {
    for part in 0..PARTS {
        assert_eq!(shared_seeds(0..6, part, false, false), None);
        assert_eq!(shared_seeds(42..43, part, false, true), None);
        assert_eq!(shared_seeds(42..43, part, true, true), None);
        assert_eq!(shared_seeds(0..1000, part, true, false), Some(seed_part(0..1000, part)));
    }
}

macro_rules! parts {
    ($($name:ident: $part:literal),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_eq!(holds($part), Ok(()));
            }
        )*
    };
}

parts!(dynamic_0: 0, dynamic_1: 1, dynamic_2: 2, dynamic_3: 3);
