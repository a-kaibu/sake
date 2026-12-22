//! 規則 `linux-abi-contained`: Linux の番号と旗は、それを持つモジュールの外へ出ない。
//!
//! crates/sake-linux のモジュールは、下の表の向きにだけ依存する。使われている範囲の表・アドレス空間・標準入力・終わり方は
//! OS に依らず、他の OS の Personality と分け合えるように保つ (errno・システムコール・mmap の旗・auxv を知らない)。
//! 表に無いモジュールを足すと、置き場を決めるまで通らない。

use crate::{Repo, Report, Rule};

/// crate の置き場。
const SOURCE: &str = "crates/sake-linux/src/";

/// モジュールと、使ってよい他のモジュール。
const LAYERS: [(&str, &[&str]); 15] = [
    ("lib", &[]),
    ("areas", &[]),
    ("errno", &[]),
    ("input", &[]),
    ("elf", &["space"]),
    ("end", &["elf"]),
    ("space", &["end"]),
    ("stack", &["elf"]),
    ("thread", &["errno", "stack"]),
    ("mman", &["areas", "elf", "end", "errno", "space", "stack"]),
    ("segments", &["errno"]),
    ("signals", &["end", "errno"]),
    ("calls", &["end", "errno", "input", "mman", "segments", "signals", "thread"]),
    ("run", &["calls", "elf", "end", "input", "mman", "segments", "signals", "space", "stack", "thread"]),
    ("tests", &[]),
];

/// `line` の `crate::` に続くモジュールの名前。
fn used(line: &str) -> impl Iterator<Item = &str> {
    line.split("crate::").skip(1).filter_map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next())
}

/// 規則の検査。
fn contained(repo: &Repo, report: &mut Report) {
    let mut seen = 0usize;
    for (path, text) in repo.under(SOURCE, ".rs") {
        if path.ends_with("/tests.rs") || path.ends_with("/proofs.rs") {
            continue;
        }
        seen = seen.saturating_add(1);
        let Some(module) = path.strip_prefix(SOURCE).and_then(|rest| rest.split(['/', '.']).next()) else { continue };
        let Some((_, allowed)) = LAYERS.iter().find(|(name, _)| *name == module) else {
            report.add(path, 1, format!("モジュール {module} の置き場が決まっていない (crates/sake-lint/src/linux_abi.rs の LAYERS に、使ってよいモジュールを書く)"));
            continue;
        };
        // ファイルの中の試験は、最後の `#[cfg(test)]` の後ろに置く。
        let product = text.split("#[cfg(test)]\nmod tests {").next().unwrap_or(text);
        for (at, line) in product.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if line.contains("use crate::{") || line.contains("super::") {
                report.add(path, at.saturating_add(1), "モジュールは `use crate::<モジュール>::…` で一つずつ取り込む (依存の向きを読めるように)");
            }
            for name in used(line).filter(|name| *name != module && !allowed.contains(name)) {
                report.add(path, at.saturating_add(1), format!("{module} は {name} を使わない (OS に依らない部分へ Linux の番号や旗を入れない)"));
            }
        }
    }
    if seen == 0 {
        report.add(SOURCE, 1, "crates/sake-linux が無い (規則の相手が動いたら、規則も直す)");
    }
}

/// 規則 linux-abi-contained と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "linux-abi-contained",
    kind: crate::Kind::Structure,
    about: "crates/sake-linux のモジュールは決めた向きにだけ依存する (範囲の表・アドレス空間・標準入力・終わり方に errno やシステムコールの番号を入れず、他の OS と分け合えるように保つ)",
    check: contained,
    breaks: &[
        |repo| repo.edit("crates/sake-linux/src/space.rs", |text| text.replacen("use crate::end::{End, state};", "use crate::end::{End, state};\nuse crate::errno::Errno;", 1)),
        |repo| repo.append("crates/sake-linux/src/input.rs", "/// 足した関数。\nfn added() -> u32 {\n    crate::errno::Errno::Invalid.number()\n}"),
        |repo| repo.append("crates/sake-linux/src/areas.rs", "use super::mman::TASK_END;"),
        |repo| repo.edit("crates/sake-linux/src/end.rs", |text| text.replacen("use crate::elf;", "use crate::{calls, elf};", 1)),
        |repo| repo.append("crates/sake-linux/src/unplaced.rs", "//! 置き場の決まっていないモジュール。"),
    ],
};
