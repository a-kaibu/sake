//! 速い経路 (kome のソフト TLB) の約束。
//!
//! 翻訳したブロックは、プロセスごとの表に載った頁を直に読み書きする。表はアドレス空間の変更の
//! 通知で古い項目を消すので、sake の対応・保護の変更は全て `Backings` の通知つきの口
//! (`map`・`unmap`・`protect`) を通す。kome を直に呼ぶと、外した頁や権限を狭めた頁へ、ブロックが
//! 表から読み書きし続ける。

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
    if !repo.text(MEM_RS).contains("kome::unmap_observed(kernel, &mut self.tlbs, process, range)") {
        report.add(MEM_RS, 1, "Backings::unmap が速い経路の表へ知らせていない");
    }
}

/// 自己試験: 互換層が kome を直に呼んで対応を外す。
pub(crate) fn direct_unmap(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/vm.rs", |text| text.replacen("env.unmap(&RECORDING, self.core.process, ", &["env.ker", "nel.unmap(self.core.process, "].concat(), 1));
}

/// 自己試験: Backings::unmap が表へ知らせない。
pub(crate) fn unobserved_unmap(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(&["kome::unmap_observed(kernel, &mut self.tlbs, ", "process, range)"].concat(), "kernel.unmap(process, range)"));
}

const EMIT: &str = "crates/sake-wasm/src/emit.rs";
const TIER: &str = "crates/sake-wasm/src/tier/effect.rs";
const FAST: &str = "crates/sake-wasm/src/fast.rs";
const WASMI: &str = "crates/sake-wasmi/src/lib.rs";
const NODE_ENGINE: &str = "crates/sake-node/src/engine.rs";
const ABI: &str = "crates/sake-wasm/src/abi.rs";

/// ブロックの中の速い経路の約束 (行の断片) と、外したときに起きる誤り。
const EMITTED: [(&str, &str, &str); 16] = [
    (EMIT, "self.fast(fast::Access::Load(width), addr);", "baseline の読み出しが表を引かない (全て遅い経路)"),
    (EMIT, "self.fast(fast::Access::Store(width, value.0), addr);", "baseline の書き込みが表を引かない (全て遅い経路)"),
    (TIER, "crate::fast::open(&mut self.code, crate::fast::Access::Load(width), local(self.block, addr), self.entry, self.bases);", "最適化の段の読み出しが表を引かない"),
    (TIER, "crate::fast::open(&mut self.code, crate::fast::Access::Store(width, local(self.block, value)), local(self.block, addr), self.entry, self.bases);", "最適化の段の書き込みが表を引かない"),
    (FAST, "Access::Store(..) | Access::StoreWide(..) => 4,", "書き込みが読み出しの側の印で当たる (翻訳したコードの頁を速い経路で書き、書き換えを見逃す)"),
    (FAST, "    if bytes != 1 {\n        code.push(Instruction::LocalGet(addr));", "頁を跨ぐアクセスが一つ目の頁の項目で当たる (次の頁が領域の中で続いているとは限らない)"),
    (WASMI, "self.missed(bus, access.addr, false)?;", "wasmi の実行器が、遅い経路で答えた読み出しの頁を表に載せない"),
    (WASMI, "Ok(()) if fills => self.missed(bus, access.addr, true)?,", "wasmi の実行器が、遅い経路で答えた書き込みの頁を表に載せない"),
    (WASMI, "let fills = usize::try_from(access.len).is_ok_and(sake_wasm::abi::fills);", "wasmi の実行器が、速い経路で引く長さ (SSE の 8・16 バイトも) の頁を表に載せない (毎回遅い経路)"),
    (NODE_ENGINE, "let fills = sake_wasm::abi::fills(data.len());", "V8 の実行器が、速い経路で引く長さ (SSE の 8・16 バイトも) の頁を表に載せない (毎回遅い経路)"),
    (ABI, "matches!(len, 1 | 2 | 4 | 8 | 16)", "SSE の 8・16 バイトのアクセスの頁を表に載せない (速い経路を持つのに毎回遅い経路)"),
    (WASMI, "bus.missed(addr, write);\n        self.copy_table(bus)", "wasmi の実行器が、表に載せた後で写しを書き直さない (ブロックが古い表を引く)"),
    (WASMI, "        self.copy_table(bus)?;\n        let mut out = Out::default();", "wasmi の実行器が、呼び出しの初めに表を写さない (実行の合間に消した項目で当たる)"),
    (NODE_ENGINE, "bus.missed(addr, false);", "V8 の実行器が、遅い経路で答えた読み出しの頁を表に載せない"),
    (NODE_ENGINE, "bus.missed(addr, true);", "V8 の実行器が、遅い経路で答えた書き込みの頁を表に載せない"),
    (crate::node::SAKE_MJS, "guest: this.memory", "JavaScript がブロックに sake_node.wasm の記憶 (表と領域) を env.guest として渡さない"),
];

/// ブロックは 1・2・4 バイトのアクセスを表で引き、書き込みは書き込みの側の印で照らし、頁を跨ぐ
/// アクセスは遅い経路へ回す。実行器は遅い経路で答えた頁を表に載せ、wasmi は写しを新しく保つ。
pub fn fast_path_emitted(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &EMITTED);
    if !repo.text(crate::jit::DISPATCH).replace("\r\n", "\n").contains("let protected = pages.iter().all(|(page, _)| bus.protect_code(*page));") {
        report.add(crate::jit::DISPATCH, 1, "ブロックを置く前にその頁を翻訳したコードの頁にしていない (速い経路で命令のバイトを書かれる)");
    }
}

/// 自己試験の壊し方。
pub(crate) const EMITTED_BREAKS: [fn(&mut Repo); 5] = [store_reads_read_tag, wasmi_never_fills, wide_never_fills, unprotected_code, slow_baseline_loads];

/// 自己試験: 書き込みが読み出しの側の印で当たる。
fn store_reads_read_tag(repo: &mut Repo) {
    repo.edit(FAST, |text| text.replace(&["Access::Store(..) | Access::StoreWide(..) =", "> 4,"].concat(), "Access::Store(..) | Access::StoreWide(..) => 0,"));
}

/// 自己試験: wasmi の実行器が遅い経路で答えた読み出しの頁を表に載せない。
fn wasmi_never_fills(repo: &mut Repo) {
    repo.edit(WASMI, |text| text.replace(&["self.missed(bus, access.addr, ", "false)?;"].concat(), ""));
}

/// 自己試験: SSE の 8・16 バイトのアクセスの頁を表に載せない。
fn wide_never_fills(repo: &mut Repo) {
    repo.edit(ABI, |text| text.replace(&["1 | 2 | 4 | 8 ", "| 16)"].concat(), "1 | 2 | 4)"));
}

/// 自己試験: ブロックの頁を守らずに置く。
fn unprotected_code(repo: &mut Repo) {
    repo.edit(crate::jit::DISPATCH, |text| text.replace(&["bus.protect_", "code(*page)"].concat(), "true"));
}

/// 自己試験: baseline の読み出しが表を引かない。
fn slow_baseline_loads(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replace(&["self.fast(fast::Access::Load(width), ", "addr);"].concat(), ""));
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

/// 規則: ブロックの速い道。
pub(crate) const EMITTED_RULE: crate::Rule = crate::Rule {
    id: "fast-path-emitted",
    kind: crate::Kind::Pin,
    about: "ブロックは 1・2・4 バイトのアクセスを表で引き、書き込みは書き込みの側で照らし、実行器は遅い経路で答えた頁を表に載せる",
    check: fast_path_emitted,
    breaks: &EMITTED_BREAKS,
};

pub(crate) const CODE_SET_RULE: crate::Rule = crate::Rule {
    id: "fast-path-code-set",
    kind: crate::Kind::Pin,
    about: "翻訳したコードの頁の集まりは実行の間に一つだけ kome から発行し、全てのコードを捨てるときは空にし、プロセスのメモリへのアクセスを作るたびに表を合わせる",
    check: code_set_kept,
    breaks: &[unsynced, reissued, issued_elsewhere],
};

/// 実行器がゲストを動かすアクセスを、その実行の実行権の中のものにする口 (metered.rs の run_once)。
const RUN_ONCE: &str = "crates/sake/src/run/metered.rs";
const IN_RUN: &str = "let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region).with_blocks(blocks).in_run(permit);";
/// Memory が守るときに、覚えた実行権を kome へ渡す口。
const PROTECT_BY: &str = "tlb.protect_code(self.kernel, code, kome::GuestAddr::new(u64::from(page) << PAGE_BITS), self.by)";

/// 翻訳したコードの頁は、それを翻訳する実行の中から守る (自前レビュー kome 282563c §N1)。kome は実行が一つでも
/// あれば実行の外からの保護を拒み、実行の中からでも他の実行があれば拒む。実行器のアクセスに実行権を渡し忘れると、
/// 翻訳したブロックを置けず、いつも遅い経路になる。
pub(crate) const CODE_IN_RUN_RULE: crate::Rule = crate::Rule {
    id: "fast-path-code-in-run",
    kind: crate::Kind::Pin,
    about: "実行器がゲストを動かすメモリへのアクセスは、その実行の実行権を持ち、コードの頁を守るときに kome へ渡す",
    check: code_in_run,
    breaks: &[outside_run, protected_idle],
};

/// 実行器のアクセスが実行権を持ち、守るときにそれを渡すこと。
pub(crate) fn code_in_run(repo: &Repo, report: &mut Report) {
    if !repo.text(RUN_ONCE).contains(IN_RUN) {
        report.add(RUN_ONCE, 1, "実行器がゲストを動かすアクセスに実行権を渡していない (コードの頁を守れず、翻訳したブロックを置けない)");
    }
    if !repo.text(MEM_RS).contains(PROTECT_BY) {
        report.add(MEM_RS, 1, "コードの頁を守るときに、アクセスの覚えた実行権を kome へ渡していない");
    }
}

/// 自己試験: 実行器のアクセスに実行権を渡さない。
fn outside_run(repo: &mut Repo) {
    repo.edit(RUN_ONCE, |text| text.replace(IN_RUN, "let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region).with_blocks(blocks);"));
}

/// 自己試験: いつも実行の外として守る。
fn protected_idle(repo: &mut Repo) {
    repo.edit(MEM_RS, |text| text.replace(PROTECT_BY, "tlb.protect_code(self.kernel, code, kome::GuestAddr::new(u64::from(page) << PAGE_BITS), kome::Translator::Idle)"));
}

/// 規則: sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通す。
pub(crate) const OBSERVED_RULE: Rule = Rule {
    id: "fast-path-observed",
    kind: crate::Kind::Pin,
    about: "sake の対応・保護の変更は、速い経路の表へ知らせる Backings の口を通す",
    check: fast_path_observed,
    breaks: &[direct_unmap, unobserved_unmap],
};
