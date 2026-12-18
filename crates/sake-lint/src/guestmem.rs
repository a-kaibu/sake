//! ゲストのメモリの読み書きは crates/sake/src/win/abi.rs にまとめる。`Env::mem` を直に呼ぶファイルは
//! docs/guest-memory.toml に載る今あるものだけで、台帳は減らす一方にする。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// ゲストのメモリを触る層。
const ABI_RS: &str = "crates/sake/src/win/abi.rs";
/// `Env::mem` を直に呼んでよい (まだ abi へ移していない) ファイルの台帳。
const LEDGER: &str = "docs/guest-memory.toml";
/// 製品のコード。
const PRODUCT: &str = "crates/sake/src/";
/// `Env::mem` の呼び出し。
const CALL: &str = ".mem(";

/// 台帳の形。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    /// まだ abi へ移していないファイル。
    files: Vec<Spanned<String>>,
}

/// abi の外で `Env::mem` を呼ぶのは台帳のファイルだけで、台帳の行はどれも今も呼ぶファイル。
pub(crate) fn guest_memory(repo: &Repo, report: &mut Report) {
    let Some(loaded) = doc::load::<Ledger>(repo, LEDGER, report) else { return };
    let ledger: Vec<(usize, &str)> = loaded.value.files.iter().map(|file| (loaded.line(file), file.get_ref().as_str())).collect();
    for (path, text) in repo.under(PRODUCT, ".rs") {
        if path == ABI_RS {
            continue;
        }
        let Some(at) = text.find(CALL) else { continue };
        if !ledger.iter().any(|(_, entry)| *entry == path) {
            let line = text.get(..at).map_or(0, |before| before.lines().count()).max(1);
            report.add(path, line, format!("ゲストのメモリを Env::mem で直に触る ({ABI_RS} の関数で読み書きする)"));
        }
    }
    let mut previous = "";
    for (line, entry) in ledger {
        if !repo.text(entry).contains(CALL) {
            report.add(LEDGER, line, format!("{entry} はもう Env::mem を呼ばない (行を消す)"));
        }
        if entry <= previous {
            report.add(LEDGER, line, format!("{entry} が並び順 (LC_ALL=C sort) でないか重なる"));
        }
        previous = entry;
    }
}

/// 規則 guest-memory と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-memory",
    kind: crate::Kind::Structure,
    about: "ゲストのメモリは crates/sake/src/win/abi.rs の関数で読み書きし、Env::mem を直に呼ぶのは docs/guest-memory.toml に載る (減らす一方の) ファイルだけ",
    check: guest_memory,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/gdi/blend.rs", "fn peek(win: &Windows, env: &mut Env<'_>) -> Result<Result<u32, MemFault>, End> { env.mem(win.process, |mem| mem.read_u32(Va::new(0))) }"),
        |repo| repo.edit(LEDGER, |text| text.replacen("files = [\n", "files = [\n    \"crates/sake/src/win/gdi/blend.rs\",\n", 1)),
        |repo| repo.edit(LEDGER, |text| text.replacen("    \"crates/sake/src/win/affinity.rs\",\n", "", 1).replacen("]", "    \"crates/sake/src/win/affinity.rs\",\n]", 1)),
    ],
};
