//! sake-census: 生成した命令を数える。
//!
//! 最適化の段の Wasm の関数を命令の種類ごとに (全てと、抜け道を通らない筋で) 数え、Guest SSA の
//! ブロックの演算を、本筋・フラグだけの仕事・途中の出口だけの仕事に分けて数える。生成命令数のゲート
//! (sake-bench の codegen) とプロファイラー (熱いブロックの生成命令数) が使う。

use sake_num::Clamped;
use sake_ssa::demand::state_uses;
use sake_ssa::ir::{Block, Effect, Input, Node, Value};
use wasmparser::{Operator, Parser, Payload, TypeRef};

mod operators;
#[cfg(test)]
mod tests;

use self::operators::{alu, float, simd};
mod kind;
pub use kind::Kind;
use kind::{kind, memarg};
mod ssa;
pub use ssa::{SsaCensus, ssa_census};

/// Wasm の関数の中身の数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// 種類ごとの全ての命令の数 ([`Kind::ALL`] の順)。
    pub all: [u64; Kind::ALL.len()],
    /// 種類ごとの、抜け道を通らない筋の命令の数。
    pub path: [u64; Kind::ALL.len()],
    /// code section の関数の本体のバイト数。
    pub bytes: u64,
    /// 命令の一覧 (筋の命令には `>` を付け、入れ子の深さで字下げする)。
    pub listing: String,
}

/// 関数の命令の列 `ops` のうち、抜け道を通らない筋の命令の印。`if` は成り立たない (出口へ行かない)、
/// `br_if` は移らない、`br` は外のブロックの後へ移り (ループへ戻るなら、そこで終わる)、`return` と末尾
/// 呼び出しで終わる。
///
/// # 契約
/// - 後: 筋の命令ごとに真の表 (`ops` と同じ長さ) @test(the_path_skips_exits_and_follows_branches_out)
#[must_use]
pub fn path(ops: &[Operator<'_>]) -> Vec<bool> {
    let ends = ends(ops);
    let mut on = vec![false; ops.len()];
    // 開いているブロック・ループの始まり。
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0usize;
    while let Some(op) = ops.get(at) {
        if let Some(slot) = on.get_mut(at) {
            *slot = true;
        }
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. }) {
            open.push(at);
        } else if matches!(op, Operator::If { .. }) {
            at = ends.get(at).copied().flatten().unwrap_or(ops.len());
        } else if matches!(op, Operator::End) {
            if open.pop().is_none() {
                break;
            }
        } else if let Operator::Br { relative_depth } = op {
            let depth = usize::clamped(*relative_depth);
            let Some(keep) = open.len().checked_sub(depth.saturating_add(1)) else { break };
            let Some(target) = open.get(keep).copied() else { break };
            if matches!(ops.get(target), Some(Operator::Loop { .. })) {
                break;
            }
            open.truncate(keep);
            at = ends.get(target).copied().flatten().unwrap_or(ops.len());
        } else if matches!(op, Operator::Return | Operator::ReturnCall { .. } | Operator::ReturnCallIndirect { .. } | Operator::Unreachable) {
            break;
        }
        at = at.saturating_add(1);
    }
    on
}

/// ブロック・ループ・`if` の始まりごとに、対応する `end` の位置。
fn ends(ops: &[Operator<'_>]) -> Vec<Option<usize>> {
    let mut ends = vec![None; ops.len()];
    let mut open: Vec<usize> = Vec::new();
    for (at, op) in ops.iter().enumerate() {
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. }) {
            open.push(at);
        } else if matches!(op, Operator::End)
            && let Some(start) = open.pop()
            && let Some(slot) = ends.get_mut(start)
        {
            *slot = Some(at);
        }
    }
    ends
}

/// 命令の文字列 (読み書きは名前と記憶と位置だけ)。
fn op_text(op: &Operator<'_>) -> String {
    let text = format!("{op:?}");
    match memarg(op) {
        Some((memory, offset)) => format!("{} m{memory}+{offset}", text.split(' ').next().unwrap_or_default()),
        None => text,
    }
}

/// ブロックの module `module` の、export した関数 `run` の中身を数える (次のブロックへ移る関数は、どのブロックも同じなので数えない)。
///
/// # 契約
/// - 拒む: 読めない module か、関数 `run` を export していなければ、その理由
/// - 後: 関数 `run` の命令の種類ごとの数 (全てと筋)、本体のバイト数、一覧 @test(the_census_sorts_each_operator_into_its_kind)
pub fn census(module: &[u8]) -> Result<Census, String> {
    let mut imports: Vec<&str> = Vec::new();
    let mut bodies = Vec::new();
    let mut run = None;
    for payload in Parser::new(0).parse_all(module) {
        let payload = payload.map_err(|error| format!("module を読めない: {error}"))?;
        // 型・関数・記憶・export などの section は数えない。
        if let Payload::ImportSection(reader) = payload {
            for import in reader.into_imports() {
                let import = import.map_err(|error| format!("import: {error}"))?;
                if matches!(import.ty, TypeRef::Func(_)) {
                    imports.push(import.name);
                }
            }
        } else if let Payload::ExportSection(reader) = payload {
            for export in reader {
                let export = export.map_err(|error| format!("export: {error}"))?;
                if export.name == "run" {
                    run = usize::try_from(export.index).ok();
                }
            }
        } else if let Payload::CodeSectionEntry(body) = payload {
            bodies.push(body);
        }
    }
    let Some(body) = run.and_then(|run| run.checked_sub(imports.len())).and_then(|at| bodies.get(at)) else { return Err("関数 run を export していない".to_owned()) };
    let mut ops = Vec::new();
    let mut reader = body.get_operators_reader().map_err(|error| format!("本体: {error}"))?;
    while !reader.eof() {
        ops.push(reader.read().map_err(|error| format!("命令: {error}"))?);
    }
    let on = path(&ops);
    let mut census = Census { bytes: body.range().end.saturating_sub(body.range().start), ..Census::default() };
    let mut depth = 0usize;
    for (op, on) in ops.iter().zip(&on) {
        let slot = kind(op, &imports).slot();
        if let Some(count) = census.all.get_mut(slot) {
            *count = count.saturating_add(1);
        }
        if *on && let Some(count) = census.path.get_mut(slot) {
            *count = count.saturating_add(1);
        }
        if matches!(op, Operator::End | Operator::Else) {
            depth = depth.saturating_sub(1);
        }
        let mark = if *on { '>' } else { ' ' };
        census.listing.push_str(&format!("{mark} {}{}\n", "  ".repeat(depth), op_text(op)));
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::Else) {
            depth = depth.saturating_add(1);
        }
    }
    Ok(census)
}

