//! 規則 `personality-layers`: OS の番号と旗は、それを持つモジュールの外へ出ない。
//!
//! OS を kome の上に作る crate (Personality) と、その共通の土台 sake-process のモジュールは、下の表の向きにだけ依存する。
//! 始めのスタック・標準入力・終わり方は、システムコールの番号や errno を知らない。土台には OS の番号を持つモジュールを
//! 置かない。表に無いモジュールを足すと、置き場を決めるまで通らない。

use crate::{Repo, Report, Rule};

/// モジュールと、使ってよい他のモジュール。
type Layers = [(&'static str, &'static [&'static str])];

/// crate の置き場と、そのモジュールの向き。
const PERSONALITIES: [(&str, &Layers); 3] = [
    ("crates/sake-process/src/", &[("lib", &[]), ("abort", &[]), ("areas", &[]), ("space", &["abort"]), ("demand", &["abort", "areas", "space"])]),
    ("crates/sake-mac/src/", &[("lib", &[]), ("stack", &[]), ("end", &[]), ("mman", &["end", "stack"]), ("calls", &["end", "mman"]), ("home", &["calls"]), ("run", &["calls", "end", "mman", "stack"])]),
    (
        "crates/sake-linux/src/",
        &[
            ("lib", &[]),
            ("errno", &[]),
            ("input", &[]),
            ("abi", &[]),
            ("elf", &["abi"]),
            ("end", &["elf"]),
            ("stack", &["abi", "elf"]),
            ("mman", &["abi", "elf", "end", "errno", "stack"]),
            ("thread", &["errno", "stack"]),
            ("segments", &["errno"]),
            ("signals", &["abi", "end", "errno"]),
            ("disk", &["stack"]),
            ("calls", &["abi", "disk", "elf", "end", "errno", "input", "mman", "signals", "stack", "thread"]),
            ("machine", &["abi", "calls", "end", "errno", "mman", "segments"]),
            ("run", &["abi", "calls", "disk", "elf", "end", "input", "machine", "mman", "signals", "stack", "thread"]),
        ],
    ),
];

/// `line` の `crate::` に続くモジュールの名前。
fn used(line: &str) -> impl Iterator<Item = &str> {
    line.split("crate::").skip(1).filter_map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next())
}

/// 規則の検査。
fn layered(repo: &Repo, report: &mut Report) {
    for (source, layers) in PERSONALITIES {
        let mut seen = false;
        for (path, text) in repo.under(source, ".rs") {
            if path.ends_with("/tests.rs") || path.ends_with("/proofs.rs") {
                continue;
            }
            seen = true;
            let Some(module) = path.strip_prefix(source).and_then(|rest| rest.split(['/', '.']).next()) else { continue };
            let Some((_, allowed)) = layers.iter().find(|(name, _)| *name == module) else {
                report.add(path, 1, format!("モジュール {module} の置き場が決まっていない (crates/sake-lint/src/personality_layers.rs の表に、使ってよいモジュールを書く)"));
                continue;
            };
            // ファイルの中の試験は、最後の `#[cfg(test)]` の後ろに置く。
            let product = text.split("#[cfg(test)]\nmod tests {").next().unwrap_or(text);
            for (at, line) in product.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
                if line.contains("use crate::{") || line.contains("super::") {
                    report.add(path, at.saturating_add(1), "モジュールは `use crate::<モジュール>::…` で一つずつ取り込む (依存の向きを読めるように)");
                }
                for name in used(line).filter(|name| *name != module && !allowed.contains(name)) {
                    report.add(path, at.saturating_add(1), format!("{module} は {name} を使わない (OS に依らない部分へ OS の番号や旗を入れない)"));
                }
            }
        }
        if !seen {
            report.add(source, 1, "Personality の crate が無い (規則の相手が動いたら、規則も直す)");
        }
    }
}

/// 規則 personality-layers と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "personality-layers",
    kind: crate::Kind::Structure,
    about: "OS を kome の上に作る crate と共通の土台のモジュールは決めた向きにだけ依存する (範囲の表・アドレス空間・始めのスタック・標準入力・終わり方にシステムコールの番号や errno を入れず、他の OS と分け合えるように保つ)",
    check: layered,
    breaks: &[
        |repo| repo.append("crates/sake-process/src/space.rs", "use crate::errno::Errno;"),
        |repo| repo.append("crates/sake-process/src/areas.rs", "use super::space::PAGE_BYTES;"),
        |repo| repo.append("crates/sake-process/src/errno.rs", "//! 土台に置いた OS の番号。"),
        |repo| repo.append("crates/sake-linux/src/input.rs", "/// 足した関数。\nfn added() -> u32 {\n    crate::errno::Errno::Invalid.number()\n}"),
        |repo| repo.edit("crates/sake-linux/src/end.rs", |text| text.replacen("use crate::elf;", "use crate::{calls, elf};", 1)),
        |repo| repo.append("crates/sake-process/src/demand.rs", "use crate::errno::Errno;"),
        |repo| repo.edit("crates/sake-mac/src/mman.rs", |text| text.replacen("use crate::end::", "use crate::calls;\nuse crate::end::", 1)),
        |repo| repo.append("crates/sake-mac/src/stack.rs", "use super::calls;"),
        |repo| repo.append("crates/sake-mac/src/end.rs", "use crate::{calls, run};"),
        |repo| repo.append("crates/sake-mac/src/signals.rs", "//! 置き場の決まっていないモジュール。"),
    ],
};
