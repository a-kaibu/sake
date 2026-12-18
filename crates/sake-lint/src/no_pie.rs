//! wasmi を使う実行ファイルの link の形の約束。
//!
//! - PIE の実行ファイルは起動のたびに動的リンカが絶対番地を全て直す (`sake bench` で約 2.4 万個、約 31 万命令。wasmi の
//!   simd 機能だけで約 4 千個)。wasmi を (architecture.toml の依存をたどって) 使う crate の実行ファイルは build script で `no_pie::link_without_pie()` を
//!   呼び、Linux の x86-64 では non-PIE で link する。外すと全ての場面の一度だけの費用が戻る (bins-call)。
//! - `-no-pie` は `rustc-link-arg-bins` で実行ファイルにだけ付ける。`rustc-link-arg` にすると試験の実行ファイルや
//!   共有ライブラリの link にも付いて、`-shared` との組で link できない (bins-only)。
//! - 対象は Linux の x86-64 だけ。wasm32 (sake-node) や macOS (PIE しか許さない) に付けると link できない (target)。

use crate::{Repo, Report, Rule};

const NO_PIE: &str = "crates/sake-cli/build/no_pie.rs";
/// 計測する実行ファイル (`sake`) の build script。
const CLI_BUILD: &str = "crates/sake-cli/build.rs";
/// build script の中の呼び出し。
const CALL: &str = "    no_pie::link_without_pie();\n";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 2] = [
    (NO_PIE, "    if target(\"CARGO_CFG_TARGET_OS\") == \"linux\" && target(\"CARGO_CFG_TARGET_ARCH\") == \"x86_64\" {\n        println!(\"cargo::rustc-link-arg-bins=-no-pie\");\n    }", "Linux の x86-64 以外にも -no-pie を付けて link できないか、実行ファイル以外の link にも付く (target, bins-only)"),
    (NO_PIE, "pub fn link_without_pie() {", "build script から呼ぶ関数が無い (bins-call)"),
];

/// `name` の component が architecture.toml の依存をたどって wasmi (sake-wasmi か wasmi) に届くか。
fn reaches_wasmi(components: &[crate::arch::Component], name: &str) -> bool {
    let mut seen: Vec<&str> = Vec::new();
    let mut todo = vec![name];
    while let Some(next) = todo.pop() {
        if next == "wasmi" || next == "sake-wasmi" {
            return true;
        }
        if seen.contains(&next) {
            continue;
        }
        seen.push(next);
        if let Some(component) = components.iter().find(|component| component.name == next) {
            todo.extend(component.dependencies.iter().map(String::as_str));
        }
    }
    false
}

/// wasmi を (依存をたどって) 使う crate の実行ファイルが non-PIE で link される。
fn no_pie(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    let components = crate::arch::components(repo, report);
    for component in components.iter().filter(|component| reaches_wasmi(&components, &component.name)) {
        let krate = component.root();
        if !repo.has(&format!("{krate}src/main.rs")) {
            continue;
        }
        let build = format!("{krate}build.rs");
        if !repo.has(&build) || !repo.text(&build).replace("\r\n", "\n").contains(CALL) {
            report.add(&format!("{krate}Cargo.toml"), 1, format!("wasmi を使う実行ファイルなのに {build} が `no_pie::link_without_pie()` を呼ばない: 起動のたびに動的リンカが約 2.4 万個の番地を直す (bins-call)"));
        }
    }
    for (path, text) in repo.under("crates/", "build.rs") {
        for (line, content) in (1usize..).zip(text.lines()) {
            if content.contains(&["rustc-link-arg", "=-no-pie"].concat()) {
                report.add(path, line, "`-no-pie` を実行ファイル以外の link にも付けている: 試験や共有ライブラリの link が壊れる。`rustc-link-arg-bins` にする (bins-only)");
            }
        }
    }
}

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 4] = [uncalled, every_link, every_target, no_build_script];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "no-pie",
    kind: crate::Kind::Pin,
    about: "wasmi を使う実行ファイルは build script の no_pie::link_without_pie で Linux の x86-64 だけ non-PIE で link し (起動の再配置を無くす)、-no-pie は rustc-link-arg-bins で実行ファイルにだけ付ける",
    check: no_pie,
    breaks: &BREAKS,
};

/// 自己試験: `sake` の build script が呼ばない (wasmi は sake-prof・sake-bench を通して使う)。
fn uncalled(repo: &mut Repo) {
    repo.edit(CLI_BUILD, |text| text.replace(CALL, ""));
}

/// 自己試験: 全ての link に付ける。
fn every_link(repo: &mut Repo) {
    repo.edit(NO_PIE, |text| text.replace(&["rustc-link-arg-", "bins=-no-pie"].concat(), &["rustc-link-", "arg=-no-pie"].concat()));
}

/// 自己試験: 対象の OS を確かめない。
fn every_target(repo: &mut Repo) {
    repo.edit(NO_PIE, |text| text.replace(&["target(\"CARGO_CFG_TARGET_OS\") == ", "\"linux\" && "].concat(), ""));
}

/// 自己試験: `sake` の build script が無い。
fn no_build_script(repo: &mut Repo) {
    repo.remove(CLI_BUILD);
}
