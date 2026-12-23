//! 実行の寿命の約束: 実行ごとに識別が違い、どの終わり方でもホストの資源を返す。
//!
//! - kome の実行の識別 (`InstanceId::new`) を作るのは、ホストの数え手 (`host::Runs`) と、記録の
//!   識別を返す再生 (`trace/replayer.rs`・`trace/scripted.rs`) だけ。実行統括が固定の識別を
//!   使うと、同じホストで続けた実行が前の実行の要求の終端を取り違える。
//! - 実行統括の `stop` は互換層を受け取り、ホストの資源を返す (`release_host`)。プロセスの終了
//!   (`process_exited`) も同じ所を通る。

use crate::{Repo, Report, syntax};

/// 識別を作ってよいファイル。
const MINTS: [&str; 3] = ["crates/sake-core/src/host.rs", "crates/sake/src/trace/replayer.rs", "crates/sake/src/trace/scripted.rs"];
/// 製品のコード。
const PRODUCT: [&str; 3] = ["crates/sake/src/", "crates/sake-core/src/", "crates/sake-node/src/"];
/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";
/// プロセスの終了。
const CALLS_RS: &str = "crates/sake/src/win/calls.rs";

/// 実行統括の `stop` が互換層 (`&mut Windows`) を受け取り、本体で `release_host` を呼ぶか。
fn stop_releases(repo: &Repo, report: &mut Report) -> bool {
    syntax::functions(RUN_RS, repo.text(RUN_RS), "stop", report).iter().any(|stop| stop.inputs.iter().any(|input| input == "& mut Windows") && stop.calls.contains("release_host"))
}

/// 識別は決まった所だけが作り、終わり方に依らずホストの資源を返す。構文木で見る (コメントの中の
/// 語を呼び出しと数えない。`use kome::InstanceId as Run` の別名も解く)。
pub fn run_lifetime(repo: &Repo, report: &mut Report) {
    for prefix in PRODUCT {
        for (path, text) in repo.under(prefix, ".rs") {
            if MINTS.contains(&path) {
                continue;
            }
            let Some(facts) = syntax::facts(path, text, report) else { continue };
            let mut lines: Vec<usize> = facts.paths.iter().filter(|(_, used)| used == "InstanceId::new" || used.ends_with("::InstanceId::new")).map(|(line, _)| *line).collect();
            lines.dedup();
            for line in lines {
                report.add(path, line, "実行の識別を固定の値で作っている (ホストの Control::begin を使う)");
            }
        }
    }
    let begins = syntax::functions(MINTS[0], repo.text(MINTS[0]), "begin", report);
    if !begins.iter().any(|begin| begin.inputs.is_empty() && begin.output == "InstanceId") {
        report.add(MINTS[0], 1, "ホストの Control に実行の識別を返す begin が無い");
    }
    if !stop_releases(repo, report) {
        report.add(RUN_RS, 1, "実行統括の stop が互換層を受け取ってホストの資源を返していない (release_host)");
    }
    if !syntax::functions(CALLS_RS, repo.text(CALLS_RS), "process_exited", report).iter().any(|exited| exited.calls.contains("release_host")) {
        report.add(CALLS_RS, 1, "プロセスの終了がホストの資源を返していない (release_host)");
    }
}

/// 自己試験: 実行統括が固定の識別を使う。
pub(crate) fn fixed_instance(repo: &mut Repo) {
    repo.append(RUN_RS, "const INSTANCE: kome::InstanceId = kome::InstanceId::new(1);\n");
}

/// 自己試験: stop が資源を返さない。
pub(crate) fn stop_without_release(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replace("        win.release_host(&mut self.env());\n", ""));
}

/// 自己試験: プロセスの終了が資源を返さない。
pub(crate) fn exit_without_release(repo: &mut Repo) {
    repo.edit(CALLS_RS, |text| text.replace("        self.release_host(env);\n", "        self.core.files.close_all(env.storage);\n"));
}

/// 自己試験: stop の資源を返す呼び出しをコメントにする (語はコメントに残る)。
pub(crate) fn release_in_comment(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replace("        win.release_host(&mut self.env());\n", "        // win.release_host(&mut self.env());\n"));
}

/// 自己試験: 識別の型を別名で use して固定の識別を作る。
pub(crate) fn aliased_instance(repo: &mut Repo) {
    repo.append(RUN_RS, "use kome::InstanceId as Run;\nconst INSTANCE: Run = Run::new(1);\n");
}

/// 自己試験: プロセスの終了の資源を返す呼び出しを文字列にする。
pub(crate) fn release_in_string(repo: &mut Repo) {
    repo.edit(CALLS_RS, |text| text.replace("        self.release_host(env);\n", "        let _ = \"self.release_host(env)\";\n"));
}
