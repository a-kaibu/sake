//! 規則 `then-snapshots`: 呼び返しの続き (`Then`) に、呼び返しの前に並べたオブジェクトの番地を生のまま持たない。
//!
//! 呼び返しの中でゲストはオブジェクトを手放し (参照が尽きれば消える)、同じ番地に別のオブジェクトを作りうる。並べたときに
//! 確かめた「オブジェクトがある」を続きが信じると、戻った後に無いオブジェクトを内部の障害として止まるか、別の
//! オブジェクトを渡す (Ekuma が「確かめた直後に JavaScript が走って中身が変わったのに最初の確認を信じる」誤りを、
//! コードを実行しない層を型で分けて止めたのと同じ形の誤り)。並べたものは照らし直す型
//! (`crate::win::ddraw::search::Listed` の `live`) で持つ。ここは `Then` の欄の型に `Vec<u32>` が無いことを確かめる
//! (実機の答えは guest/ddenumref.golden)。

use quote::ToTokens;

use crate::{Repo, Report, Rule};

const CALLBACK: &str = "crates/sake/src/win/callback.rs";

fn then_snapshots(repo: &Repo, report: &mut Report) {
    let text = repo.text(CALLBACK);
    let Ok(file) = syn::parse_file(text) else {
        report.add(CALLBACK, 1, "読めない");
        return;
    };
    let Some(then) = file.items.iter().find_map(|item| {
        if let syn::Item::Enum(item) = item { (item.ident == "Then").then_some(item) } else { None }
    }) else {
        report.add(CALLBACK, 1, "enum Then が無い (呼び返しの続きの名前を変えたら、この規則も直す)");
        return;
    };
    for variant in &then.variants {
        for field in &variant.fields {
            let ty = field.ty.to_token_stream().to_string();
            if ty.replace(' ', "").contains("Vec<u32>") {
                let line = syn::spanned::Spanned::span(&field.ty).start().line;
                report.add(CALLBACK, line, format!("Then::{} が呼び返しの前に並べた番地を生のまま持つ (`{ty}`)。戻った後に照らし直す型 (ddraw::search::Listed の live のように、番地と作った順の番号) で持つ", variant.ident));
            }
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
        |repo| repo.edit(CALLBACK, |text| text.replacen("rest: Vec<crate::win::ddraw::search::Listed>,", "rest: Vec<u32>,", 1)),
    ],
};
