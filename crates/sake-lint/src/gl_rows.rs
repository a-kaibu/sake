//! OpenGL の関数の表 (crates/sake/src/win/opengl32/) の行は、名前の末尾の通りに引数を受ける。
//!
//! glColor3ub・glColor3ubv のような名前は、末尾が数の型と、番地で受けるか (v) を表す。同じ形の行が百を超えて並ぶので、
//! 写した行の型や受け方を直し忘れても、型検査は通り (どの型の行もそれだけで正しい)、測る値によってはゲストの試験も通る。

use crate::{Repo, Report, Rule};

/// 表のファイルの場所。
const TABLES: &str = "crates/sake/src/win/opengl32/";
/// 自己試験で変える、頂点の表。
const VERTEX: &str = "crates/sake/src/win/opengl32/vertex.rs";

/// 名前の末尾が型を表す関数の、末尾の前まで。
const FAMILIES: [&str; 19] = [
    "Color3", "Color4", "Fog", "GetLight", "GetMaterial", "Index", "Light", "LightModel", "LoadMatrix", "Material", "MultMatrix", "Normal3", "PixelStore",
    "PixelTransfer", "Rotate", "Scale", "Translate", "Vertex2", "Vertex3",
];

/// 末尾の型の文字と、行の式がその型を表す語。
const TYPES: [(&str, &[&str]); 8] = [
    ("b", &["i8"]),
    ("d", &["f64"]),
    ("f", &["f32", "single", "floats"]),
    ("i", &["i32", "GlInt", "integer", "integers"]),
    ("s", &["i16"]),
    ("ub", &["u8"]),
    ("ui", &["u32", "Shade"]),
    ("us", &["u16"]),
];

/// 名前の末尾の表すこと。
struct Suffix {
    /// 末尾の前まで。
    family: &'static str,
    /// 型を表す語。
    words: &'static [&'static str],
    /// 番地で受けるか。
    behind: bool,
}

/// 関数の名前 `name` の末尾を読む。型を表さない名前なら `None`。
fn suffix(name: &str) -> Option<Suffix> {
    let rest = name.strip_prefix("gl")?;
    FAMILIES.iter().find_map(|family| {
        let tail = rest.strip_prefix(family)?;
        let (kind, vector) = tail.strip_suffix('v').map_or((tail, false), |kind| (kind, true));
        let (_, words) = TYPES.iter().find(|(letters, _)| *letters == kind)?;
        // 行列は v の無い名前で番地を受ける。
        Some(Suffix { family, words, behind: vector || family.ends_with("Matrix") })
    })
}

/// 一つの行の式 `made` が名前の末尾と違うところ。
fn wrong(suffix: &Suffix, made: &str) -> Option<String> {
    if suffix.behind == made.contains("Do(") {
        return Some(if suffix.behind { "番地で受ける関数を Do で値として受けている" } else { "値で受ける関数を Do で受けていない" }.to_owned());
    }
    // `const` の名前や変数の名前の一部でなく、型か処理の名前の語だけを数える。
    let words: Vec<&str> = made.split(|letter: char| !letter.is_ascii_alphanumeric()).collect();
    let named = words.iter().filter(|word| suffix.words.contains(word)).count();
    if named == 0 {
        return Some(format!("名前の末尾の型 ({}) が式に無い", suffix.words.join("・")));
    }
    let (_, count) = suffix.family.split_at(suffix.family.trim_end_matches(|letter: char| letter.is_ascii_digit()).len());
    if named > 1 && !count.is_empty() && named.to_string() != count {
        return Some(format!("名前の数 {count} と違う {named} 個を受けている"));
    }
    let color = format!("color{count}");
    (suffix.family.starts_with("Color") && !words.contains(&color.as_str())).then(|| format!("{color} の色を作っていない"))
}

/// 表のどの行も、名前の末尾の通りに受ける。
fn gl_rows(repo: &Repo, report: &mut Report) {
    let mut typed = 0usize;
    for (path, text) in repo.under(TABLES, ".rs") {
        for (at, line) in (1usize..).zip(text.lines()) {
            let Some((name, made)) = line.trim().strip_prefix("api!(Opengl32, \"").and_then(|row| row.split_once("\", ")) else { continue };
            let Some(suffix) = suffix(name) else { continue };
            typed = typed.saturating_add(1);
            if let Some(why) = wrong(&suffix, made) {
                report.add(path, at, format!("{name}: {why}"));
            }
        }
    }
    if typed == 0 {
        report.add(VERTEX, 1, "型を表す名前の行が一つも読めない (表の書き方が変わった)");
    }
}

/// 自己試験: 写した行の型を直し忘れる。
fn copied_type(repo: &mut Repo) {
    repo.edit(VERTEX, |text| text.replacen("\"glColor3ubv\", typed Behind(color3::<u8>)", "\"glColor3ubv\", typed Behind(color3::<i8>)", 1));
}

/// 自己試験: 番地で受ける関数を値で受ける。
fn copied_way(repo: &mut Repo) {
    repo.edit(VERTEX, |text| text.replacen("\"glNormal3dv\", typed Behind(normal::<f64>)", "\"glNormal3dv\", typed Do(normal::<f64>)", 1));
}

/// 自己試験: 四つの色の関数が三つの色を作る。
fn copied_count(repo: &mut Repo) {
    repo.edit(VERTEX, |text| text.replacen("\"glColor4sv\", typed Behind(color4::<i16>)", "\"glColor4sv\", typed Behind(color3::<i16>)", 1));
}

/// 自己試験: 単精度の並びを整数の処理へ渡す。
fn copied_handler(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/opengl32/lighting.rs", |text| text.replacen("\"glFogfv\", typed fog_single", "\"glFogfv\", typed fog_integer", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "gl-rows",
    kind: crate::Kind::Structure,
    about: "OpenGL の関数の表の行は、名前の末尾 (glColor3ub・glColor3ubv など) の表す型・個数・受け方 (値か番地) の通りに引数を受ける",
    check: gl_rows,
    breaks: &[copied_type, copied_way, copied_count, copied_handler],
};
