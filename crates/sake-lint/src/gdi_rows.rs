//! GDI の描画 (crates/sake/src/win/gdi32/draw/) は、DIB の画素を行ごとに読み書きする。
//!
//! 面の帯 `Band` の `get(bytes, x, y)`・`put(bytes, x, y, raw)` は、画素ごとに行の位置と境を計算し直す。画面の
//! 大きさの BitBlt で使うと、実ゲームの体験版 (4666) で一回の実行の 1 割を占めた。描画は、行の位置を一度だけ計算する
//! `Band::read_row`・`Band::write_row` を使う (二つの読み書きが同じことは sake::gdi の rows_are_their_pixels が確かめる)。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 描画のファイル。
const DRAW: &str = "crates/sake/src/win/gdi32/draw/";
/// 帯の読み書きのファイル。
const DRAW_MOD: &str = "crates/sake/src/win/gdi32/draw/mod.rs";

/// 繰り返し (for・while・loop と、イテレーターへ渡すクロージャー) の中の、画素ごとの読み書き (名前と引数の数) の呼び出し。
/// 一つの画素だけの API (GetPixel) の、繰り返しでない読み出しは数えない。
#[derive(Default)]
struct Pixels {
    found: Vec<(usize, String)>,
    /// 今いる繰り返しの深さ。
    loops: usize,
}

impl Pixels {
    /// 繰り返しの中を `visit` で見る。
    fn repeated(&mut self, visit: impl FnOnce(&mut Self)) {
        let outer = self.loops;
        self.loops = outer.saturating_add(1);
        visit(self);
        self.loops = outer;
    }
}

impl<'ast> Visit<'ast> for Pixels {
    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.repeated(|this| syn::visit::visit_expr_for_loop(this, node));
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.repeated(|this| syn::visit::visit_expr_while(this, node));
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.repeated(|this| syn::visit::visit_expr_loop(this, node));
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.repeated(|this| syn::visit::visit_expr_closure(this, node));
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let by_pixel = (node.method == "get" && node.args.len() == 3) || (node.method == "put" && node.args.len() == 4);
        if self.loops > 0 && by_pixel {
            let line = syn::spanned::Spanned::span(&node.method).start().line;
            self.found.push((line, format!("{}.{}", node.receiver.to_token_stream(), node.method)));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// 描画のどのファイルにも、帯の画素ごとの読み書きが無い。
fn gdi_rows(repo: &Repo, report: &mut Report) {
    let mut by_row = false;
    for (path, text) in repo.under(DRAW, ".rs") {
        by_row |= text.contains(".read_row(") && text.contains(".write_row(");
        match report.parsed(text) {
            Ok(file) => {
                let mut pixels = Pixels::default();
                pixels.visit_file(&file);
                for (line, call) in pixels.found {
                    report.add(path, line, format!("{call}(..) が画素ごとに行の位置を計算し直す: 行ごとの Band::read_row・Band::write_row を使う"));
                }
            }
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
    if !by_row {
        report.add(DRAW_MOD, 1, "描画が行ごとの読み書き (Band::read_row と Band::write_row) を使っていない (読み方が変わった)");
    }
}

/// 自己試験: 画素ごとに読む描画を足す。
fn reads_by_pixel(repo: &mut Repo) {
    repo.append(DRAW_MOD, "fn slow(band: super::surface::Band, bytes: &[u8], width: u32) -> Vec<Option<u32>> { (0..width).map(|x| band.get(bytes, x, 0)).collect() }\n");
}

/// 自己試験: 画素ごとに書く描画を足す。
fn writes_by_pixel(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/draw/pixel.rs", "fn slow(band: super::surface::Band, bytes: &mut [u8], width: u32) { for x in 0..width { let _ = band.put(bytes, x, 0, 0); } }\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "gdi-rows",
    kind: crate::Kind::Structure,
    about: "GDI の描画 (win/gdi32/draw/) は DIB の帯を行ごと (Band::read_row・Band::write_row) に読み書きし、繰り返しの中の画素ごとの get・put で行の位置を計算し直さない",
    check: gdi_rows,
    breaks: &[reads_by_pixel, writes_by_pixel],
};
