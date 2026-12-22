//! 週次の長い検査: fuzz の全ての対象と変異試験が週次のジョブで走り、全ての shard の結果が揃い、
//! 結果が Issue になること。

use crate::{Repo, Report};

/// 週次のジョブ。
pub(crate) const WEEKLY: &str = ".github/workflows/weekly.yml";
/// fuzz の対象の表。
pub(crate) const FUZZ_MANIFEST: &str = "fuzz/Cargo.toml";
/// 変異試験の設定。
pub(crate) const MUTANTS: &str = ".cargo/mutants.toml";
/// 変異させる製品のコード。
/// 週次のジョブが走らせる段。
const STEPS: [&str; 4] = ["run: scripts/ci/arm64-oracle.sh ${{ github.run_id }}", "run: scripts/ci/fuzz.sh ${{ matrix.target }}", "run: scripts/ci/mutants.sh ${{ matrix.shard }}", "run: scripts/ci/weekly-report.sh"];
/// 変異試験の一つの shard。
const MUTANTS_SH: &str = "scripts/ci/mutants.sh";
/// 週次の報告。
const REPORT_SH: &str = "scripts/ci/weekly-report.sh";

/// fuzz/Cargo.toml の [[bin]] の名前と道筋。
fn targets(manifest: &str) -> Vec<(String, String, usize)> {
    let mut found = Vec::new();
    let mut name = None;
    for (at, line) in manifest.lines().enumerate() {
        let value = |key: &str| line.strip_prefix(key).map(|rest| rest.trim().trim_matches('"').to_owned());
        if line == "[[bin]]" {
            name = None;
        } else if let Some(value) = value("name = ") {
            name = Some(value);
        } else if let (Some(path), Some(current)) = (value("path = "), name.as_ref()) {
            found.push((current.clone(), path, at.saturating_add(1)));
        }
    }
    found
}

/// wasm32 でだけ作る製品の crate (中身は `#[cfg(target_family = "wasm")]`)。
const WASM_ONLY: [&str; 1] = ["crates/sake-node/src/"];

/// 週次のジョブが fuzz の全ての対象と変異試験を走らせ、結果を Issue にする。
pub fn weekly_checks(repo: &Repo, report: &mut Report) {
    let weekly = repo.text(WEEKLY).replace("\r\n", "\n");
    if !weekly.contains("\n  schedule:\n") || !weekly.contains("    - cron: ") {
        report.add(WEEKLY, 1, "週次のジョブに schedule (cron) が無い");
    }
    for step in STEPS {
        if !weekly.contains(step) {
            report.add(WEEKLY, 1, format!("週次のジョブに `{step}` の段が無い"));
        }
    }
    let matrix = weekly.lines().find_map(|line| line.trim().strip_prefix("target: [")).and_then(|rest| rest.strip_suffix(']')).unwrap_or("");
    let listed: Vec<&str> = matrix.split(',').map(str::trim).filter(|name| !name.is_empty()).collect();
    let fuzz = targets(repo.text(FUZZ_MANIFEST));
    if fuzz.is_empty() {
        report.add(FUZZ_MANIFEST, 1, "fuzz の対象 ([[bin]]) が無い");
    }
    for (name, path, line) in &fuzz {
        if !repo.has(&format!("fuzz/{path}")) {
            report.add(FUZZ_MANIFEST, *line, format!("fuzz の対象 {name} のファイル fuzz/{path} が無い"));
        }
        if !listed.contains(&name.as_str()) {
            report.add(WEEKLY, 1, format!("fuzz の対象 {name} が週次のジョブの matrix.target に無い"));
        }
    }
    for name in &listed {
        if !fuzz.iter().any(|(known, _, _)| known == name) {
            report.add(WEEKLY, 1, format!("週次のジョブの matrix.target の {name} は fuzz/Cargo.toml に無い"));
        }
    }
    shard_manifest(repo, report);
    let mutants = repo.text(MUTANTS);
    // 製品の crate (契約を求める範囲と同じ) は全て変異させる。wasm32 でだけ作る crate は除く: ネイティブの
    // ビルドに中身が入らず、試験は前もって作った wasm を動かすので、cargo-mutants の変異が試験に届かない。
    for prefix in crate::contract::SCOPE {
        let product = format!("{prefix}**/*.rs");
        let examined = mutants.lines().any(|line| line.starts_with("examine_globs = ") && line.contains(&format!("\"{product}\"")));
        let wasm_only = WASM_ONLY.contains(prefix);
        if examined == wasm_only {
            let why = if wasm_only { "wasm32 でだけ作る crate を変異させる (変異が試験に届かず、全て生き残る)" } else { "変異させない" };
            report.add(MUTANTS, 1, format!("変異試験が {product} を{why} (examine_globs)"));
        }
    }
}

/// 変異試験の shard の数は、matrix の shard の数・mutants.sh へ渡す数・報告へ渡す数で同じで、
/// 各 shard は manifest を残し、報告は全ての manifest と試した変異の数とジョブの結果を確かめる
/// (欠けた・空の結果を「何も無い」としない)。
fn shard_manifest(repo: &Repo, report: &mut Report) {
    let weekly = repo.text(WEEKLY).replace("\r\n", "\n");
    let shards = weekly.lines().find_map(|line| line.trim().strip_prefix("shard: [")).and_then(|rest| rest.strip_suffix(']')).map_or(0, |list| list.split(',').filter(|item| !item.trim().is_empty()).count());
    for (step, what) in [(format!("run: {MUTANTS_SH} ${{{{ matrix.shard }}}} {shards}"), "mutants.sh"), (format!("run: {REPORT_SH} reports {shards}"), "weekly-report.sh")] {
        if shards == 0 || !weekly.contains(&step) {
            report.add(WEEKLY, 1, format!("{what} へ matrix の shard の数 ({shards}) を渡していない (`{step}`)"));
        }
    }
    for (needle, why) in [("            mutants.out/manifest.txt\n", "shard の manifest を成果物に残していない"), ("          MUTANTS_RESULT: ${{ needs.mutants.result }}\n", "報告へ変異試験のジョブの結果を渡していない"), ("          ARM64_RESULT: ${{ needs.arm64.result }}\n", "報告へ Arm の公式のモデルとの突き合わせの結果を渡していない")] {
        if !weekly.contains(needle) {
            report.add(WEEKLY, 1, why);
        }
    }
    if !repo.text(MUTANTS_SH).contains("echo \"$shard $count $tested\" > mutants.out/manifest.txt") {
        report.add(MUTANTS_SH, 1, "shard が manifest (番号、shard の数、試した変異の数) を残していない");
    }
    let script = repo.text(REPORT_SH);
    for (needle, why) in [
        ("        missing=\"$missing $shard\"", "報告が欠けた shard を数えていない"),
        ("[ -z \"$missing\" ] && [ \"$tested\" -gt 0 ] && [ \"$fuzz\" = success ] && [ \"$mutants\" = success ]", "報告が、欠けた shard・空の結果・ジョブの失敗を「何も無い」としている"),
        ("[ \"$arm64\" = success ]; then", "報告が Arm の公式のモデルとの違いを「何も無い」としている"),
        ("fuzz=${FUZZ_RESULT:?", "報告が fuzz のジョブの結果の無いことを成功としている"),
    ] {
        if !script.contains(needle) {
            report.add(REPORT_SH, 1, why);
        }
    }
}

/// 自己試験: 週次のジョブの対象・報告・予定・変異試験の範囲を一つずつ崩す。
pub(crate) const BREAKS: [fn(&mut Repo); 11] = [
    |repo| repo.edit(WEEKLY, |text| text.replace("run: scripts/ci/arm64-oracle.sh", "run: true")),
    |repo| repo.edit(WEEKLY, |text| text.replace("needs.arm64.result", "needs.fuzz.result")),
    |repo| repo.edit(REPORT_SH, |text| text.replace(" && [ \"$arm64\" = success ]", "")),
    |repo| repo.edit(WEEKLY, |text| text.replace("target: [decode, pe, gate]", "target: [decode, gate]")),
    |repo| repo.append(FUZZ_MANIFEST, "[[bin]]\nname = \"extra\"\npath = \"fuzz_targets/extra.rs\""),
    |repo| repo.edit(WEEKLY, |text| text.replace("run: scripts/ci/weekly-report.sh", "run: true")),
    |repo| repo.edit(WEEKLY, |text| text.replace("  schedule:\n", "  push:\n")),
    |repo| repo.edit(MUTANTS, |text| text.replace("\"crates/sake-guestmem/src/**/*.rs\", ", "")),
    |repo| repo.edit(MUTANTS, |text| text.replace("\"crates/sake-jit/src/**/*.rs\", ", "\"crates/sake-jit/src/**/*.rs\", \"crates/sake-node/src/**/*.rs\", ")),
    |repo| repo.edit(WEEKLY, |text| text.replace(&["weekly-report.sh rep", "orts 16"].concat(), "weekly-report.sh reports 15")),
    |repo| repo.edit("scripts/ci/weekly-report.sh", |text| text.replace(&["[ -z \"$miss", "ing\" ] && "].concat(), "")),
];

/// 規則。
pub(crate) const RULE: crate::Rule = crate::Rule {
    id: "weekly-checks",
    kind: crate::Kind::Structure,
    about: "週次のジョブが fuzz の全ての対象と製品のコードの変異試験を走らせ、結果を Issue にする",
    check: weekly_checks,
    breaks: &BREAKS,
};
