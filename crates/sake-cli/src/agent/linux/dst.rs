//! `sake agent` で Linux の GUI アプリを操作する一続きの決定的シミュレーション試験 (docs/dst.md)。種で決めた世界
//! (sake-dst-unix) で、ゲストと X サーバーと命令の受け口を一緒に動かす。

use sake_dst_unix::{Faulty, Invariance, Plan, Ran, explore};
use sake_files::Reading;
use sake_files::store::InMemory;
use sake_linux::disk::{Disk, Executable};
use sake_linux::end::End;
use sake_linux::run::Options;
use sake_process::abort::Abort;
use sake_testkit::linux::XWINDOW;

use super::{Ended, IDENTITY, start};
use crate::agent::serve;

/// PR で確かめる種の数。毎朝の CI は環境変数 `SAKE_DST_SEEDS` で増やす。
const SEEDS: u64 = 6;
/// 一つの実行の命令の数の上限。失敗の後で終わらなくなるゲストも、ここで終わる。
const STEP_LIMIT: u64 = 20_000_000;
/// 順番の区切りと kome の区切りの、最も細かい命令の数。
const FINEST: u64 = 16;
/// 欄に打って挨拶させ、終わらせる命令の列。
const COMMANDS: &[u8] = b"click \"Name\"\ntype Kota\nclick button \"Greet\"\nclick button \"Quit\"\n";

/// 終わり方は、エージェントの答えた全て (画面の木の並びと終わり方の一行)。
fn run(plan: &Plan) -> Result<Ran<String, Disk<Faulty<InMemory>>>, String> {
    let plan = &Plan { slice: plan.slice.map(|slice| slice.max(FINEST)), quantum: plan.quantum.map(|quantum| quantum.max(FINEST)), ..plan.clone() };
    let mut host = plan.host();
    let (store, arm) = plan.files();
    let program = Executable { name: c"guest", contents: XWINDOW };
    let mut disk = Disk::new(IDENTITY, 0o755, Reading::Relative, store, plan.wall, program).map_err(|error| format!("始めのファイルを置けない: {error:?}"))?;
    let defaults = Options::default();
    let options = Options { step_limit: STEP_LIMIT, limits: plan.limits(defaults.limits), slice: plan.slice.unwrap_or(defaults.slice), ..defaults };
    let mut answers = Vec::new();
    let words = [c"guest".to_owned()];
    let ended = {
        let started = start(&mut host, &mut disk, &words, options)?;
        arm.arm();
        serve(started, COMMANDS, &mut answers).map_err(|error| format!("答えを書けない: {error}"))?
    };
    let broken = matches!(ended.as_deref(), Some(Ended::Guest(End::Aborted(Abort::Broken(_)))));
    let (now, out, err) = host.seen();
    let end = String::from_utf8(answers).map_err(|error| format!("答えが UTF-8 でない: {error}"))?;
    // (命令の数は時刻に入る)
    Ok(Ran { end, broken, steps: 0, now, out, err, files: disk })
}

/// 失敗の無い世界では挨拶を出して終了コード 42 で終わり、どの世界でも画面の木の並びは順番の区切りに依らない。
#[test]
fn the_agent_greets_and_quits_in_every_world() {
    let base = run(&Plan::default()).unwrap();
    assert!(base.end.contains("drawn \"hello Kota\"") && base.end.ends_with("exited 42\n.\n"), "{}", base.end);
    assert_eq!(base.out, b"hello Kota\n");
    let found = explore(sake_dst::seeds(SEEDS).unwrap(), Invariance::Schedule, run);
    assert!(found.is_ok(), "{}", found.map_or_else(|failure| format!("SAKE_DST_SEED={} で再現: {failure}", failure.seed), |()| String::new()));
}
