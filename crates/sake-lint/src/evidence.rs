//! 証拠の表: Kani の証明の一覧 (docs/proofs.tsv) と、Windows 実機と比べるゲストの一覧。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

/// Kani の証明。
pub(crate) const PROOFS_RS: &str = "crates/sake-cpu/src/proofs.rs";
/// 証明の検証条件と範囲の表。
pub(crate) const PROOFS_TSV: &str = "docs/proofs.tsv";

/// 証明の範囲と照合の自己試験。
pub(crate) const PROOFS_RULE: Rule = Rule {
    id: "proofs-listed",
    kind: crate::Kind::Ledger,
    about: "Kani の証明と docs/proofs.tsv (検証条件と範囲) が一致する",
    check: proofs_listed,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/gdi32/proofs.rs", "#[kani::proof]\nfn unlisted_gdi_proof() {}"),
        |repo| repo.append(PROOFS_RS, "#[kani::proof]\nfn another() {}"),
        |repo| repo.edit(PROOFS_TSV, |text| text.lines().skip(1).map(|line| format!("{line}\n")).collect()),
    ],
};

/// 全ての証明が表にあり、表の全ての行が証明を指す。
pub(crate) fn proofs_listed(repo: &Repo, report: &mut Report) {
    let mut proofs = BTreeSet::new();
    for (path, text) in repo.under("crates/", "/proofs.rs") {
        let mut marked = false;
        for line in text.lines() {
            if line.trim() == "#[kani::proof]" {
                marked = true;
            } else if marked && let Some(rest) = line.strip_prefix("fn ") {
                let name = rest.split('(').next().unwrap_or("");
                if !proofs.insert(name.to_owned()) {
                    report.add(path, 1, format!("証明の名前が重複している: {name}"));
                }
                marked = false;
            }
        }
    }
    let listed: BTreeSet<String> =
        repo.text(PROOFS_TSV).lines().filter(|line| !line.starts_with('#') && !line.is_empty()).map(|line| line.split('\t').next().unwrap_or("").to_owned()).collect();
    if proofs.is_empty() {
        report.add(PROOFS_RS, 1, "証明が一つも無い");
    }
    for name in proofs.difference(&listed) {
        report.add(PROOFS_TSV, 1, format!("証明 {name} の検証条件と範囲が無い"));
    }
    for name in listed.difference(&proofs) {
        report.add(PROOFS_TSV, 1, format!("{name} という証明は無い"));
    }
}

const WINDOWS_SH: &str = "scripts/ci/windows.sh";

/// Bash では後の代入が有効になる。検査した一覧が上書きされないよう、定義は一度だけにする。
fn windows_array<'a>(repo: &'a Repo, report: &mut Report, declaration: &str) -> &'a str {
    let name = declaration.strip_prefix("declare -A ").unwrap_or(declaration);
    let mut values = None;
    for (at, line) in repo.text(WINDOWS_SH).lines().enumerate() {
        let Some((key, array)) = line.trim().split_once("=(") else {
            continue;
        };
        if key != declaration && key != name {
            continue;
        }
        if key != declaration {
            report.add(WINDOWS_SH, at.saturating_add(1), format!("{name} は {declaration}=(...) で定義する"));
        }
        if values.replace(array.trim_end_matches(')')).is_some() {
            report.add(WINDOWS_SH, at.saturating_add(1), format!("{name} の定義が重複している"));
        }
    }
    values.unwrap_or_default()
}

/// 全ての golden が Windows 実機の比較の一覧にある。
pub(crate) fn golden_on_windows(repo: &Repo, report: &mut Report) {
    if !repo.text(crate::rules::CI).contains(&format!("run: {WINDOWS_SH}")) {
        report.add(crate::rules::CI, 1, format!("CI の Windows のジョブが {WINDOWS_SH} を走らせていない"));
    }
    let listed: Vec<&str> = windows_array(repo, report, "guests").split_whitespace().collect();
    let goldens: Vec<&str> = repo.under("guest/", ".golden").map(|(path, _)| path).collect();
    if goldens.is_empty() {
        report.add("guest", 1, "Windows 実機の出力 (*.golden) が一つも無い");
    }
    for golden in goldens {
        let name = golden.strip_prefix("guest/").and_then(|name| name.strip_suffix(".golden")).unwrap_or(golden);
        if !listed.contains(&name) {
            report.add(golden, 1, format!("{WINDOWS_SH} の guests=(...) に無く、実機の出力と比べていない"));
        }
    }
    let options = windows_array(repo, report, "declare -A options");
    for name in TRANSLATED_RS.iter().flat_map(|path| western_scenarios(repo.text(path))) {
        if !options.contains(&format!("[{name}]=\"--codepage 1252\"")) {
            report.add(WINDOWS_SH, 1, format!("{name} は cargo test で 1252 の設定で動かすが、sake (実ホスト) の options に --codepage 1252 が無い"));
        }
    }
    // Windows 実機 (CI) は、前の実行のプロセスが最後の入力を受けていると SetForegroundWindow を拒む (0)。
    // CI の順で前に入力を送るゲストがあれば、前面を確かめるゲストは先に入力を送ってこのプロセスが最後の入力を
    // 受けたことにする。
    let mut earlier_input = false;
    for name in &listed {
        let path = format!("guest/{name}.c");
        let text = repo.text(&path);
        let mut sent = false;
        for (at, line) in text.lines().enumerate() {
            sent |= line.contains("take_last_input()") || line.contains("key(VK_SHIFT)");
            if earlier_input && !sent && line.contains("SetForegroundWindow(") && line.trim_start().starts_with("line(") {
                report.add(&path, at.saturating_add(1), "CI の順で前のゲストが入力を送るのに、前面を確かめる前に入力を送っていない (take_last_input)。Windows 実機は 0 を返す");
            }
        }
        earlier_input |= text.contains("SendInput(") || text.contains("take_last_input()");
    }
    let written = repo.text(GUEST_BIN);
    for name in listed {
        if !written.contains(&format!("(\"{name}.exe\", sake_testkit::")) {
            report.add(GUEST_BIN, 1, format!("{WINDOWS_SH} が実機で動かす {name}.exe を書き出していない"));
        }
    }
}

/// 縦断シナリオの翻訳した実行の試験。
pub(crate) const TRANSLATED_RS: [&str; 2] = ["crates/sake/tests/translated.rs", "crates/sake/tests/translated_api.rs"];

/// 翻訳した実行で 1252 の設定 (`CodePage::Western`) を使うシナリオの名前。
fn western_scenarios(text: &str) -> Vec<&str> {
    let mut current = None;
    let mut names = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("fn the_") {
            current = rest.split_once("_scenario_translated_matches_windows").map(|(name, _)| name);
        } else if line.contains("CodePage::Western")
            && let Some(name) = current
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// 実機で動かすゲストを書き出す道具。
pub(crate) const GUEST_BIN: &str = "crates/sake-testkit/src/bin/sake-guest.rs";

/// 互換層の関数を任意の引数で呼ぶ実行ファイルの生成。
pub(crate) const SYNTH_RS: &str = "crates/sake-testkit/src/synth.rs";
/// その性質試験。
pub(crate) const GATE_RS: &str = "crates/sake/tests/gate.rs";

/// 任意の呼び出しの列は、前の呼び出しの結果 (作ったハンドル) と名前の表のファイル名を引数に
/// 渡せ、fuzz の入力の読み方もそれを選び、性質試験は作る・使う・閉じるの列を試す。
pub(crate) fn synth_chains(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in [
        (SYNTH_RS, "        code.push(0xA3);\n        code.extend_from_slice(&result(index).to_le_bytes());", "呼び出しの結果を結果の表に残していない"),
        (SYNTH_RS, "4 if earlier > 0 => Arg::Result(pick(earlier)),", "fuzz の入力の読み方が前の呼び出しの結果を選べない"),
        (SYNTH_RS, "6 | 7 if earlier > 0 => Arg::Result(earlier.saturating_sub(1)),", "fuzz の入力の読み方が直前の呼び出しの結果を選べない"),
        (SYNTH_RS, "5 => Arg::Name(", "fuzz の入力の読み方が名前の表のファイル名を選べない"),
        (GATE_RS, "fn handle_lifecycles_keep_the_runtime_whole(calls in lifecycles())", "作る・使う・閉じるの列の性質試験が無い"),
        (GATE_RS, "fn a_built_program_passes_a_handle_from_one_call_to_the_next()", "作ったハンドルが次の呼び出しへ渡ることを確かめていない"),
    ] {
        if !repo.text(path).replace("\r\n", "\n").contains(needle) {
            report.add(path, 1, format!("{why} (ハンドルを作って使う列を試さない)"));
        }
    }
}

/// 任意の呼び出しの列の規則の自己試験の壊し方: 結果を記憶へ置かない、前の結果を引数にしない。
pub(crate) const SYNTH_BREAKS: [fn(&mut Repo); 2] = [
    |repo| repo.edit(SYNTH_RS, |text| text.replace(&["        code.push(0x", "A3);\n"].concat(), "")),
    |repo| repo.edit(SYNTH_RS, |text| text.replace(&["6 | 7 if earlier > 0 => Arg::Res", "ult(earlier.saturating_sub(1)),"].concat(), "")),
];

/// ベンチの台本の駆動を入力の機器にするホスト (ネイティブと Node)。
pub(crate) const BENCH_HOSTS: [&str; 2] = ["crates/sake-host-native/src/lib.rs", "crates/sake-node/src/host.rs"];

/// どちらのホストも同じ駆動 (sake::host::bench::Driver) に画面の位置・標準出力・入力を渡し、
/// 駆動の試験が両方のホストで走る (片方だけ別の手順でクリックしない)。
pub(crate) fn bench_hosts(repo: &Repo, report: &mut Report) {
    for path in BENCH_HOSTS {
        let text = repo.text(path);
        for (needle, why) in [
            ("bench.frame(&frame);", "見せた画面の位置を駆動へ渡していない"),
            ("bench.write(", "標準出力を駆動へ読ませていない"),
            ("bench.input(now)", "駆動のクリックを入力として返していない"),
            ("bench::Driver::next_input", "駆動の次のクリックの時刻を返していない"),
            ("bench::Driver::ended)", "台本の終わり (BENCH-END) で実行を止めていない (halted)"),
        ] {
            if !text.contains(needle) {
                report.add(path, 1, format!("ベンチの台本の駆動: {why}"));
            }
        }
    }
    for (path, test) in [("crates/sake-cli/tests/cli.rs", "fn the_command_clicks_a_waiting_guest_with_bench()"), ("crates/sake-node/tests/node.rs", "fn the_node_bench_driver_clicks_through_a_wait()")] {
        if !repo.text(path).contains(test) {
            report.add(path, 1, "ベンチの台本の駆動でクリックを待つゲストを進める試験が無い");
        }
    }
}
