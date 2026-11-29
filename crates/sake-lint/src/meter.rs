//! プロファイラーの計測点 (sake-meter): 製品のコードが枠を閉じ忘れず、計測器が名前を持つ段は全て
//! どこかで計られている約束。
//!
//! - 関数の中で入った枠 (`.enter(`) は、同じ関数の中で同じ数だけ出る (`.leave(`)。閉じ忘れた枠は
//!   計測器が親で閉じて「閉じ忘れ」に数え、その後の時間が誤った枠へ割り振られる。枠を開く・閉じる
//!   こと自体を包む関数 (`enter`・`leave` という名前の関数) は除く。
//! - `Phase::ALL` の段は全て、sake-meter の外の製品のコードで `Phase::<段>` として現れる (名前と記録の
//!   形だけあって計られない段を作らない)。

use crate::{Repo, Report, Rule, arch, size};

/// 計測点を置く製品のコード。
const PRODUCT: [&str; 2] = ["crates/sake/src/", "crates/sake-wasm/src/"];
/// 計測器の型。
const METER_LIB: &str = "crates/sake-meter/src/lib.rs";
/// 段の一覧の始まり。
const PHASES: &str = "pub const ALL: [Phase; ";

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
            for code in &code {
                used.push_str(code);
                used.push('\n');
            }
        }
    }
    let lib = repo.text(METER_LIB);
    let Some(list) = lib.split_once(PHASES).and_then(|(_, rest)| rest.split_once("];")).map(|(list, _)| list) else {
        report.add(METER_LIB, 1, "段の一覧 `Phase::ALL` が読めない");
        return;
    };
    for phase in list.split(',').map(str::trim).filter_map(|item| item.strip_prefix("Phase::")) {
        let pattern = format!("Phase::{phase}");
        let measured = used.match_indices(&pattern).any(|(at, _)| !used[at.saturating_add(pattern.len())..].starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        if !measured {
            report.add(METER_LIB, 1, format!("段 {phase} は製品のコードのどこでも計られていない (記録に現れない段の名前を残さない)"));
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

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 3] = [unclosed, unmeasured, closed_twice];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "meter-frames",
    about: "製品のコードは計測器の枠を同じ関数の中で閉じ (入った数と出た数が同じ)、計測器の段は全てどこかで計る",
    check: meter_frames,
    breaks: &BREAKS,
};
