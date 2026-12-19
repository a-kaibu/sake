//! ブロックのつなぎ (Next で抜けたブロックが、ホストへ返らずに次のブロックへ末尾呼び出しで移る) の約束。
//!
//! つないで移った後は、ホストが見るのは入口のブロックだけである。そこで、書き込みは状態の記憶の
//! RUNNING (走っているブロックの先頭) で照らし、書き込みが見張った頁 (つないだブロックの頁) に
//! 届いたらその場で全てのつなぎを外す。どれかが欠けると、書き換えた命令の古い翻訳へ移る。

use crate::{Repo, Report, Rule};
use crate::jit::starts_fn;

/// 翻訳の置き場。
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";

const WASMI: &str = "crates/sake-wasmi/src/lib.rs";
const NODE_ENGINE: &str = "crates/sake-node/src/engine.rs";
const ADAPTER: &str = "crates/sake-wasm/src/adapter.rs";

/// 規則 jit-link の自己試験。
pub(crate) const BREAKS: [fn(&mut Repo); 11] =
    [entry_only, kept_links, no_running, linked_across_runs, release_linked, block_imports_table, wasmi_blocks_get_table, node_blocks_get_table, node_drop_keeps_links, node_release_keeps_links, links_while_covering];

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 11] = [
    (WASMI, "let running = if running == code.span.start { code } else { chain.running(running).ok_or(Failure::State)? };", "wasmi の実行器が、つないで移ったブロックの書き込みを入口のブロックに照らす (RUNNING を引く)"),
    (WASMI, "if bus.watched_writes() != watched {", "wasmi の実行器が、つないだブロックの頁への書き込みでつなぎを外さない"),
    (NODE_ENGINE, "let Some(code) = (if load { Some(lent.code) } else { running(lent, running_at) }) else { return -1 };", "V8 の実行器が、つないで移ったブロックの書き込みを入口のブロックに照らす"),
    (NODE_ENGINE, "if bus.watched_writes() != watched {", "V8 の実行器が、つないだブロックの頁への書き込みでつなぎを外さない"),
    (ADAPTER, "body.instruction(&Instruction::I32Load(crate::emit::at(RUNNING, 2)));", "受け口が書き込みに RUNNING を渡さない"),
    (crate::node::SAKE_MJS, "exports.sake_jit_memory(load ? 1 : 0, addr, len, running)", "JavaScript が長い書き込みに RUNNING を渡さない"),
    (DISPATCH, "        self.unlink();\n        bus.unwatch();\n", "実行の始まりでつなぎと見張りを外さない (実行の合間のホストの書き込み・変わった境界を見ない)"),
    (DISPATCH, "if matches!(entry.tier, Tier::Baseline(_)) {", "走った回数を数えている baseline のブロックをつなぐ (つないで移ると数えない)"),
    (DISPATCH, "if self.coverage.is_some() || self.chain.holder(slot) == Some(start) {", "段の記録を取る間にブロックをつなぐ (つないで移ったブロックが実行した命令を、どの段が実行したかに数えない)"),
    (NODE_ENGINE, "    fn drop(&mut self) {\n        imports::unlink();\n", "V8 の実行器を捨てても表が空にならない (表は Sake が実行をまたいで持つので、次の実行が前の実行の翻訳へ移る)"),
    (NODE_ENGINE, "        if self.linked {\n            self.unlink();\n        }\n        let bytes", "V8 の実行器が、表に残った module を返す (返した module へ表から移る)"),
];

/// つないで移ったブロックの書き込みは走っているブロックに照らし、見張った頁を書いたら外す。置き場から
/// module を返す関数は、返す前につなぎを外す (外した module へ表から移らない)。
pub fn jit_link(repo: &Repo, report: &mut Report) {
    link_table_owner(repo, report);
    report.keeps(repo, &KEEPS);
    let text = repo.text(DISPATCH);
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = lines.iter().enumerate().filter(|(_, line)| starts_fn(line)).map(|(at, _)| at).collect();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index.saturating_add(1)).copied().unwrap_or(lines.len());
        let Some(body) = lines.get(*start..end) else { continue };
        // 置き場に置く前の module (`module`) は表に無いので、外さずに返してよい。
        let releases = body.iter().position(|line| line.contains("self.engine.release(") && !line.contains("self.engine.release(module);"));
        let unlinks = body.iter().position(|line| line.contains("self.unlink();"));
        if let Some(release) = releases
            && !unlinks.is_some_and(|unlink| unlink < release)
        {
            report.add(DISPATCH, start.saturating_add(release).saturating_add(1), "module を実行器へ返す前に self.unlink() でつなぎを外していない");
        }
    }
}

/// 自己試験: wasmi の実行器が書き込みを入口のブロックに照らす。
pub(crate) fn entry_only(repo: &mut Repo) {
    repo.edit(WASMI, |text| text.replace(&["let running = if running == code.span.start { code } else { chain.running(running)", ".ok_or(Failure::State)? };"].concat(), "let running = code;"));
}

/// 自己試験: V8 の実行器が見張った頁への書き込みでつなぎを外さない。
pub(crate) fn kept_links(repo: &mut Repo) {
    repo.edit(NODE_ENGINE, |text| text.replace(&["if bus.watched_writes() ", "!= watched {"].concat(), "if false {"));
}

/// 自己試験: 受け口が RUNNING を渡さない。
pub(crate) fn no_running(repo: &mut Repo) {
    repo.edit(ADAPTER, |text| text.replace(&["body.instruction(&Instruction::I32Load(crate::emit::at(RUN", "NING, 2)));"].concat(), "body.instruction(&Instruction::I32Const(0));"));
}

/// 自己試験: 実行の始まりでつなぎを外さない。
pub(crate) fn linked_across_runs(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["        self.unlink();\n        bus.unw", "atch();\n"].concat(), "        bus.unwatch();\n"));
}

/// 自己試験: 置き場から外した module を、つないだまま返す。
pub(crate) fn release_linked(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replacen(&["        self.unlink", "();\n        if let Some(entry) = self.blocks.remove(&start) {"].concat(), "        if let Some(entry) = self.blocks.remove(&start) {", 1));
}

/// 自己試験: V8 の実行器を捨てても表を空にしない。
pub(crate) fn node_drop_keeps_links(repo: &mut Repo) {
    repo.edit(NODE_ENGINE, |text| text.replacen(&["    fn drop(&mut self) {\n        imports::un", "link();\n"].concat(), "    fn drop(&mut self) {\n", 1));
}

/// 自己試験: V8 の実行器が表に残った module を返す。
pub(crate) fn node_release_keeps_links(repo: &mut Repo) {
    repo.edit(NODE_ENGINE, |text| text.replacen(&["        if self.linked {\n            self.un", "link();\n        }\n"].concat(), "", 1));
}

/// 自己試験: 段の記録を取る間もブロックをつなぐ。
pub(crate) fn links_while_covering(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replacen(&["if self.coverage.is_some() || self.chain.holder(slot) == Some(st", "art) {"].concat(), "if self.chain.holder(slot) == Some(start) {", 1));
}

/// つなぎの module。
const CHAIN: &str = "crates/sake-wasm/src/chain.rs";
/// wasmi の実行器が表をつなぎの module にだけ渡す行。
const WASMI_TABLE: &str = "chaining.define(\"env\", \"links\", links)?;";
/// JavaScript がつなぎの module にだけ表を渡す行の断片。
const MJS_TABLE: &str = "{ env: { state, links: this.links } }";

/// つなぎの表を import するのはつなぎの module だけ。ブロックの module (sake-wasm の他の場所) は表を
/// import せず、実行器はブロックの import に表を渡さない。ブロックが表を import すると、V8 では
/// Instance ごとに表の大きさの分の仕事が増え、表を import した Instance の数だけ `Table.set` が重くなる
/// (docs/measurements.md「つなぎの表を一つの module に持たせる」)。
fn link_table_owner(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(crate::jit::EMIT, ".rs") {
        if path == CHAIN {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("EntityType::Table(") {
                report.add(path, at.saturating_add(1), "つなぎの module の外の module が表を import している (ブロックは env.chain を import する)");
            }
        }
    }
    if !repo.text(CHAIN).contains("EntityType::Table(") {
        report.add(CHAIN, 1, "つなぎの module が表を import していない");
    }
    let wasmi = repo.text(WASMI);
    if !wasmi.contains(WASMI_TABLE) {
        report.add(WASMI, 1, format!("`{WASMI_TABLE}` が無い: wasmi の実行器が表をつなぎの module に渡さない"));
    }
    for (at, line) in wasmi.lines().enumerate() {
        if line.contains("\"links\"") && !line.contains(WASMI_TABLE) {
            report.add(WASMI, at.saturating_add(1), "wasmi の実行器が表をつなぎの module 以外に渡している");
        }
    }
    let mjs = repo.text(crate::node::SAKE_MJS);
    if !mjs.contains(MJS_TABLE) {
        report.add(crate::node::SAKE_MJS, 1, format!("`{MJS_TABLE}` が無い: JavaScript が表をつなぎの module に渡さない"));
    }
    for (at, line) in mjs.lines().enumerate() {
        if line.contains("links: this.links") && !line.contains(MJS_TABLE) {
            report.add(crate::node::SAKE_MJS, at.saturating_add(1), "JavaScript が表をつなぎの module 以外 (ブロックの import) に渡している");
        }
    }
}

/// 自己試験: ブロックの module が表を import する。
pub(crate) fn block_imports_table(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/head.rs", |text| {
        text.replacen(
            "        module_imports.import(\"env\", \"guest\", EntityType::Memory(crate::emit::SHARED_MEMORY));\n",
            "        module_imports.import(\"env\", \"guest\", EntityType::Memory(crate::emit::SHARED_MEMORY));\n        module_imports.import(\"env\", \"links\", EntityType::Table(crate::chain::table_type()));\n",
            1,
        )
    });
}

/// 自己試験: wasmi の実行器がブロックの linker に表を置く。
pub(crate) fn wasmi_blocks_get_table(repo: &mut Repo) {
    repo.edit(WASMI, |text| text.replacen(WASMI_TABLE, "chaining.define(\"env\", \"links\", links)?;\n    linker.define(\"env\", \"links\", links)?;", 1));
}

/// 自己試験: JavaScript がブロックの import に表を渡す。
pub(crate) fn node_blocks_get_table(repo: &mut Repo) {
    repo.edit(crate::node::SAKE_MJS, |text| text.replacen("guest: this.memory, chain: chain.exports.chain,", "guest: this.memory, links: this.links, chain: chain.exports.chain,", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "jit-link",
    kind: crate::Kind::Pin,
    about: "つないで移ったブロックの書き込みは走っているブロックに照らし、見張った頁を書いたらつなぎを外し、module を返す前に外す。表を import するのはつなぎの module だけ",
    check: jit_link,
    breaks: &BREAKS,
};
