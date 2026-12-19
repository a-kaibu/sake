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

use crate::{Repo, Report, Rule};

/// sake の製品のコード。
const SAKE_SRC: &str = "crates/sake/src/";
/// 通知つきの口を持つ所。
const MEM_RS: &str = "crates/sake/src/mem.rs";
/// 通知の無い対応・保護の変更。
const UNOBSERVED: [&str; 3] = ["kernel.map(", "kernel.unmap(", "kernel.protect("];

/// sake の対応・保護の変更は `Backings` の通知つきの口を通す。
pub fn fast_path_observed(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(SAKE_SRC, ".rs") {
        if path == MEM_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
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

/// 表を使う前に、今のアドレス空間と翻訳したコードの頁の集まりに合わせる口 (Memory::new の中)。
const SYNC_BEFORE_USE: &str = "        if let Some(tlb) = tlbs.table(process) {\n            tlb.sync(kernel, code);\n        }\n        Memory { kernel, process, backings, region,";
/// 全てのコードを捨てるときは、集まりを作り直さずに空にする。
const CLEAR_CODE: &str = "    fn release_code(&mut self) {\n        self.backings.code.clear();\n    }";
/// 集まりを発行する唯一の所 (Backings::new)。
const ISSUE_CODE: &str = "        let code = kernel.code_pages(PAGE)?;";

/// 翻訳したコードの頁の集まりは実行の間に一つだけ発行し (Backings::new)、全てのコードを捨てるときは空にし、
/// プロセスのメモリへのアクセスを作るたびにその表を合わせる (レビュー kome 3d324ba §2)。
pub(crate) fn code_set_kept(repo: &Repo, report: &mut Report) {
    let mem = repo.text(MEM_RS).replace("\r\n", "\n");
    for (needle, why) in [
        (SYNC_BEFORE_USE, "Memory::new がプロセスの表を合わせていない (知らせ忘れた変更や差し替えた集まりの頁へ、ブロックが速い経路で書ける)"),
        (CLEAR_CODE, "release_code が翻訳したコードの頁の集まりを空にしていない (作り直すと、表が覚えた番号と識別が意味を失う)"),
        (ISSUE_CODE, "Backings::new が翻訳したコードの頁の集まりを kome から発行していない"),
    ] {
        if !mem.contains(needle) {
            report.add(MEM_RS, 1, why);
        }
    }
    for (path, text) in repo.under(SAKE_SRC, ".rs") {
        let issued = text.lines().filter(|line| !line.trim_start().starts_with("//") && line.contains(".code_pages(")).count();
        let allowed = usize::from(path == MEM_RS);
        if issued > allowed {
            report.add(path, 1, "翻訳したコードの頁の集まりを Backings::new の外で発行している (実行の間は一つの集まりを空にして使い続ける)");
        }
    }
}

/// 自己試験: アクセスを作るときに表を合わせない。
fn unsynced(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(SYNC_BEFORE_USE, "        Memory { kernel, process, backings, region,"));
}

/// 自己試験: 全てのコードを捨てるときに集まりを発行し直す。
fn reissued(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(CLEAR_CODE, "    fn release_code(&mut self) {\n        self.backings.code = self.kernel.code_pages(PAGE).unwrap_or_default();\n    }"));
}

/// 自己試験: 別の所で集まりを発行する。
fn issued_elsewhere(repo: &mut Repo) {
    repo.edit("crates/sake/src/run.rs", |text| text.replacen("        let backings = match Backings::new(", "        let _ = kernel.code_pages(kome::PageSize::MIN);\n        let backings = match Backings::new(", 1));
}

pub(crate) const CODE_SET_RULE: crate::Rule = crate::Rule {
    id: "fast-path-code-set",
    kind: crate::Kind::Pin,
    about: "翻訳したコードの頁の集まりは実行の間に一つだけ kome から発行し、全てのコードを捨てるときは空にし、プロセスのメモリへのアクセスを作るたびに表を合わせる",
    check: code_set_kept,
    breaks: &[unsynced, reissued, issued_elsewhere],
};

/// 規則: sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通す。
pub(crate) const OBSERVED_RULE: Rule = Rule {
    id: "fast-path-calls",
    kind: crate::Kind::Structure,
    about: "sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通し、kome を直に呼ばない",
    check: fast_path_observed,
    breaks: &[direct_unmap],
};
