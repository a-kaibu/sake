//! SECURITY_ATTRIBUTES は `win/security.rs` の `attributes` で確かめてから NULL と同じに扱う。
//!
//! Windows 実機の CreateFileA (guest/filesec.golden) は記述子が NULL なら nLength と bInheritHandle に関わらず
//! NULL の属性と同じに開く。記述子 (アクセスの制御) は sake が扱わないので、NULL でなければ拒む。属性を読まずに
//! 無視すると、記述子を渡す呼び出しまで黙って開いてしまう。
//!
//! 意味は試験 `sake::filesec filesec::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// 属性を確かめる関数。
const SECURITY: &str = "crates/sake/src/win/security.rs";
/// CreateFileA と CreateFileW。
const API: &str = "crates/sake/src/win/open.rs";
/// CreateFile が属性を確かめる行。
const CHECK: &str = "super::security::attributes(win, env, api, security)?;";
/// 記述子を拒む行。
const DESCRIPTOR: &str = "return Err(unsupported(api, \"セキュリティ記述子の指定\"));";

/// 属性は記述子を拒んでから NULL と同じに扱う。
pub fn security_attributes(repo: &Repo, report: &mut Report) {
    if !body(repo.text(API), "create_file").contains(CHECK) {
        report.add(API, 1, "create_file が SECURITY_ATTRIBUTES を security::attributes で確かめていない");
    }
    if !body(repo.text(SECURITY), "attributes").contains(DESCRIPTOR) {
        report.add(SECURITY, 1, "attributes が NULL でないセキュリティ記述子を拒んでいない (sake はアクセスの制御を扱わない)");
    }
}

/// 自己試験: 属性を読まずに無視する。
pub(crate) fn ignored(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen(CHECK, "let _ = security;", 1));
}

/// 自己試験: 記述子も受ける。
pub(crate) fn descriptor_accepted(repo: &mut Repo) {
    repo.edit(SECURITY, |text| text.replacen(DESCRIPTOR, "return Ok(());", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "security-attributes",
    kind: crate::Kind::Pin,
    about: "SECURITY_ATTRIBUTES は win/security.rs の attributes で読んで記述子を拒んでから NULL と同じに扱う (CreateFileA・CreateFileW は確かめずに無視しない)",
    check: security_attributes,
    breaks: &[ignored, descriptor_accepted],
};
