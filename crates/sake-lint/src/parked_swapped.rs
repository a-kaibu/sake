//! 休んでいるプロセスの状態 `Parked` (crates/sake/src/win/procs/mod.rs) の欄は、どれも `Windows::exchange` で動いている
//! プロセスの欄と入れ替える。
//!
//! プロセスごとの状態を入れ替え忘れると、他のプロセスの値 (プロセスの境界にある関数の入口の番地など) を別のプロセスが
//! 使う。体験版 c02c では user32 のクラスの表をプロセスをまたいで一つにしていて、起こし直した trial.exe が親のプロセスの
//! STATIC の手続きの入口へ飛んで access violation になった (guest/childclass.golden)。

use syn::{Fields, ImplItem, Item};

use crate::{Repo, Report, Rule};

/// `Parked` と `exchange` を定義するファイル。
const PROCS: &str = "crates/sake/src/win/procs/mod.rs";

/// `Parked` の欄の名前と行。
fn parked_fields(file: &syn::File) -> Option<Vec<(String, usize)>> {
    file.items.iter().find_map(|item| {
        let Item::Struct(item) = item else { return None };
        let Fields::Named(fields) = &item.fields else { return None };
        (item.ident == "Parked").then(|| {
            fields.named.iter().filter_map(|field| field.ident.as_ref().map(|ident| (ident.to_string(), ident.span().start().line))).collect()
        })
    })
}

/// `exchange` の本体の字句 (空白で区切った形)。
fn exchange_body(file: &syn::File) -> Option<String> {
    file.items.iter().find_map(|item| {
        let Item::Impl(block) = item else { return None };
        block.items.iter().find_map(|member| {
            let ImplItem::Fn(function) = member else { return None };
            (function.sig.ident == "exchange").then(|| quote::ToTokens::to_token_stream(&function.block).to_string())
        })
    })
}

/// `Parked` の欄は、どれも `exchange` の中で `parked.<欄>` として入れ替える。
fn parked_swapped(repo: &Repo, report: &mut Report) {
    let file = match report.parsed(repo.text(PROCS)) {
        Ok(file) => file,
        Err(error) => {
            report.add(PROCS, 1, format!("読めない: {error}"));
            return;
        }
    };
    let (Some(fields), Some(body)) = (parked_fields(&file), exchange_body(&file)) else {
        report.add(PROCS, 1, "名前つきの欄を持つ struct Parked と関数 exchange が無い");
        return;
    };
    for (name, line) in fields {
        if !body.contains(&format!("& mut parked . {name}")) {
            report.add(PROCS, line, format!("Parked の欄 {name} を exchange で入れ替えていない (他のプロセスの状態を使う)"));
        }
    }
}

/// 規則 parked-swapped と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "parked-swapped",
    kind: crate::Kind::Structure,
    about: "休んでいるプロセスの状態 Parked の欄は、どれも Windows::exchange で入れ替える (プロセスごとの状態を他のプロセスが使わない)",
    check: parked_swapped,
    breaks: &[
        |repo| repo.edit(PROCS, |text| text.replacen("        core::mem::swap(&mut self.user32.local, &mut parked.user32);\n", "", 1)),
        |repo| repo.edit(PROCS, |text| text.replacen("    pub(super) user32: user32::Local,\n", "    pub(super) user32: user32::Local,\n    pub(super) unswapped: u32,\n", 1)),
    ],
};
