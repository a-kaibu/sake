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

/// 動画の絵を窓に出すファイル。
const SCREEN: &str = "crates/sake/src/win/user32/screen.rs";
/// 絵の行ごとに、面の画素へ直に書く呼び出し。
const COVERS: &str = "user.cover(screen, |row, left, pixels| picture.bgrx_row(row, left, pixels))";

/// 動画の一枚は、窓の面の行に直に書く。
fn movie_rows(repo: &Repo, report: &mut Report) {
    let text = repo.text(SCREEN);
    if !text.contains(COVERS) {
        report.add(SCREEN, 1, "動画の一枚を窓の面の行に直に書いていない: 子の写しを作って戻すと、絵ごとに画面を三度写す。User::cover と Frame::bgrx_row を使う");
    }
    for (line, content) in (1usize..).zip(text.lines()) {
        if content.contains(".bgrx(") || content.contains("user.draw(") {
            report.add(SCREEN, line, "動画の一枚を写しに描いている: User::cover と Frame::bgrx_row で面の行に直に書く");
        }
    }
}

/// 自己試験: 子の写しに描いて戻す形にする。
fn draws_a_copy(repo: &mut Repo) {
    repo.edit(SCREEN, |text| text.replace(COVERS, "user.draw(screen, |pixels| { picture.bgrx(pixels); Ok::<(), End>(()) })"));
}

/// 動画の一枚の規則。
pub(crate) const MOVIE_RULE: Rule = Rule {
    id: "movie-rows",
    kind: crate::Kind::Structure,
    about: "動画の一枚は User::cover と Frame::bgrx_row で窓の面の行に直に書き、子の写しを作って戻さない",
    check: movie_rows,
    breaks: &[draws_a_copy],
};

/// Direct3D 9 の三角形の画素を塗るファイル。
const RASTER: &str = "crates/sake-raster/src/drawing/raster.rs";
/// 並びをまとめて混ぜるファイル。
const WHOLE: &str = "crates/sake-raster/src/drawing/raster/whole.rs";
/// 命令を塗り、窓へ見せる画素の四つ目を消すファイル。
const PAINT: &str = "crates/sake-raster/src/drawing.rs";
/// 端数の無いテクセルの並びをまとめて混ぜる呼び出し (アルファの試験の無いときと、するとき)。
const WHOLE_ROWS: [&str; 2] = ["whole::row(self.dye, blend, alpha, texels, rest)", "whole::tested(self.dye, blend, alpha, drawn, texels, rest)"];
/// 長さの決まった並びの上で混ぜる周。長さの分からない並びを一つずつつなぐと、コンパイラは SIMD の命令にしない。
const LANES: [&str; 2] = ["unders.as_flattened_mut().iter_mut()", "made.as_flattened_mut().iter_mut()"];

/// Direct3D 9 の画素は、長さの決まった並びでまとめて計算する。
fn d3d9_rows(repo: &Repo, report: &mut Report) {
    if WHOLE_ROWS.iter().any(|call| !repo.text(RASTER).contains(call)) {
        report.add(RASTER, 1, "端数の無いテクセルの並びを whole::row と whole::tested でまとめて混ぜていない: 一画素ずつ混ぜると、面を塗る時間が 3 倍近くになる");
    }
    for lanes in LANES {
        if !repo.text(WHOLE).contains(lanes) {
            report.add(WHOLE, 1, format!("長さの決まった並びの周 ({lanes}) が無い: コンパイラが SIMD の命令にできない"));
        }
    }
    for path in [WHOLE, PAINT] {
        for (line, content) in (1usize..).zip(repo.text(path).lines()) {
            if content.contains(".flatten()") || content.contains(".flat_map(") {
                report.add(path, line, "画素の成分を一つずつつなぐ並びは SIMD の命令にならない: 画素の配列のまま計算する");
            }
        }
    }
}

/// 自己試験: 端数の無いテクセルも一画素ずつ混ぜる。
fn blends_by_pixel(repo: &mut Repo) {
    repo.edit(RASTER, |text| text.replace(WHOLE_ROWS[0], "for (pixel, texel) in rest.iter_mut().zip(texels) { *pixel = blended(self.dye.on(shares(*texel)), blend, *pixel); }"));
}

/// 自己試験: アルファの試験をするテクセルだけを一画素ずつ混ぜる。
fn tests_by_pixel(repo: &mut Repo) {
    repo.edit(RASTER, |text| text.replace(WHOLE_ROWS[1], "for (pixel, texel) in rest.iter_mut().zip(texels) { *pixel = blended(self.dye.on(shares(*texel)), blend, *pixel); }"));
}

/// 自己試験: 混ぜる周を長さの分からない並びにする。
fn chains_channels(repo: &mut Repo) {
    repo.edit(WHOLE, |text| text.replace(LANES[0], "pixels.iter_mut().take(texels.len()).flatten()"));
}

/// 自己試験: 窓へ写す画素を一バイトずつつなぐ。
fn presents_by_byte(repo: &mut Repo) {
    repo.append(PAINT, "fn slow(pixels: &[[u8; 4]]) -> Vec<u8> { pixels.iter().flat_map(|[blue, green, red, _]| [*blue, *green, *red, 0]).collect() }\n");
}

/// Direct3D 9 の画素の規則。
pub(crate) const D3D9_RULE: Rule = Rule {
    id: "d3d9-rows",
    kind: crate::Kind::Structure,
    about: "Direct3D 9 の端数の無いテクセルは whole::row と whole::tested が長さの決まった並びでまとめて混ぜ、窓へは画素ごとに写し、成分を一つずつつながない",
    check: d3d9_rows,
    breaks: &[blends_by_pixel, tests_by_pixel, chains_channels, presents_by_byte],
};

/// 行ごとの写しのファイル。
const ROWS: &str = "crates/sake/src/win/gdi32/draw/rows.rs";
/// 転送のファイル。
const BLIT: &str = "crates/sake/src/win/gdi32/draw/blit.rs";
/// メモリの DIB からの転送のファイル。
const DIB_BLIT: &str = "crates/sake/src/win/gdi32/draw/dib_blit.rs";
/// 転送先の画素を使わない転送を行ごとの写しへ回す所 (ファイルと、その形)。
const COPIES: [(&str, &str); 4] = [
    (BLIT, "if code == SRCCOPY {"),
    (BLIT, "if code == SRCCOPY && let Some(rows) = Rows::scaled(job, part) {"),
    (DIB_BLIT, "replace(ctx, &target.pixels, *part, &Rows::packed("),
    (ROWS, "needs::cover_window(ctx, *hwnd, "),
];

/// SRCCOPY の転送は、行ごとに写す。
fn copy_rows(repo: &Repo, report: &mut Report) {
    for (path, call) in COPIES {
        if !repo.text(path).contains(call) {
            report.add(path, 1, format!("転送先の画素を使わない転送を行ごとに写す形 ({call}) が無い: 画素ごとに写像と ROP を計算すると、画面の大きさの絵の一枚に数ミリ秒かかる"));
        }
    }
    for (line, content) in (1usize..).zip(repo.text(DIB_BLIT).lines()) {
        if content.contains(" paint(ctx") {
            report.add(DIB_BLIT, line, "メモリの DIB の画素を画素ごとの paint で写している: rows::replace で行ごとに写す");
        }
    }
    for (line, content) in (1usize..).zip(repo.text(ROWS).lines()) {
        if content.contains("draw_window(") {
            report.add(ROWS, line, "窓への写しで子の面の写しを作って戻している: needs::cover_window で面の行に直に書く");
        }
    }
}

/// 自己試験: 等倍の転送を画素ごとの ROP へ戻す。
fn copies_by_rop(repo: &mut Repo) {
    repo.edit(BLIT, |text| text.replace(COPIES[0].1, "if false {"));
}

/// 自己試験: 伸縮の転送を画素ごとの写像へ戻す。
fn scales_by_pixel(repo: &mut Repo) {
    repo.edit(BLIT, |text| text.replace(COPIES[1].1, "if false && let Some(rows) = Rows::scaled(job, part) {"));
}

/// 自己試験: DIB の行を画素ごとに写す。
fn paints_a_dib_row(repo: &mut Repo) {
    repo.edit(DIB_BLIT, |text| text.replace("            replace(ctx, &target.pixels, *part, &Rows::packed(&values, values.len()))?;", "            paint(ctx, &target.pixels, *part, |_, _, _| next.next().copied().ok_or(state(\"画素\")))?;"));
}

/// 自己試験: 窓へ、面の写しを作って描く。
fn copies_the_window(repo: &mut Repo) {
    repo.edit(ROWS, |text| text.replace(COPIES[3].1, "needs::draw_window(ctx, *hwnd, "));
}

/// 転送先の画素を使わない転送の規則。
pub(crate) const COPY_RULE: Rule = Rule {
    id: "copy-rows",
    kind: crate::Kind::Structure,
    about: "転送先の画素を使わない転送 (SRCCOPY) は rows::replace で行ごとに写し、画素ごとの ROP・伸縮の写像や、窓の面の写しを通さない",
    check: copy_rows,
    breaks: &[copies_by_rop, scales_by_pixel, paints_a_dib_row, copies_the_window],
};
