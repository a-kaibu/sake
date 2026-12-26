//! Mac のゲストの決定的シミュレーション試験 (docs/dst.md): 種で決めた世界 (sake-dst-unix) で、macOS の答えのある動的リンクの
//! 実行ファイル (kikizake の組 dynamic) を全て動かす。

#[cfg(test)]
#[path = "common/start.rs"]
mod start;

use sake_core::exec::Reference;
use sake_dst_unix::{Faulty, Invariance, Plan, Ran, explore};
use sake_files::store::InMemory;
use sake_files::{Files, Path};
use sake_mac::end::End;
use sake_mac::run::{Options, run};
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

/// 組の実行ファイルのうち、`part` 番目の分を全て確かめる。
fn holds(part: usize) -> Result<(), String> {
    let all = sake_testkit::mac::dynamic_files()?;
    let seeds = sake_dst::seeds(SEEDS)?;
    for (name, exe, _) in all.iter().skip(part).step_by(PARTS) {
        explore(seeds.clone(), Invariance::Schedule, |plan| execute(exe, plan)).map_err(|failure| format!("{name} (SAKE_DST_SEED={} で再現): {failure}", failure.seed))?;
    }
    Ok(())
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
