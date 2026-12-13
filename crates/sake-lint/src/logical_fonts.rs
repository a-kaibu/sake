//! 作った論理フォントは Windows 実機 (guest/fonts.golden) の通りに扱う。
//!
//! 前は CreateFontIndirectA が無く、GetObjectA はフォントの大きさ 60 で名前の NUL の後ろも 0 で書いた。実機は
//! 大きさ 60 と 92 で名前を NUL まで書いて 60 を返し、NUL の後ろは書かない。
//!
//! - font.rs の GetObjectA は大きさ 60 と 92 (`WHOLE_SIZES`) で名前を NUL まで (`font.face_len()`) 書く。
//! - LOGFONTA のバイトからフォントを作るのは `Font::from_logfont` だけ (名前を最初の NUL で切り、31 バイトに収める)。
//!   font.rs の外で `Font {` を組み立てない (build.rs の作る標準のフォントの表は除く)。
//! - フォントは DC に選べる (guest/fontselect.golden)。DeleteObject はフォントを表から除かず、消したもの
//!   (`Life::Deleted`、GetObjectType は OBJ_FONT のまま、選べない) にする。除くと、DC が無いハンドルを指したまま残り、
//!   実機の GetObjectType の 6 とも違う。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

const FONT_RS: &str = "crates/sake/src/win/gdi/font.rs";
const GDI_API_RS: &str = "crates/sake/src/win/gdi/api.rs";

/// GetObjectA が名前を NUL まで書く行。
const WHOLE: &str = "(logfont.get(..HEADER_LEN.saturating_add(font.face_len())).unwrap_or(&logfont).to_vec(), LOGFONT_LEN)";
/// 名前を NUL まで書く大きさ。
const SIZES: &str = "const WHOLE_SIZES: [u32; 2] = [LOGFONT_LEN, 92];";
/// DeleteObject がフォントを除かずに消したものにする行。
const KEEP: &str = "if win.gdi.pen_in_use(object) || win.gdi.brush_in_use(object) || matches!(win.gdi.get(object), Some(Object::Font(..))) {";
/// 消したものにするのがフォントも扱う行。
const KEEP_FONT: &str = "if let Some(Object::Pen(_, life) | Object::Font(_, life) | Object::Brush(_, life)) = self.objects.get_mut(&handle) {";
/// GDI のオブジェクトの表。
const GDI_MOD_RS: &str = "crates/sake/src/win/gdi/mod.rs";

/// 名前・欄の順・改行に左右されず、式だけを調べる。分解の型紙やコメントは対象外。
#[derive(Default)]
struct FontLiterals(Vec<usize>);

impl<'ast> Visit<'ast> for FontLiterals {
    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        if let Some(last) = node.path.segments.last()
            && last.ident == "Font"
            && node.fields.iter().any(|f| matches!(&f.member, syn::Member::Named(n) if n == "header" || n == "face"))
        {
            self.0.push(last.ident.span().start().line);
        }
        syn::visit::visit_expr_struct(self, node);
    }
}

/// 作った論理フォントの扱い。
pub fn logical_fonts(repo: &Repo, report: &mut Report) {
    let font = repo.text(FONT_RS);
    if !font.contains(WHOLE) || !font.contains(SIZES) {
        report.add(FONT_RS, 1, "GetObjectA がフォントの大きさ 60 と 92 で名前を NUL まで書いて 60 を返さない (実機は NUL の後ろを書かない)");
    }
    let api = repo.text(GDI_API_RS);
    if !api.contains(KEEP) || !repo.text(GDI_MOD_RS).contains(KEEP_FONT) {
        report.add(GDI_API_RS, 1, "DeleteObject がフォントを表から除く (実機は消したフォントも GetObjectType が 6 のまま、DC が指したまま残る)");
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == FONT_RS || !text.contains("Font") {
            continue;
        }
        let Ok(file) = report.parsed(text) else { continue };
        let mut literals = FontLiterals::default();
        literals.visit_file(&file);
        for line in literals.0 {
            report.add(path, line, "font.rs の外で論理フォントを組み立てている (LOGFONTA は Font::from_logfont で名前を NUL までの 31 バイト以内に収める)");
        }
    }
}

/// 自己試験: 大きさ 60 で LOGFONTA を全て書く。
fn whole_logfont(repo: &mut Repo) {
    repo.edit(FONT_RS, |text| text.replace(SIZES, "const WHOLE_SIZES: [u32; 1] = [92];"));
}

/// 自己試験: DeleteObject がフォントを表から除く。
fn selectable(repo: &mut Repo) {
    repo.edit(GDI_API_RS, |text| text.replace(KEEP, "if win.gdi.pen_in_use(object) {"));
}

/// 自己試験: 名前を切らずにフォントを作る。
fn own_font(repo: &mut Repo) {
    repo.append(GDI_API_RS, "\nfn _font(face: [u8; 31]) -> Font { super::font::Font {\n    face, memfont: 0, header: [0; 7],\n} }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [whole_logfont, selectable, own_font];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "logical-fonts",
    about: "論理フォントの組み立てを font.rs に集め、GetObjectA は大きさ 60 と 92 で名前を NUL まで書き、DeleteObject はフォントを表から除かずに消したものにする",
    check: logical_fonts,
    breaks: &BREAKS,
};


#[cfg(test)]
mod tests {
    use super::{FontLiterals, Visit};

    #[test]
    fn font_literals_ignore_comments_and_destructuring() {
        let file = syn::parse_file(r#"fn f() {
    // Font { header, face, memfont }
    let Font { header, .. } = old;
    let _ = OtherFont { header };
    let _ = font::Font {
        face, memfont: 0, header
    };
    let _ = Font { face, ..old };
}"#).unwrap();
        let mut hits = FontLiterals::default();
        hits.visit_file(&file);
        assert_eq!(hits.0, [5, 8]);
    }
}
