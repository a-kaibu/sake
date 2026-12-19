//! 互換層へ貸す環境 (Env) のうち、メモリの実体の表・領域・まだ出していない要求は private な欄で、
//! win/env.rs の操作だけが触れる (レビュー c874c9f §3.3)。
//!
//! 欄が private なら、互換層の API が実体の表と領域を別々に書き換えることはコンパイルで拒まれる。
//! ここでは、欄を公開に戻すことと、Env を別の所へ置き直すことを拒む。

use crate::{Repo, Report};

/// 規則の説明。
pub(crate) const ABOUT: &str = "互換層の Env の backings・region・outgoing は win/env.rs の private な欄で、互換層は Env の操作でだけ触れる";
/// 環境の型。
const ENV_RS: &str = "crates/sake/src/win/env.rs";
/// private のままにする欄。
const PRIVATE: [&str; 3] = ["backings", "region", "outgoing"];

/// Env が win/env.rs にあり、決めた欄が private なことを確かめる。
pub fn narrow_env(repo: &Repo, report: &mut Report) {
    let mut found = false;
    if let Ok(file) = report.parsed(repo.text(ENV_RS)) {
        for item in &file.items {
            if let syn::Item::Struct(item) = item
                && item.ident == "Env"
            {
                found = true;
                for name in PRIVATE {
                    let field = item.fields.iter().find(|field| field.ident.as_ref().is_some_and(|ident| ident == name));
                    match field {
                        None => report.add(ENV_RS, 1, format!("Env に {name} が無い")),
                        Some(field) if !matches!(field.vis, syn::Visibility::Inherited) => {
                            let line = syn::spanned::Spanned::span(field).start().line;
                            report.add(ENV_RS, line, format!("Env の {name} を公開している (互換層は Env の操作でだけ触れる)"));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
    }
    if !found {
        report.add(ENV_RS, 1, "互換層へ貸す Env が win/env.rs に無い");
    }
}

/// 自己試験: 実体の表を公開する。
pub(crate) fn public_backings(repo: &mut Repo) {
    repo.edit(ENV_RS, |text| text.replacen("    backings: &'a mut Backings,", "    pub backings: &'a mut Backings,", 1));
}

/// 自己試験: まだ出していない要求を公開する。
pub(crate) fn public_outgoing(repo: &mut Repo) {
    repo.edit(ENV_RS, |text| text.replacen("    outgoing: &'a mut BTreeMap<IoId, Outgoing>,", "    pub(crate) outgoing: &'a mut BTreeMap<IoId, Outgoing>,", 1));
}

/// 自己試験: Env を別の所へ移す。
pub(crate) fn moved_env(repo: &mut Repo) {
    repo.edit(ENV_RS, |text| text.replacen("pub struct Env<'a> {", "pub struct Lent<'a> {", 1));
    repo.append(ENV_RS, "/// 環境の別名。\npub type Env<'a> = Lent<'a>;\n");
}
