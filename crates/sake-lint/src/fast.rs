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
    repo.edit("crates/sake/src/win/vm.rs", |text| text.replacen("env.unmap(self.process, ", &["env.ker", "nel.unmap(self.process, "].concat(), 1));
}

/// 自己試験: Backings::unmap が表へ知らせない。
pub(crate) fn unobserved_unmap(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(&["kome::unmap_observed(kernel, &mut self.tlbs, ", "process, range)"].concat(), "kernel.unmap(process, range)"));
}

const EMIT: &str = "crates/sake-wasm/src/emit.rs";
const TIER: &str = "crates/sake-wasm/src/tier.rs";
const FAST: &str = "crates/sake-wasm/src/fast.rs";
const WASMI: &str = "crates/sake-wasmi/src/lib.rs";
const NODE_ENGINE: &str = "crates/sake-node/src/engine.rs";

/// ブロックの中の速い経路の約束 (行の断片) と、外したときに起きる誤り。
const EMITTED: [(&str, &str, &str); 13] = [
    (EMIT, "self.fast(fast::Access::Load(width), addr);", "baseline の読み出しが表を引かない (全て遅い経路)"),
    (EMIT, "self.fast(fast::Access::Store(width, value.0), addr);", "baseline の書き込みが表を引かない (全て遅い経路)"),
    (TIER, "crate::fast::open(&mut self.code, crate::fast::Access::Load(width), local(self.block, addr), self.entry);", "最適化の段の読み出しが表を引かない"),
    (TIER, "crate::fast::open(&mut self.code, crate::fast::Access::Store(width, local(self.block, value)), local(self.block, addr), self.entry);", "最適化の段の書き込みが表を引かない"),
    (FAST, "Access::Store(..) => 4,", "書き込みが読み出しの側の印で当たる (翻訳したコードの頁を速い経路で書き、書き換えを見逃す)"),
    (FAST, "if width != Width::W8 {", "頁を跨ぐアクセスが一つ目の頁の項目で当たる (次の頁が領域の中で続いているとは限らない)"),
    (WASMI, "self.missed(bus, access.addr, false)?;", "wasmi の実行器が、遅い経路で答えた読み出しの頁を表に載せない"),
    (WASMI, "Ok(()) if word => self.missed(bus, access.addr, true)?,", "wasmi の実行器が、遅い経路で答えた書き込みの頁を表に載せない"),
    (WASMI, "bus.missed(addr, write);\n        self.copy_table(bus)", "wasmi の実行器が、表に載せた後で写しを書き直さない (ブロックが古い表を引く)"),
    (WASMI, "self.state_write(0, &abi::encode(cpu, bases))?;\n        self.copy_table(bus)?;", "wasmi の実行器が、呼び出しの初めに表を写さない (実行の合間に消した項目で当たる)"),
    (NODE_ENGINE, "bus.missed(addr, false);", "V8 の実行器が、遅い経路で答えた読み出しの頁を表に載せない"),
    (NODE_ENGINE, "bus.missed(addr, true);", "V8 の実行器が、遅い経路で答えた書き込みの頁を表に載せない"),
    (crate::node::SAKE_MJS, "guest: this.memory", "JavaScript がブロックに sake_node.wasm の記憶 (表と領域) を env.guest として渡さない"),
];

/// ブロックは 1・2・4 バイトのアクセスを表で引き、書き込みは書き込みの側の印で照らし、頁を跨ぐ
/// アクセスは遅い経路へ回す。実行器は遅い経路で答えた頁を表に載せ、wasmi は写しを新しく保つ。
pub fn fast_path_emitted(repo: &Repo, report: &mut Report) {
    for (path, keep, why) in EMITTED {
        if !repo.text(path).contains(keep) {
            report.add(path, 1, format!("`{keep}` が無い: {why}"));
        }
    }
    if !repo.text(crate::jit::DISPATCH).contains("let protected = pages.iter().all(|(page, _)| bus.protect_code(*page));") {
        report.add(crate::jit::DISPATCH, 1, "ブロックを置く前にその頁を翻訳したコードの頁にしていない (速い経路で命令のバイトを書かれる)");
    }
}

/// 自己試験の壊し方。
pub(crate) const EMITTED_BREAKS: [fn(&mut Repo); 4] = [store_reads_read_tag, wasmi_never_fills, unprotected_code, slow_baseline_loads];

/// 自己試験: 書き込みが読み出しの側の印で当たる。
fn store_reads_read_tag(repo: &mut Repo) {
    repo.edit(FAST, |text| text.replace(&["Access::Store(..) =", "> 4,"].concat(), "Access::Store(..) => 0,"));
}

/// 自己試験: wasmi の実行器が遅い経路で答えた読み出しの頁を表に載せない。
fn wasmi_never_fills(repo: &mut Repo) {
    repo.edit(WASMI, |text| text.replace(&["self.missed(bus, access.addr, ", "false)?;"].concat(), ""));
}

/// 自己試験: ブロックの頁を守らずに置く。
fn unprotected_code(repo: &mut Repo) {
    repo.edit(crate::jit::DISPATCH, |text| text.replace(&["bus.protect_", "code(*page)"].concat(), "true"));
}

/// 自己試験: baseline の読み出しが表を引かない。
fn slow_baseline_loads(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replace(&["self.fast(fast::Access::Load(width), ", "addr);"].concat(), ""));
}
