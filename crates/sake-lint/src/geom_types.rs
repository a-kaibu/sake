//! 長方形と点の型は `sake-raster` の `geom.rs` の一つだけ (構造レビュー 86fb192 P1-4)。
//!
//! user32・ddraw・gdi32 がそれぞれ長方形を持つと、右と下の辺を含むかや幅の扱いが型ごとにずれる。
//! 長方形は `geom::Rect<T>`、点は `geom::Point<T>` を使い、DLL の側は型の別名 (`type Area = Rect<i64>`) だけを置く。
//! ここは left・top・right・bottom の欄を持つ構造体と、x・y だけの欄を持つ構造体を geom.rs の外で探す。

use std::collections::BTreeSet;

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 長方形と点の型を定義する所。
const GEOM_RS: &str = "crates/sake-raster/src/geom.rs";

/// 構造体の欄の名前を集める。
struct Structs {
    found: Vec<(usize, String)>,
}

impl<'ast> Visit<'ast> for Structs {
    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        let fields: BTreeSet<String> = item.fields.iter().filter_map(|field| field.ident.as_ref().map(ToString::to_string)).collect();
        let rect = ["left", "top", "right", "bottom"].iter().all(|side| fields.contains(*side));
        let point = fields.len() == 2 && fields.contains("x") && fields.contains("y");
        if rect || point {
            let what = if rect { "長方形" } else { "点" };
            self.found.push((item.ident.span().start().line, format!("{what}の型 {} を {GEOM_RS} の外で定義している (geom::Rect・geom::Point を使う)", item.ident)));
        }
        syn::visit::visit_item_struct(self, item);
    }
}

/// 長方形と点の型は sake-raster の geom.rs だけが定義する。
fn geom_types(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs").chain(repo.under("crates/sake-raster/src/", ".rs")) {
        if path == GEOM_RS {
            continue;
        }
        let Ok(file) = report.parsed(text) else { continue };
        let mut structs = Structs { found: Vec::new() };
        structs.visit_file(&file);
        for (line, message) in structs.found {
            report.add(path, line, message);
        }
    }
}

/// 規則 geom-types と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "geom-types",
    kind: crate::Kind::Structure,
    about: "長方形と点の型は sake-raster の geom.rs の一つだけ (DLL ごとの長方形は辺の含み方と幅の扱いがずれる)",
    check: geom_types,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/ddraw/blit.rs", "\n/// 面の矩形。\npub struct Bounds {\n    pub left: i32,\n    pub top: i32,\n    pub right: i32,\n    pub bottom: i32,\n}\n"),
        |repo| repo.append("crates/sake/src/win/user32/mod.rs", "\n/// 点。\npub struct Spot {\n    pub x: i32,\n    pub y: i32,\n}\n"),
    ],
};
