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

use crate::{Repo, Report, Rule};

const FONT_RS: &str = "crates/sake/src/win/gdi/font.rs";
const GDI_API_RS: &str = "crates/sake/src/win/gdi/api.rs";

/// GetObjectA が名前を NUL まで書く行。
const WHOLE: &str = "(logfont.get(..HEADER_LEN.saturating_add(font.face_len())).unwrap_or(&logfont).to_vec(), LOGFONT_LEN)";
/// 名前を NUL まで書く大きさ。
const SIZES: &str = "const WHOLE_SIZES: [u32; 2] = [LOGFONT_LEN, 92];";
/// DeleteObject がフォントを除かずに消したものにする行。
const KEEP: &str = "if win.gdi.pen_in_use(object) || matches!(win.gdi.get(object), Some(Object::Font(..))) {";
/// 消したものにするのがフォントも扱う行。
const KEEP_FONT: &str = "if let Some(Object::Pen(_, life) | Object::Font(_, life)) = self.objects.get_mut(&handle) {";
/// GDI のオブジェクトの表。
const GDI_MOD_RS: &str = "crates/sake/src/win/gdi/mod.rs";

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
        if path == FONT_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("Font { header") {
                report.add(path, at.saturating_add(1), "フォントを Font::from_logfont の外で組み立てる (名前を NUL で切り 31 バイトに収めない)");
            }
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
    repo.append(GDI_API_RS, "\nfn _font(face: [u8; 31]) -> Font { Font { header: [0; 7], face } }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [whole_logfont, selectable, own_font];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "logical-fonts",
    about: "作った論理フォントは LOGFONTA の名前を NUL で切って Font::from_logfont だけで作り、GetObjectA は大きさ 60 と 92 で名前を NUL まで書き、DeleteObject はフォントを表から除かずに消したものにする",
    check: logical_fonts,
    breaks: &BREAKS,
};
