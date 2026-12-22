//! GDI の選んだブラシとペン (crates/sake/src/win/gdi32/) は、DC の状態と一緒に読む。
//!
//! 標準のオブジェクトの DC_BRUSH と DC_PEN の色は、オブジェクトでなく DC にある (guest/dcattr.golden)。ハンドルだけで中身を返す関数を
//! 描画が呼べると、DC の色を忘れてオブジェクトの作られたときの色で描く。中身を読む関数は dcattr.rs の外から呼べない形にし、外へは
//! DC の状態を引数に取る `Gdi::brush_on` と `Gdi::pen_on` だけを見せる。

use quote::ToTokens;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// gdi32 のファイル。
const GDI: &str = "crates/sake/src/win/gdi32/";
/// DC の状態と一緒に読む口のファイル。
const HOME: &str = "crates/sake/src/win/gdi32/dcattr.rs";

/// 見える関数のうち、ブラシかペンの中身を返すのに DC の状態を取らないもの。
#[derive(Default)]
struct Openings {
    found: Vec<(usize, String)>,
    /// DC の状態を取る口の数。
    with_dc: usize,
}

impl<'ast> Visit<'ast> for Openings {
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        let output = node.sig.output.to_token_stream().to_string().replace(' ', "");
        if output == "->Option<Brush>" || output == "->Option<Pen>" {
            let takes_dc = node.sig.inputs.to_token_stream().to_string().contains("DcState");
            if takes_dc {
                self.with_dc = self.with_dc.saturating_add(1);
            } else if !matches!(node.vis, syn::Visibility::Inherited) {
                self.found.push((node.sig.ident.span().start().line, node.sig.ident.to_string()));
            }
        }
        syn::visit::visit_impl_item_fn(self, node);
    }
}

/// ブラシとペンの中身を返す見える関数は、どれも DC の状態を取る。
fn gdi_selected(repo: &Repo, report: &mut Report) {
    let mut with_dc = 0usize;
    for (path, text) in repo.under(GDI, ".rs") {
        match report.parsed(text) {
            Ok(file) => {
                let mut openings = Openings::default();
                openings.visit_file(&file);
                with_dc = with_dc.saturating_add(openings.with_dc);
                for (line, name) in openings.found {
                    report.add(path, line, format!("{name} が DC の状態なしにブラシかペンの中身を見せる (DC_BRUSH・DC_PEN の色は DC にある): Gdi::brush_on・Gdi::pen_on を使う"));
                }
            }
            Err(error) => report.add(path, error.span().start().line, format!("構文木に読めない: {error}")),
        }
    }
    if with_dc < 2 {
        report.add(HOME, 1, "DC の状態を取るブラシとペンの口が見つからない (読み方が変わった)");
    }
}

/// 自己試験: ブラシの中身を読む関数を外へ見せる。
fn shows_the_brush(repo: &mut Repo) {
    repo.edit(HOME, |text| text.replace("    fn brush(&self", "    pub(super) fn brush(&self"));
}

/// 自己試験: ペンの中身を読む関数を他のファイルに足す。
fn adds_a_pen_reader(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/dc.rs", "impl Gdi { pub fn any_pen(&self, handle: Hgdi) -> Option<Pen> { None } }\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "gdi-selected",
    kind: crate::Kind::Structure,
    about: "gdi32 のブラシとペンの中身を返す見える関数は DC の状態を取る (DC_BRUSH・DC_PEN の色は DC にある)",
    check: gdi_selected,
    breaks: &[shows_the_brush, adds_a_pen_reader],
};
