//! Node のホストの約束: Rust (crates/sake-node) と JavaScript (node/sake.mjs) の間の関数の名前と、
//! 状態の記憶の位置が一致すること。違えば、読み込みの時か、ブロックを呼んだ時に初めて壊れる。

use crate::{Repo, Report};

/// JavaScript が与える関数の宣言。
pub(crate) const IMPORTS_RS: &str = "crates/sake-node/src/imports.rs";
/// JavaScript から呼ぶ関数。
pub(crate) const EXPORTS_RS: &str = "crates/sake-node/src/exports.rs";
/// 受け渡しの領域の大きさ。
const ENGINE_RS: &str = "crates/sake-node/src/engine.rs";
/// 状態の記憶の位置。
const ABI_RS: &str = "crates/sake-wasm/src/abi.rs";
/// JavaScript のホスト。
pub(crate) const SAKE_MJS: &str = "node/sake.mjs";

/// `text` の中の `prefix` に続く数。
fn number_after(text: &str, prefix: &str) -> Option<u64> {
    let rest = text.lines().find_map(|line| line.trim_start().strip_prefix(prefix))?;
    rest.trim_end_matches(';').trim().parse().ok()
}

/// `unsafe extern "C"` の区画で宣言した関数の名前。
fn imported(text: &str) -> Vec<(String, usize)> {
    let mut inside = false;
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.starts_with("unsafe extern \"C\" {") {
            inside = true;
        } else if inside && line.starts_with('}') {
            inside = false;
        } else if let Some(name) = line.trim_start().strip_prefix("fn ").filter(|_| inside).and_then(|rest| rest.split('(').next()) {
            names.push((name.to_owned(), at.saturating_add(1)));
        }
    }
    names
}

/// JavaScript が呼ぶ `exports.sake_*` の名前。
fn called(text: &str) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        for piece in line.split("exports.").skip(1) {
            let name: String = piece.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if name.starts_with("sake_") {
                names.push((name, at.saturating_add(1)));
            }
        }
    }
    names
}

/// Rust と JavaScript の関数の名前と、状態の記憶の位置が一致する。
pub fn node_contract(repo: &Repo, report: &mut Report) {
    let script = repo.text(SAKE_MJS);
    let imports = imported(repo.text(IMPORTS_RS));
    if imports.is_empty() {
        report.add(IMPORTS_RS, 1, "JavaScript が与える関数の宣言 (unsafe extern \"C\") が無い");
    }
    for (name, line) in &imports {
        if !script.contains(&format!("      {name}: (")) {
            report.add(IMPORTS_RS, *line, format!("{name} を {SAKE_MJS} の imports() が与えていない"));
        }
    }
    let exports = repo.text(EXPORTS_RS);
    for (name, line) in called(script) {
        if !exports.contains(&format!("pub extern \"C\" fn {name}(")) {
            report.add(SAKE_MJS, line, format!("{name} は {EXPORTS_RS} に無い"));
        }
    }
    let abi = repo.text(ABI_RS);
    let pairs = [
        ("const STATE_LEN = ", abi, "pub const STATE_LEN: usize = "),
        ("const SCRATCH = ", abi, "pub const SCRATCH: u32 = "),
        ("const SCRATCH_LEN = ", repo.text(ENGINE_RS), "pub const SCRATCH_LEN: usize = "),
        ("const SCRATCH_LEN = ", abi, "pub const SCRATCH_BYTES: u32 = "),
    ];
    for (js, rust_text, rust) in pairs {
        let (left, right) = (number_after(script, js), number_after(rust_text, rust));
        if left.is_none() || left != right {
            report.add(SAKE_MJS, 1, format!("`{js}` ({left:?}) が Rust の `{rust}` ({right:?}) と違う"));
        }
    }
}

/// 自己試験: JavaScript が関数を一つ与えなくなる。
pub(crate) fn missing_import(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("      host_now: (", "      host_clock: ("));
}

/// 自己試験: JavaScript が無い関数を呼ぶ。
pub(crate) fn missing_export(repo: &mut Repo) {
    repo.edit(EXPORTS_RS, |text| text.replace("pub extern \"C\" fn sake_jit_scratch(", "pub extern \"C\" fn sake_scratch("));
}

/// 自己試験: 状態の記憶の大きさが食い違う。
pub(crate) fn state_size(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const STATE_LEN = 96;", "const STATE_LEN = 92;"));
}
