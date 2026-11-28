//! 実行の寿命の約束: 実行ごとに識別が違い、どの終わり方でもホストの資源を返す。
//!
//! - kome の実行の識別 (`InstanceId::new`) を作るのは、ホストの数え手 (`host::Runs`) と、記録の
//!   識別を返す再生 (`trace/replayer.rs`・`trace/scripted.rs`) だけ。実行統括が固定の識別を
//!   使うと、同じホストで続けた実行が前の実行の要求の終端を取り違える。
//! - 実行統括の `stop` は互換層を受け取り、ホストの資源を返す (`release_host`)。プロセスの終了
//!   (`process_exited`) も同じ所を通る。

use crate::{Repo, Report};

/// 識別を作ってよいファイル。
const MINTS: [&str; 3] = ["crates/sake/src/host/mod.rs", "crates/sake/src/trace/replayer.rs", "crates/sake/src/trace/scripted.rs"];
/// 製品のコード。
const PRODUCT: [&str; 2] = ["crates/sake/src/", "crates/sake-node/src/"];
/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";
/// プロセスの終了。
const CALLS_RS: &str = "crates/sake/src/win/calls.rs";

/// 関数 `name` の本体 (次の `fn ` の手前まで)。
fn body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(name)?;
    let rest = text.get(start..)?;
    let end = rest.get(1..).and_then(|tail| tail.find("    fn ").or_else(|| tail.find("    pub fn ")).or_else(|| tail.find("    pub(crate) fn "))).map_or(rest.len(), |end| end.saturating_add(1));
    rest.get(..end)
}

/// 識別は決まった所だけが作り、終わり方に依らずホストの資源を返す。
pub fn run_lifetime(repo: &Repo, report: &mut Report) {
    for prefix in PRODUCT {
        for (path, text) in repo.under(prefix, ".rs") {
            if MINTS.contains(&path) {
                continue;
            }
            for (at, line) in text.lines().enumerate() {
                if line.contains("InstanceId::new(") {
                    report.add(path, at.saturating_add(1), "実行の識別を固定の値で作っている (ホストの Control::begin を使う)");
                }
            }
        }
    }
    if !repo.text(MINTS[0]).contains("fn begin(&mut self) -> InstanceId;") {
        report.add(MINTS[0], 1, "ホストの Control に実行の識別を返す begin が無い");
    }
    match body(repo.text(RUN_RS), "pub(crate) fn stop(") {
        Some(stop) if stop.contains("win: &mut Windows") && stop.contains("release_host(") => {}
        Some(_) | None => report.add(RUN_RS, 1, "実行統括の stop が互換層を受け取ってホストの資源を返していない (release_host)"),
    }
    match body(repo.text(CALLS_RS), "pub fn process_exited(") {
        Some(exited) if exited.contains("release_host(") => {}
        Some(_) | None => report.add(CALLS_RS, 1, "プロセスの終了がホストの資源を返していない (release_host)"),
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
    repo.edit(CALLS_RS, |text| text.replace("        self.release_host(env);\n", "        self.files.close_all(env.storage);\n"));
}
