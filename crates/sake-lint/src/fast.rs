//! 速い経路 (kome のソフト TLB) の約束。
//!
//! 翻訳したブロックは、プロセスごとの表に載った頁を直に読み書きする。表はアドレス空間の変更の
//! 通知で古い項目を消すので、sake の対応・保護の変更は全て `Backings` の通知つきの口
//! (`map`・`unmap`・`protect`) を通す。kome を直に呼ぶと、外した頁や権限を狭めた頁へ、ブロックが
//! 表から読み書きし続ける。

use crate::{Repo, Report};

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
    if !repo.text(MEM_RS).contains("kome::unmap_observed(kernel, &mut self.tlbs, process, range)") {
        report.add(MEM_RS, 1, "Backings::unmap が速い経路の表へ知らせていない");
    }
}

/// 自己試験: 互換層が kome を直に呼んで対応を外す。
pub(crate) fn direct_unmap(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/vm.rs", |text| text.replacen("env.backings.unmap(env.kernel, ", &["env.ker", "nel.unmap("].concat(), 1));
}

/// 自己試験: Backings::unmap が表へ知らせない。
pub(crate) fn unobserved_unmap(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(&["kome::unmap_observed(kernel, &mut self.tlbs, ", "process, range)"].concat(), "kernel.unmap(process, range)"));
}
