//! 途中で保存した実行を、別のプロセスで続ける。

use std::path::{Path, PathBuf};
use std::process::Command;
use crate::common::{number, repository, run_args, wasm};
use kome::Instant;
use sake::end::End;
use sake::host::Clock;
use sake::run::{Options, Outcome, Reference, Slice, Wait};
use sake::session::{Advanced, Flow, Started};
use sake_windows::Session;
use sake_host_native::NativeHost;
use sake_testkit::{HEADLESS, HEADLESS_EXIT, HEADLESS_GOLDEN};
use crate::tools::*;

/// `exe` を Node で `at` 命令まで動かして保存したときの、標準出力と保存のファイル。`save` は保存する実行の指定。
fn saved_on_node(dir: &Path, exe: &str, at: u64, save: &[&str]) -> (Vec<u8>, PathBuf) {
    let file = dir.join("node.save");
    let output = Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(exe)).arg(dir).args(save).arg("--save").arg(&file).arg(at.to_string()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    (output.stdout, file)
}

/// Node で途中まで動かした実行の全体を保存し、別のプロセスの Node (実行器を替える) とネイティブのホストで続けても、出力、終了コード、命令の数は
/// 続けて動かした実行と同じ。
#[test]
fn a_run_saved_on_node_goes_on_in_another_process() {
    let dir = guests("saved");
    let whole = run(&dir, "headless.exe", false);
    let steps = number(&whole.metrics, "steps");
    let exit = i32::try_from(HEADLESS_EXIT).unwrap();
    for (save, reference) in [(&[][..], true), (&["--reference"][..], false)] {
        let (before, _) = saved_on_node(&dir, "headless.exe", steps / 2, save);
        let after = run_args(&dir, "node.save", reference, &["--open"]);
        assert_eq!(after.code, Some(exit));
        assert!(!before.is_empty() && !after.stdout.is_empty());
        assert_eq!(String::from_utf8_lossy(&[before, after.stdout].concat()), String::from_utf8_lossy(HEADLESS_GOLDEN));
        assert_eq!(number(&after.metrics, "steps"), steps);
    }
    let (_, file) = saved_on_node(&dir, "headless.exe", steps / 2, &[]);
    let native = Session::open(NativeHost::new(dir.clone()), Reference, &std::fs::read(file).unwrap(), &[], Flow::default()).map_err(|(error, _)| error).unwrap();
    let outcome = finished(native);
    assert_eq!((outcome.end, outcome.steps), (End::Exited { code: HEADLESS_EXIT, exception: None }, steps));
}

/// `session` を終わるまで動かした結果。
fn finished(mut session: Session<NativeHost, Reference>) -> Outcome {
    loop {
        while session.output().is_some() {}
        match session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) {
            Advanced::Paused(paused, _) => session = paused,
            Advanced::Ended(ended) => return ended.outcome,
        }
    }
}

/// ネイティブのホストの一時間目に保存した実行を Node で続けると、時計は一時間目から進む (戻らず、そこまで眠りもしない)。
#[test]
fn a_native_run_goes_on_on_node_from_its_saved_time() {
    let dir = guests("saved-native");
    let hour = Instant::from_nanos(3_600_000_000_000);
    let mut host = NativeHost::new(dir.clone()).with_virtual_clock();
    host.sleep_until(hour);
    let Started::Running(session) = Session::start(host, Reference, HEADLESS, Options::default(), Flow::default()) else { panic!("起動で終わった") };
    let Advanced::Paused(mut session, _) = session.advance(Slice { steps: 50_000, wait: Wait::Sleep }) else { panic!("保存する前に終わった") };
    while session.output().is_some() {}
    std::fs::write(dir.join("native.save"), session.save().unwrap()).unwrap();
    let steps = finished(session).steps;
    let after = run_args(&dir, "native.save", false, &["--open"]);
    assert_eq!(after.code, Some(i32::try_from(HEADLESS_EXIT).unwrap()));
    assert_eq!(number(&after.metrics, "steps"), steps);
    let time = number(&after.metrics, "time_ns");
    assert!((hour.nanos()..2 * hour.nanos()).contains(&time), "{time}");
}

/// 保存する所より前に終わる実行と、保存でないファイルは、理由を告げて断る。
#[test]
fn a_run_that_ends_before_the_save_is_refused_on_node() {
    let dir = guests("unsaved");
    let run = |arguments: &[&str]| Command::new("node").arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join("headless.exe")).arg(&dir).args(arguments).output().unwrap();
    let file = dir.join("never.save");
    let early = run(&["--save", file.to_str().unwrap(), "1000000000000", "--steps", "5000000000"]);
    assert!(!early.status.success() && !file.exists());
    assert!(String::from_utf8_lossy(&early.stderr).contains("error ended Exited"), "{}", String::from_utf8_lossy(&early.stderr));
    let other = run(&["--open"]);
    assert!(!other.status.success());
    assert!(String::from_utf8_lossy(&other.stderr).contains("error open State"), "{}", String::from_utf8_lossy(&other.stderr));
}
