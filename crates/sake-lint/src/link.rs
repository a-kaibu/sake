//! つなぎの表 (ブロックが Next で抜けた先のブロックへ末尾呼び出しで移るための表) の持ち主の約束。
//!
//! 表を import するのはつなぎの module だけで、実行器はブロックの import に表を渡さない。ブロックの書き込みで
//! つなぎを外すこと・module を返す前に外すことは試験 (docs/guards.toml の jit-link) が確かめる。実行をまたいで
//! つなぎを残すのは封じた印が保たれたときだけであることは規則 links-kept-sealed (下) が確かめる。

use crate::{Repo, Report, Rule};

const WASMI: &str = "crates/sake-wasmi/src/lib.rs";

/// つなぎの module。
const CHAIN: &str = "crates/sake-wasm/src/chain.rs";
/// wasmi の実行器が表をつなぎの module にだけ渡す行。
const WASMI_TABLE: &str = "chaining.define(\"env\", \"links\", links)?;";
/// JavaScript がつなぎの module にだけ表を渡す行の断片。
const MJS_TABLE: &str = "{ env: { state, guest: this.memory, links: this.links, blocks: this.blockTable } }";

/// つなぎの表を import するのはつなぎの module だけ。ブロックの module (sake-wasm の他の場所) は表を
/// import せず、実行器はブロックの import に表を渡さない。ブロックが表を import すると、V8 では
/// Instance ごとに表の大きさの分の仕事が増え、表を import した Instance の数だけ `Table.set` が重くなる
/// (docs/measurements.md「つなぎの表を一つの module に持たせる」)。
pub fn link_table_owner(repo: &Repo, report: &mut Report) {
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
        if (line.contains("links: this.links") || line.contains("blocks: this.blockTable")) && !line.contains(MJS_TABLE) {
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
    id: "link-table-owner",
    kind: crate::Kind::Structure,
    about: "つなぎの表を import するのはつなぎの module だけで、wasmi の実行器と JavaScript は表をつなぎの module にだけ渡す",
    check: link_table_owner,
    breaks: &[block_imports_table, wasmi_blocks_get_table, node_blocks_get_table],
};
