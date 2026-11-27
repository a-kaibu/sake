//! 訳したコードの影 (レジスタとフラグの、命令の終わりに書き戻す局所変数) の約束。
//!
//! 影は最初に触れた所で命令の前の値に初期化される。Wasm の `if` の中で初めて作ると、条件が
//! 成り立たなかった道では初期化されず、書き戻しで 0 を書いてしまう (CMOV・BSF・CMPXCHG で
//! 実際に起きた誤り)。条件の中でレジスタやフラグを書くのは、同じ関数で条件の前に影を作った
//! とき (`shadow_reg`・`shadow_flags`) だけにする。

use crate::{Repo, Report};

/// 訳す側のコード。
pub(crate) const EMIT: &str = "crates/sake-wasm/src/";
/// 影を作りうる書き込み。
const WRITES: [&str; 5] = [".set_part(", ".set_reg(", ".apply(", ".apply_const(", ".shadow_flags("];
/// 条件の前に影を作る呼び出し。
const SHADOWS: [&str; 2] = [".shadow_reg(", ".shadow_flags("];

fn starts_fn(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") || trimmed.starts_with("pub(super) fn ") || trimmed.starts_with("pub(crate) fn ")
}

/// Wasm の `if` の中で、前に作っていない影へ書かない。
pub fn jit_shadow(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(EMIT, ".rs") {
        let mut depth = 0usize;
        let mut shadowed = false;
        for (at, line) in text.lines().enumerate() {
            if starts_fn(line) {
                depth = 0;
                shadowed = false;
            }
            if depth == 0 && SHADOWS.iter().any(|call| line.contains(call)) {
                shadowed = true;
            }
            if depth > 0 && !shadowed && WRITES.iter().any(|call| line.contains(call)) {
                report.add(path, at.saturating_add(1), "Wasm の if の中で影を初めて作っている。条件の前に shadow_reg / shadow_flags で作るか、set_part_when を使う");
            }
            if line.contains(".open_if()") {
                depth = depth.saturating_add(1);
            }
            if line.contains(".close()") {
                depth = depth.saturating_sub(1);
            }
        }
    }
}

/// 自己試験: `set_part_when` が条件の前に影を作らなくなる。
pub(crate) fn unshadowed(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replace("        self.shadow_reg(at.reg);\n        self.get(when);", "        self.get(when);"));
}
