//! 画素の色マスクとチャンネルの詰め方は `sake-raster` の `pixels.rs` の一つだけ (構造レビュー 86fb192 P1-4)。
//!
//! GDI と DirectDraw がそれぞれ 5-6-5 や 5-5-5 のマスクとビットのずらし方を書くと、切り捨てと広げ方
//! (下の桁を繰り返すか 0 にするか) が場所ごとにずれる。マスクは `pixels::Masks`、詰めるのは
//! `Masks::pack`・`Masks::join`、広げるのは `Masks::unpack` を使う。ここは 16 ビットの色マスクの 16 進の
//! 数 (0xF800・0x7E0・0x7C00・0x3E0) と、チャンネルを右へずらしてから左へずらす詰め方 (`(c >> 3) << 11`)
//! を pixels.rs の外で探す。

use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 色マスクと詰め方を置く所。
const PIXELS_RS: &str = "crates/sake-raster/src/pixels.rs";

/// 16 ビットの色マスクの値 (5-6-5 の赤・緑、5-5-5 の赤・緑)。
const MASKS: [u128; 4] = [0xF800, 0x07E0, 0x7C00, 0x03E0];

/// 色マスクの数と、右へずらしてから左へずらす式を集める。
struct Finds {
    found: Vec<(usize, String)>,
}

/// 括弧を外した式。
fn bare(expr: &syn::Expr) -> &syn::Expr {
    if let syn::Expr::Paren(inner) = expr { bare(&inner.expr) } else { expr }
}

/// 右へずらす式か。
fn shifted_right(expr: &syn::Expr) -> bool {
    matches!(bare(expr), syn::Expr::Binary(binary) if matches!(binary.op, syn::BinOp::Shr(_)))
}

impl<'ast> Visit<'ast> for Finds {
    fn visit_lit_int(&mut self, lit: &'ast syn::LitInt) {
        let hex = lit.to_string().to_ascii_lowercase().starts_with("0x");
        if hex && lit.base10_parse::<u128>().is_ok_and(|value| MASKS.contains(&value)) {
            self.found.push((lit.span().start().line, format!("16 ビットの色マスク {lit} を {PIXELS_RS} の外に書いている (pixels::Masks を使う)")));
        }
    }

    fn visit_expr_binary(&mut self, binary: &'ast syn::ExprBinary) {
        if matches!(binary.op, syn::BinOp::Shl(_)) && shifted_right(&binary.left) {
            self.found.push((binary.left.span().start().line, format!("チャンネルを右へずらしてから左へずらして詰めている ({PIXELS_RS} の Masks::pack・join を使う)")));
        }
        syn::visit::visit_expr_binary(self, binary);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if call.method == "checked_shl" && shifted_right(&call.receiver) {
            self.found.push((call.method.span().start().line, format!("チャンネルを右へずらしてから左へずらして詰めている ({PIXELS_RS} の Masks::pack・join を使う)")));
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

/// 画素の色マスクとチャンネルの詰め方は sake-raster の pixels.rs だけが書く。
fn pixel_masks(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs").chain(repo.under("crates/sake-raster/src/", ".rs")) {
        if path == PIXELS_RS {
            continue;
        }
        let Ok(file) = report.parsed(text) else { continue };
        let mut finds = Finds { found: Vec::new() };
        finds.visit_file(&file);
        for (line, message) in finds.found {
            report.add(path, line, message);
        }
    }
}

/// 規則 pixel-masks と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "pixel-masks",
    kind: crate::Kind::Structure,
    about: "画素の色マスクとチャンネルの詰め方は sake-raster の pixels.rs の Masks だけ (場所ごとの詰め方は切り捨てと広げ方がずれる)",
    check: pixel_masks,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/ddraw/raster.rs", |text| text.replacen("Some(format.masks()?.pack(r, g, b))", "Some(((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3))", 1)),
        |repo| repo.edit("crates/sake/src/win/gdi32/api.rs", |text| text.replacen("masks != Masks::RGB565.bitfields()", "masks != [0xF800u32, 0x07E0, 0x001F].map(u32::to_le_bytes).concat()", 1)),
    ],
};
