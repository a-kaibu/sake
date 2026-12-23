//! 速い経路 (kome のソフト TLB) の約束。
//!
//! 翻訳したブロックは、プロセスごとの表に載った頁を直に読み書きする。表はアドレス空間の変更の
//! 通知で古い項目を消すので、sake の対応・保護の変更は全て `Backings` の通知つきの口
//! (`map`・`unmap`・`protect`) を通す。kome を直に呼ぶと、外した頁や権限を狭めた頁へ、ブロックが
//! 表から読み書きし続ける。
//!
//! 確定を戻した頁を翻訳したブロックが読めないことは、ゲスト decommitread を Windows 実機と比べる試験
//! (docs/guards.toml の fast-path-observed) が確かめる。表は項目ごとに頁の世代も照らすので、通知を一つ外しても
//! その試験は落ちない。ここは kome を直に呼ぶ所が mem.rs の外に無いことを確かめる。
//!
//! 表を使う前に合わせること (Memory::new) と、全てのコードを捨てるときに集まりを空にすることは
//! crates/sake/tests/codeset.rs の試験 (docs/guards.toml の fast-path-code-set) が確かめる。

use crate::{Repo, Report, Rule};

/// sake の製品のコード。
const SOURCES: [&str; 2] = ["crates/sake/src/", "crates/sake-mem/src/"];
/// 通知つきの口を持つ所。
const MEM_RS: &str = "crates/sake-mem/src/mem.rs";
/// 通知の無い対応・保護の変更。
const UNOBSERVED: [&str; 3] = ["kernel.map(", "kernel.unmap(", "kernel.protect("];

/// sake の対応・保護の変更は `Backings` の通知つきの口を通し、翻訳したコードの頁の集まりは mem.rs で一度だけ
/// 発行する。
pub fn fast_path_observed(repo: &Repo, report: &mut Report) {
    for (path, text) in SOURCES.iter().flat_map(|prefix| repo.under(prefix, ".rs")) {
        let code = text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//"));
        let mut issued = usize::from(path != MEM_RS);
        for (at, line) in code {
            if line.contains(ISSUE_CODE) {
                issued = issued.saturating_add(1);
                if issued > 1 {
                    report.add(path, at.saturating_add(1), "翻訳したコードの頁の集まりを Backings::new の外で発行している (実行の間は一つの集まりを空にして使い続ける)");
                }
            }
            if path == MEM_RS {
                continue;
            }
            for call in UNOBSERVED {
                if line.contains(call) {
                    report.add(path, at.saturating_add(1), format!("`{call}` は速い経路の表へ知らせない。Backings の map・unmap・protect を使う"));
                }
            }
        }
    }
}

/// 自己試験: 互換層が kome を直に呼んで対応を外す。
pub(crate) fn direct_unmap(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/vm.rs", |text| text.replacen("env.unmap(&RECORDING, self.core.process, ", &["env.ker", "nel.unmap(self.core.process, "].concat(), 1));
}

/// 翻訳したコードの頁の集まりを kome から発行する口。実行の間に一つだけ、Backings::new で発行する
/// (全てのコードを捨てるときは作り直さずに空にする。作り直すと、表が覚えた識別と変更の番号が意味を失う)。
const ISSUE_CODE: &str = ".code_pages(";

/// 自己試験: 別の所で集まりを発行する。
fn issued_elsewhere(repo: &mut Repo) {
    repo.edit("crates/sake/src/run.rs", |text| text.replacen("        let backings = match Backings::new(", "        let _ = kernel.code_pages(kome::PageSize::MIN);\n        let backings = match Backings::new(", 1));
}

/// 自己試験: 全てのコードを捨てるときに集まりを発行し直す。
fn reissued(repo: &mut Repo) {
    repo.edit("crates/sake-mem/src/mem/backing.rs", |text| text.replace("        self.backings.code.clear();\n", "        if let Ok(code) = self.kernel.code_pages(PAGE) {\n            self.backings.code = code;\n        }\n"));
}

/// 規則: sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通す。
pub(crate) const OBSERVED_RULE: Rule = Rule {
    id: "fast-path-calls",
    kind: crate::Kind::Structure,
    about: "sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通し、kome を直に呼ばない。翻訳したコードの頁の集まりは mem.rs (Backings::new) で一度だけ発行する",
    check: fast_path_observed,
    breaks: &[direct_unmap, issued_elsewhere, reissued],
};
