//! 演算の一覧 (`ALL`) が列挙の全ての種類を一度ずつ持つこと。
//!
//! sake-ssa の `Bin::ALL`・`Un::ALL`・`Wide::ALL` は、SMT の式と評価が同じ意味であることを確かめる試験
//! (`smt_operations_mean_what_eval_computes`) と無作為なブロックの生成が回す一覧で、`Unlifted::ALL` は持ち上げない
//! 命令の台帳 (docs/ssa-ops.toml) と照らす一覧。種類を足して一覧に足し忘れると、その種類は試験にも台帳にも
//! 現れない (配列の長さは型で決まるが、足し忘れた種類の代わりに別の種類を二度書いても通る)。

use quote::ToTokens;

use crate::{Repo, Report, Rule};

/// (ファイル, 列挙の名前)。
const LISTS: [(&str, &str); 4] = [("crates/sake-ssa/src/ir.rs", "Bin"), ("crates/sake-ssa/src/support.rs", "Unlifted"), ("crates/sake-ssa/src/ir.rs", "Un"), ("crates/sake-ssa/src/ir.rs", "Wide")];

/// 列挙 `name` の種類と、その `impl` の `ALL` に並ぶ種類 (書いた順)。
fn variants_and_list(file: &syn::File, name: &str) -> (Vec<String>, Vec<String>) {
    let mut variants = Vec::new();
    let mut listed = Vec::new();
    for item in &file.items {
        if let syn::Item::Enum(found) = item
            && found.ident == name
        {
            variants = found.variants.iter().map(|variant| variant.ident.to_string()).collect();
        }
        if let syn::Item::Impl(block) = item
            && block.trait_.is_none()
            && block.self_ty.to_token_stream().to_string() == name
        {
            for inner in &block.items {
                if let syn::ImplItem::Const(constant) = inner
                    && constant.ident == "ALL"
                    && let syn::Expr::Array(array) = &constant.expr
                {
                    listed = array.elems.iter().map(|element| element.to_token_stream().to_string().rsplit(' ').next().unwrap_or("").to_owned()).collect();
                }
            }
        }
    }
    (variants, listed)
}

/// 列挙の全ての種類が `ALL` に一度ずつ並ぶ。
pub fn all_listed(repo: &Repo, report: &mut Report) {
    for (path, name) in LISTS {
        let Ok(file) = syn::parse_file(repo.text(path)) else {
            report.add(path, 1, "Rust として読めない");
            continue;
        };
        let (variants, listed) = variants_and_list(&file, name);
        if variants.is_empty() || listed.is_empty() {
            report.add(path, 1, format!("列挙 {name} かその一覧 {name}::ALL が無い"));
            continue;
        }
        for variant in &variants {
            let count = listed.iter().filter(|entry| *entry == variant).count();
            if count != 1 {
                report.add(path, 1, format!("{name}::ALL に {name}::{variant} が {count} 回並ぶ (一度ずつ並べる。試験と台帳が回す一覧)"));
            }
        }
    }
}

/// 自己試験: 足した演算を一覧に足し忘れ、別の演算を二度書く。
pub(crate) fn forgotten_bin(repo: &mut Repo) {
    repo.edit(LISTS[0].0, |text| text.replacen("Bin::Mul, Bin::MulHigh, Bin::MulHighU];", "Bin::Mul, Bin::MulHigh, Bin::Mul];", 1));
}

/// 自己試験: 持ち上げない種類を一覧から落とし、別の種類を二度書く。
pub(crate) fn forgotten_unlifted(repo: &mut Repo) {
    repo.edit(LISTS[1].0, |text| text.replacen("        Unlifted::Cpuid,\n    ];", "        Unlifted::X87,\n    ];", 1));
}

/// 自己試験: 単項演算を一覧から落とす。
pub(crate) fn forgotten_un(repo: &mut Repo) {
    repo.edit(LISTS[2].0, |text| text.replacen("[Un::Ctz, Un::Clz];", "[Un::Ctz, Un::Ctz];", 1));
}

/// 自己試験: 64 ビットの割り算を一覧から落とす。
pub(crate) fn forgotten_wide(repo: &mut Repo) {
    repo.edit(LISTS[3].0, |text| text.replacen("Wide::OverU, Wide::OverS];", "Wide::OverU, Wide::OverU];", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "all-listed",
    kind: crate::Kind::Pin,
    about: "sake-ssa の Bin::ALL・Un::ALL・Wide::ALL・Unlifted::ALL は列挙の全ての種類を一度ずつ並べる (SMT と評価の試験、持ち上げない命令の台帳が回す一覧)",
    check: all_listed,
    breaks: &[forgotten_bin, forgotten_unlifted, forgotten_un, forgotten_wide],
};
