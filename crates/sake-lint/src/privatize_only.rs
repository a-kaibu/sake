//! 書き込み時の複製のページを写す kome の操作 (`privatize`・`privatize_observed`・`prepare_privatize`) は
//! `Backings::privatize` (crates/sake/src/mem/privatize.rs) だけが呼ぶ。そこは速い経路の表へ差し替えを知らせ、
//! 写した内容を書き込みとして数える (翻訳した命令の見張り)。他の所から kome を直に呼ぶと、速い経路が古い実体へ
//! 書き続けるか、写したページの命令を捨てずに残す。kome の関数は公開なので、型では囲えない。

use crate::{Repo, Report, Rule};

/// 呼んでよいファイル。
const HOME: &str = "crates/sake/src/mem/privatize.rs";
/// 囲った kome の操作。
const GUARDED: [&str; 4] = ["privatize_observed(", "prepare_privatize(", "kernel.privatize(", "kome::privatize("];

/// 書き込み時の複製を写す kome の操作を mem/privatize.rs の外で呼ばない。
pub fn privatize_only(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/", ".rs") {
        if path == HOME {
            continue;
        }
        for (number, line) in (1..).zip(text.lines()) {
            let code = line.split("//").next().unwrap_or_default();
            if GUARDED.iter().any(|needle| code.contains(needle)) {
                report.add(path, number, "書き込み時の複製を写す kome の操作を直に呼んでいる (Backings::privatize を通す)");
            }
        }
    }
}

/// 自己試験: 環境から kome の差し替えを直に呼ぶ。
pub(crate) fn direct_call(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/env/mod.rs", |text| text.replacen("self.backings.privatize(self.kernel,", "kome::privatize_observed(self.kernel,", 1));
}

/// 自己試験: カーネルの差し替えの準備を直に呼ぶ。
pub(crate) fn direct_prepare(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/env/mod.rs", |text| text.replacen("let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);\n        let range", "let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);\n        let _ = self.kernel.prepare_privatize(process);\n        let range", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "privatize-only",
    kind: crate::Kind::Structure,
    about: "書き込み時の複製を写す kome の操作は Backings::privatize (mem/privatize.rs) だけが呼ぶ (速い経路の表へ知らせ、写した内容を書き込みとして数える)",
    check: privatize_only,
    breaks: &[direct_call, direct_prepare],
};
