//! 規則 `block-limit`: ブロックの命令の数の上限は翻訳の形 (`TargetProfile::block_limit`) の一つだけ (レビュー 4db864a F01)。
//!
//! 参照実行器の区切り・baseline・最適化の段が別々の上限を持つと、上限を変えて比べる実験の条件と実際の条件が
//! 食い違う (最適化の段だけ固定の 64 を使っていた)。上限は `sake_cpu::exec::BlockLimit` の値で、持ち上げも
//! 翻訳も引数で受け取る。ここは既定の上限 `BlockLimit::MAX` を翻訳の形の定数 (emit.rs) と `Compiler::new`
//! (compiler.rs) の外で使うこと、実行の統括 (dispatch) が上限を渡さずにコンパイラを作ることを探す。

use crate::{Repo, Report, Rule};

/// 既定の上限を書いてよいファイルと、その行に含まれるべき断片 (翻訳の形の定数と、コンパイラの既定)。
const DEFAULTS: [(&str, &str); 3] = [("crates/sake-wasm/src/wide/dispatch.rs", "pub const "), ("crates/sake-wasm/src/emit.rs", "pub const "), ("crates/sake-wasm/src/compiler.rs", "Self { head:")];
/// 上限を受け取って翻訳する製品の crate。
const SCOPES: [&str; 5] = ["crates/sake-wasm/src/", "crates/sake-ssa/src/", "crates/sake-bench/src/", "crates/sake-census/src/", "crates/sake/src/"];
/// 実行の統括。
const DISPATCH: &str = "crates/sake-wasm/src/dispatch";

/// 上限の既定値を翻訳の形の外で使わず、統括のコンパイラは翻訳の形の上限を受け取る。
fn block_limit(repo: &Repo, report: &mut Report) {
    for scope in SCOPES {
        for (path, line_no, code) in repo.code_lines(scope, &[]) {
            if code.contains("BlockLimit::MAX") && !DEFAULTS.iter().any(|(file, part)| path == *file && code.contains(part)) {
                report.add(path, line_no, "既定の上限 BlockLimit::MAX を使っている (翻訳の形の block_limit を受け取る)");
            }
            let made: usize = ["Compiler::default()", "Compiler::shaped(", "Compiler::new("].iter().map(|made| code.matches(made).count()).sum();
            if path.starts_with(DISPATCH) && made > code.matches(".with_limit(").count() {
                report.add(path, line_no, "実行の統括が上限を渡さずにコンパイラを作る (.with_limit(翻訳の形の block_limit))");
            }
        }
    }
}

/// 規則 block-limit と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "block-limit",
    kind: crate::Kind::Structure,
    about: "ブロックの命令の数の上限は翻訳の形の block_limit だけ: 参照実行器・baseline・最適化の段が同じ値を受け取り、既定の上限を他で書かない",
    check: block_limit,
    breaks: &[
        |repo| repo.edit("crates/sake-wasm/src/dispatch/stages.rs", |text| text.replacen("Compiler::shaped(Shape::Double).with_limit(limit)", "Compiler::default()", 1)),
        |repo| repo.edit("crates/sake-wasm/src/dispatch/stages.rs", |text| text.replacen("Compiler::shaped(Shape::Extended).with_limit(limit)", "Compiler::shaped(Shape::Extended)", 1)),
        |repo| repo.edit("crates/sake-wasm/src/compiler.rs", |text| text.replacen("lift_bytes(start, bytes, gate, self.limit)", "lift_bytes(start, bytes, gate, BlockLimit::MAX)", 1)),
        |repo| repo.edit("crates/sake-bench/src/codegen.rs", |text| text.replacen("sake_wasm::TargetProfile::OPTIMIZING.block_limit", "sake_wasm::compiler::BlockLimit::MAX", 1)),
        |repo| repo.edit("crates/sake-wasm/src/tier.rs", |text| text.replacen("sake_ssa::lift::lift(bus, eip, gate, limit)", "sake_ssa::lift::lift(bus, eip, gate, sake_cpu::exec::BlockLimit::MAX)", 1)),
    ],
};
