//! 利用者の範囲の確保の記録 (VirtualQuery、guest/vquery.golden)。
//!
//! `VirtualQuery` は `Windows::allocations` の記録 (確保の先頭・確保の時の権限・出どころ) とマッピングから
//! 答える。記録の無い確保があると、そこを問うたゲストに空きと答えてしまう。
//!
//! - 利用者の範囲の空きを探す `find_user` は vm.rs の中だけのもの (他のモジュールから呼べない private)。
//!   ここでは、vm.rs と load.rs の外で kome のマッピングを直に置く・外す行 (`env.commit(`・`env.reserve(`・
//!   `env.map(`・`.unmap(env`) が、システムの範囲 (スレッド環境、利用者の使えない範囲の塞ぎ) の決まった
//!   行だけであることを確かめる。利用者の範囲は `Windows::allocate`・`Windows::release` を通す。
//! - イメージを置く `load::place(` の次の行は `record_image(&placed, size)` (イメージを確保として記録する)。

use crate::{Repo, Report, Rule};

/// 確保を記録する所 (ここでは直に置いてよい)。
const OWNERS: [&str; 2] = ["crates/sake/src/win/kernel32/vm.rs", "crates/sake/src/load.rs"];

/// システムの範囲を直に置く・外す、許された行 (ファイルと行の断片)。
const SYSTEM: [(&str, &str); 5] = [
    ("crates/sake/src/win/mod.rs", "            env.reserve(process, Va::new(first), len)?.map_err(End::Limit)?;"),
    ("crates/sake/src/win/mod.rs", "        Ok(env.commit(self.core.process, addr, len, Prot::READ_WRITE)?.map(|()| addr))"),
    ("crates/sake/src/win/threads.rs", "            win.unmap(env, teb, PAGE)"),
    ("crates/sake/src/win/calls.rs", "            self.unmap(env, entry.teb, PAGE)?;"),
    ("crates/sake/src/win/calls.rs", "                self.unmap(env, expansion, PAGE)?;"),
];

/// 直に置く・外す呼び出しの印。
const DIRECT: [&str; 4] = ["env.commit(", "env.reserve(", "env.map(", ".unmap(env"];

/// 利用者の範囲の確保が全て記録される。
pub fn allocations(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if OWNERS.contains(&path) {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let direct = DIRECT.iter().any(|mark| line.contains(mark));
            if direct && !SYSTEM.iter().any(|(file, allowed)| *file == path && line == allowed) {
                report.add(path, at.saturating_add(1), "kome のマッピングを直に置くか外している (利用者の範囲は Windows::allocate・Windows::release を通して記録する。VirtualQuery が空きと答えてしまう)");
            }
            if line.contains("load::place(") && !lines.get(at.saturating_add(1)).is_some_and(|next| next.contains("record_image(&placed, size)")) {
                report.add(path, at.saturating_add(1), "イメージを置いた次の行で record_image(&placed, size) を呼ばない (VirtualQuery がイメージを空きと答える)");
            }
        }
    }
}

/// 自己試験: ヒープが記録せずに確定する。
fn heap_commits_directly(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/heap.rs", |text| {
        text.replace("    let Ok(base) = needs::allocate(", &["    let process = ctx.process();\n    let env = ctx.env();\n    env.", "commit(process, Va::new(0), 0, Prot::READ_WRITE)?;\n    let Ok(base) = needs::allocate("].concat())
    });
}

/// 自己試験: 環境の写しを記録を消さずに外す。
fn environment_unmaps_directly(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/environ.rs", |text| text.replace("    needs::release(ctx, Va::new(block))?;", &["    ctx.parts().1.", "unmap(env, Va::new(block), PAGE)?;"].concat()));
}

/// 自己試験: 読み込んだ DLL を記録しない。
fn library_unrecorded(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/modules.rs", |text| text.replace(&["        self.", "record_image(&placed, size)?;\n"].concat(), ""));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [heap_commits_directly, environment_unmaps_directly, library_unrecorded];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "allocations",
    kind: crate::Kind::Pin,
    about: "利用者の範囲の確保は全て Windows::allocations に記録する (VirtualQuery が答える)。直にマッピングを置く・外すのはシステムの範囲の決まった行だけ、イメージは置いた次の行で記録する",
    check: allocations,
    breaks: &BREAKS,
};
