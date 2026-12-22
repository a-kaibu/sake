//! プロファイラーの計測点 (sake-meter): 製品のコードが枠を閉じ忘れず、計測器が名前を持つ段は全て
//! どこかで計られている約束。
//!
//! - 関数の中で入った枠 (`.enter(`) は、同じ関数の中で同じ数だけ出る (`.leave(`)。閉じ忘れた枠は
//!   計測器が親で閉じて「閉じ忘れ」に数え、その後の時間が誤った枠へ割り振られる。枠を開く・閉じる
//!   こと自体を包む関数 (`enter`・`leave` という名前の関数) は除く。
//! - `Phase::ALL` の段、`Gauge::ALL` の資源の量、`InputKind::ALL` の入力、`Fallback::ALL` の参照実行の
//!   理由、`BlockExit::ALL` のブロックの返り方は全て、sake-meter の外の製品のコードで `<型>::<名前>` として
//!   現れる (名前と記録の形だけあって計られないものを作らない)。
//! - 実行時の観測 (crates/sake/src/run/observe.rs) の self を取る関数は、本体の最初の文が
//!   `if !X::METERED` で始まる (計測しない実行器では定数で何もしない。計測しない実行の費用を 0 にする)。
//!   計測器へ出来事・引数・実装していない import・数を渡す呼び出し (`meter.event(`・`.wants_args(`・
//!   `meter.missing(`・`meter.stat(`) は、sake ではそのファイルにだけ書く。

use crate::{Repo, Report, Rule, arch, size};

/// 計測点を置く製品のコード。
const PRODUCT: [&str; 2] = ["crates/sake/src/", "crates/sake-wasm/src/"];
/// 計測器の型。
const METER_LIB: &str = "crates/sake-meter/src/lib.rs";
/// 製品のコードで全て現れなければならない一覧: (定義のファイル, 一覧の始まり, 型の名前)。
const LISTS: [(&str, &str, &str); 5] = [
    (METER_LIB, "pub const ALL: [Phase; ", "Phase"),
    ("crates/sake-meter/src/event.rs", "pub const ALL: [Gauge; ", "Gauge"),
    ("crates/sake-meter/src/event.rs", "pub const ALL: [InputKind; ", "InputKind"),
    ("crates/sake-meter/src/jit.rs", "pub const ALL: [Fallback; ", "Fallback"),
    ("crates/sake-meter/src/jit.rs", "pub const ALL: [BlockExit; ", "BlockExit"),
];
/// 実行時の観測。
const OBSERVE: &str = "crates/sake/src/run/observe.rs";
/// 観測の関数の最初の文。
const GUARD: &str = "if !X::METERED";
/// 観測のファイルにだけ書く、計測器への呼び出し。
const OBSERVE_ONLY: [&str; 4] = ["meter.event(", ".wants_args(", "meter.missing(", "meter.stat("];

/// 関数ごとに、入った枠と出た枠の数が同じで、計測器の全ての段がどこかで計られている。
pub fn meter_frames(repo: &Repo, report: &mut Report) {
    let mut used = String::new();
    for prefix in PRODUCT {
        for (path, text) in repo.under(prefix, ".rs").filter(|(path, _)| !path.ends_with("/tests.rs")) {
            let code: Vec<String> = arch::code_lines(text).map(|(_, code)| code).collect();
            for (name, count, line) in size::functions(text) {
                if name == "enter" || name == "leave" {
                    continue;
                }
                let body = code.iter().skip(line.saturating_sub(1)).take(count);
                let (enters, leaves) = body.fold((0usize, 0usize), |(enters, leaves), code| (enters.saturating_add(code.matches(".enter(").count()), leaves.saturating_add(code.matches(".leave(").count())));
                if enters != leaves {
                    report.add(path, line, format!("fn {name} は枠に {enters} 回入り {leaves} 回出る (同じ関数の中で閉じないと、計測器が閉じ忘れとして親で閉じ、時間の割り振りが崩れる)"));
                }
            }
            for (number, code) in code.iter().enumerate() {
                used.push_str(code);
                used.push('\n');
                if path.starts_with("crates/sake/src/") && path != OBSERVE && let Some(call) = OBSERVE_ONLY.iter().find(|call| code.contains(*call)) {
                    report.add(path, number.saturating_add(1), format!("計測器への {call} は {OBSERVE} の、計測しない実行器では何もしない関数からだけ呼ぶ"));
                }
            }
        }
    }
    for (file, start, kind) in LISTS {
        let lib = repo.text(file);
        let Some(list) = lib.split_once(start).and_then(|(_, rest)| rest.split_once("= [")).and_then(|(_, rest)| rest.split_once("];")).map(|(list, _)| list) else {
            report.add(file, 1, format!("一覧 `{kind}::ALL` が読めない"));
            continue;
        };
        let prefix = format!("{kind}::");
        for item in list.split(',').map(str::trim).filter_map(|item| item.strip_prefix(prefix.as_str())) {
            let pattern = format!("{kind}::{item}");
            let measured = used.match_indices(&pattern).any(|(at, _)| !used[at.saturating_add(pattern.len())..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
            if !measured {
                report.add(file, 1, format!("{pattern} は製品のコードのどこでも計られていない (記録に現れない名前を残さない)"));
            }
        }
    }
    guarded(repo, report);
}

/// 実行時の観測の self を取る関数は、本体の最初の文が `if !X::METERED` で始まる。
fn guarded(repo: &Repo, report: &mut Report) {
    let text = repo.text(OBSERVE);
    let code: Vec<String> = arch::code_lines(text).map(|(_, code)| code).collect();
    for (name, count, line) in size::functions(text) {
        let mut body = code.iter().skip(line.saturating_sub(1)).take(count).map(|code| code.trim()).filter(|code| !code.is_empty());
        let Some(signature) = body.next() else { continue };
        if !signature.contains("self") {
            continue;
        }
        // 署名が複数の行なら、`{` で終わる行までが署名。
        let mut first = body.next();
        let mut open = signature.ends_with('{');
        while !open {
            open = first.is_some_and(|code| code.ends_with('{'));
            first = body.next();
        }
        if !first.is_some_and(|code| code.starts_with(GUARD)) {
            report.add(OBSERVE, line, format!("fn {name} の最初の文が {GUARD} でない (計測しない実行でも費用がかかる)"));
        }
    }
}

/// 自己試験: 翻訳の枠を閉じ忘れる。
fn unclosed(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/dispatch/stages.rs", |text| text.replacen("    let block = translate(bus, eip, gate, profile, head);\n    meter.leave(open);\n", "    let block = translate(bus, eip, gate, profile, head);\n", 1));
}

/// 自己試験: 計らない段を足す。
fn unmeasured(repo: &mut Repo) {
    repo.edit(METER_LIB, |text| text.replacen("        Phase::Flush,\n    ];", "        Phase::Flush,\n        Phase::Unused,\n    ];", 1));
}

/// 自己試験: 一度入った枠を二度出る。
fn closed_twice(repo: &mut Repo) {
    repo.edit("crates/sake/src/run/metered.rs", |text| text.replacen("        self.leave(open);\n", "        self.leave(open);\n        self.leave(open);\n", 1));
}

/// 自己試験: 資源の量を足して測らない。
fn unmeasured_gauge(repo: &mut Repo) {
    repo.edit("crates/sake-meter/src/event.rs", |text| text.replacen("pub const ALL: [Gauge; GAUGES] = [", "pub const ALL: [Gauge; GAUGES] = [\n        Gauge::Unused,", 1));
}

/// 自己試験: 参照実行の理由を使わない。
fn unused_fallback(repo: &mut Repo) {
    repo.edit("crates/sake-meter/src/jit.rs", |text| text.replacen("Fallback::Short];", "Fallback::Short, Fallback::Unused];", 1));
}

/// 自己試験: 観測の関数が計測しない実行でも動く。
fn unguarded(repo: &mut Repo) {
    repo.edit(OBSERVE, |text| text.replacen("    pub(super) fn note_input(&mut self, event: &InputEvent) {\n        if !X::METERED {\n            return;\n        }\n", "    pub(super) fn note_input(&mut self, event: &InputEvent) {\n", 1));
}

/// 自己試験: 観測の外で計測器へ出来事を渡す。
fn event_outside(repo: &mut Repo) {
    repo.edit("crates/sake/src/run/metered.rs", |text| text.replacen("        self.leave(open);\n", "        self.leave(open);\n        self.meter.event(0, sake_meter::Event::Input(sake_meter::InputKind::Move));\n", 1));
}

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 7] = [unclosed, unmeasured, closed_twice, unmeasured_gauge, unused_fallback, unguarded, event_outside];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "meter-frames",
    kind: crate::Kind::Structure,
    about: "製品のコードは計測器の枠を同じ関数の中で閉じ (入った数と出た数が同じ)、計測器の段・資源の量・入力・参照実行の理由・ブロックの返り方は全てどこかで計り、実行時の観測は計測しない実行器では定数で何もしない",
    check: meter_frames,
    breaks: &BREAKS,
};
