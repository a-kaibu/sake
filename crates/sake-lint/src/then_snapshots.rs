//! 規則 `then-snapshots`: 呼び返しの続き (`Then`) に、呼び返しの前に並べたオブジェクトの番地を生のまま持たない。
//!
//! 呼び返しの中でゲストはオブジェクトを手放し (参照が尽きれば消える)、同じ番地に別のオブジェクトを作りうる。並べたときに
//! 確かめた「オブジェクトがある」を続きが信じると、戻った後に無いオブジェクトを内部の障害として止まるか、別の
//! オブジェクトを渡す (Ekuma が「確かめた直後に JavaScript が走って中身が変わったのに最初の確認を信じる」誤りを、
//! コードを実行しない層を型で分けて止めたのと同じ形の誤り)。並べたものは照らし直す型
//! (`crate::win::ddraw::search::Listed` の `live`) で持つ。ここは `Then` と、面の列挙の続き (`search.rs` の型) の欄に `Vec<u32>` が無いことを確かめる
//! (実機の答えは guest/ddenumref.golden)。

use quote::ToTokens;

use crate::{Repo, Report, Rule};

const CALLBACK: &str = "crates/sake/src/win/callback.rs";

/// 呼び返しの続きの型を定めるファイル: `Then` と、`Then` が一つの欄で持つ面の列挙の続き。
const WALK: &str = "crates/sake/src/win/ddraw/search.rs";

/// 番地を生のまま並べた欄を持つ型を挙げる。
fn raw_lists(path: &str, name: &str, fields: &syn::Fields, report: &mut Report) {
    for field in fields {
        let ty = field.ty.to_token_stream().to_string();
        if ty.replace(' ', "").contains("Vec<u32>") {
            let line = syn::spanned::Spanned::span(&field.ty).start().line;
            report.add(path, line, format!("{name} が呼び返しの前に並べた番地を生のまま持つ (`{ty}`)。戻った後に照らし直す型 (ddraw::search::Listed の live のように、番地と作った順の番号) で持つ"));
        }
    }
}

fn then_snapshots(repo: &Repo, report: &mut Report) {
    for (path, wanted) in [(CALLBACK, "Then"), (WALK, "Walk")] {
        let Ok(file) = syn::parse_file(repo.text(path)) else {
            report.add(path, 1, "読めない");
            continue;
        };
        let mut found = false;
        for item in &file.items {
            if let syn::Item::Enum(item) = item
                && (path == WALK || item.ident == wanted)
            {
                found |= item.ident == wanted;
                for variant in &item.variants {
                    raw_lists(path, &format!("{}::{}", item.ident, variant.ident), &variant.fields, report);
                }
            } else if let syn::Item::Struct(item) = item
                && path == WALK
            {
                found |= item.ident == wanted;
                raw_lists(path, &item.ident.to_string(), &item.fields, report);
            }
        }
        if !found {
            report.add(path, 1, format!("{wanted} が無い (呼び返しの続きの名前を変えたら、この規則も直す)"));
        }
    }
}

/// 規則 then-snapshots と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "then-snapshots",
    kind: crate::Kind::Structure,
    about: "呼び返しの続き Then は、呼び返しの前に並べたオブジェクトの番地を生のまま (Vec<u32>) 持たず、戻った後に照らし直す型で持つ",
    check: then_snapshots,
    breaks: &[
        // 前のように、EnumSurfaces の残りの面を番地だけで持つ。
        |repo| repo.edit(WALK, |text| text.replacen("Made(Vec<Listed>)", "Made(Vec<u32>)", 1)),
        |repo| repo.edit(CALLBACK, |text| text.replacen("DDrawEnumSurfaces(Box<crate::win::ddraw::search::Walk>)", "DDrawEnumSurfaces(Vec<u32>)", 1)),
    ],
};
