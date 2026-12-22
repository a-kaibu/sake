//! リンターは、同じソースの構文木を規則どうしで使い回す ([`Report::parsed`])。
//!
//! 規則が自分でソースを読むと、その規則のたびに全てのファイルをもう一度解く。五つの規則がそうしていて、一回の検査が 9 秒でなく 14 秒かかっていた
//! (2026-12-22)。

use crate::Rule;

const LINT: &str = "crates/sake-lint/src/";
/// 構文木を読んで使い回す所と、短い見本を読む試験だけのある所。
const READERS: [&str; 3] = ["crates/sake-lint/src/lib.rs", "crates/sake-lint/src/flux_sigs.rs", "crates/sake-lint/src/one_parse.rs"];
const PARSE: &str = "syn::parse_file(";

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "one-parse",
    kind: crate::Kind::Structure,
    about: "リンターの規則は、ソースの構文木を Report::parsed から受け取り、自分で読み直さない (規則のたびに全てのソースを解き直す)",
    check: |repo, report| repo.forbid(report, LINT, &READERS, PARSE, "ソースを自分で読み直す (規則のたびに全てのソースを解き直す)。report.parsed を使う"),
    breaks: &[|repo| repo.edit("crates/sake-lint/src/page_size.rs", |text| text.replace("report.parsed(", PARSE))],
};
