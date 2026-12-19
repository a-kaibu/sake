//! 浮動小数点の部 (x87・SSE) の解読と実行は、参照実行器の毎命令の道の外に置く。
//!
//! 参照実行器は命令ごとに解読と実行の関数を通る。x87 と SSE の解読・実行を毎命令の道に組み込む (inline) と、
//! 浮動小数点を使わない命令まで遅くなった (x87 で 15% ほど)。そこで crates/sake-cpu の exec/ と decode/ の
//! x87.rs・sse.rs の入口 (ファイルと同じ名前の関数) は `#[inline(never)]` を持つ。
//!
//! Windows と同じ初めの制御語・隠していない例外・#MF の例外の番号・翻訳の外での実行は、ゴールデンの試験が守る
//! (docs/guards.toml の x87-state)。

use crate::{Repo, Report, Rule};

/// 浮動小数点の部の入口を置くファイル。
const UNITS: [&str; 4] = ["crates/sake-cpu/src/exec/x87.rs", "crates/sake-cpu/src/exec/sse.rs", "crates/sake-cpu/src/decode/x87.rs", "crates/sake-cpu/src/decode/sse.rs"];

/// 関数 `name` が `#[inline(never)]` を持つか。無ければ `Some(false)`、関数が無ければ `None`。
fn never_inlined(file: &syn::File, name: &str) -> Option<bool> {
    let never = |attrs: &[syn::Attribute]| attrs.iter().any(|attr| attr.path().is_ident("inline") && attr.parse_args::<syn::Ident>().is_ok_and(|arg| arg == "never"));
    let functions = file.items.iter().flat_map(|item| {
        let free = if let syn::Item::Fn(function) = item { Some((&function.sig.ident, &function.attrs)) } else { None };
        let methods = if let syn::Item::Impl(block) = item { block.items.as_slice() } else { &[] };
        free.into_iter().chain(methods.iter().filter_map(|inner| if let syn::ImplItem::Fn(function) = inner { Some((&function.sig.ident, &function.attrs)) } else { None }))
    });
    functions.into_iter().find(|(ident, _)| *ident == name).map(|(_, attrs)| never(attrs))
}


/// x87 と SSE の解読・実行の入口は `#[inline(never)]`。
fn float_units_cold(repo: &Repo, report: &mut Report) {
    for path in UNITS {
        let name = path.rsplit('/').next().and_then(|file| file.strip_suffix(".rs")).unwrap_or(path);
        let Ok(file) = report.parsed(repo.text(path)) else {
            report.add(path, 1, "構文を読めない");
            continue;
        };
        match never_inlined(&file, name) {
            Some(true) => {}
            Some(false) => report.add(path, 1, format!("入口 `{name}` が #[inline(never)] でない: 浮動小数点を使わない命令まで参照実行器が遅くなる")),
            None => report.add(path, 1, format!("入口 `{name}` が無い")),
        }
    }
}

/// 自己試験: x87 の実行を毎命令の道に組み込む。
fn inlined_exec(repo: &mut Repo) {
    repo.edit(UNITS[0], |text| text.replacen("    #[inline(never)]\n", "", 1));
}

/// 自己試験: SSE の解読を毎命令の道に組み込む。
fn inlined_decode(repo: &mut Repo) {
    repo.edit(UNITS[3], |text| text.replacen("#[inline(never)]\n", "#[inline]\n", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "float-units-cold",
    kind: crate::Kind::Structure,
    about: "x87 と SSE の解読と実行の入口 (crates/sake-cpu の exec/・decode/ の x87.rs・sse.rs の同じ名前の関数) は #[inline(never)] で、参照実行器の毎命令の道に入れない",
    check: float_units_cold,
    breaks: &[inlined_exec, inlined_decode],
};
