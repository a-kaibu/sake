//! GDI+ の機械の書体の族の表を、Windows 実機の出力 (CI の 1252 の Windows の guest/gdiplist.golden) から作る。
//!
//! 出力の行 (書き方は guest/gdiplist.c。名前は UTF-16 の単位を四桁の 16 進で続けたもの):
//! - `sans`・`serif`・`mono`・`family` と、英語の名前、言語 0 の名前、LOGFONT の名前、em・上・下・行の寸法、LOGFONT の文字集合。
//! - `alias` 名前 状態 [英語の名前]: 族でない名前を GdipCreateFontFamilyFromName に渡した答え。
//! - `named` 番号 言語 名前: 英語の名前と違う言語の名前。
//! - `face` 名前 と 12 個の答え: 文字集合 0・1・128 の各々の、太さ 0・400・700 と太さ 400 の斜体の LOGFONT からのフォント
//!   (族の番号, 書式, 大きさ)。作れなければ `-` と状態。
//!
//! 表は実機の出力だけから作り、推測で埋めない。sake が規則にする事実 (族の並びが大文字にした名前の順なこと、高さ -20 のフォントの大きさが
//! 20 なこと、作れない状態が 16 なこと、共通の族が並びの中の族なこと、どの言語の名前も同じ書体を選ぶこと) も確かめ、合わなければビルドを失敗させる。

use crate::emit::Lines;

/// 全ての高さと太さを guest/gdipfont.golden で測った族 (行の高さが em と同じ機械の書体)。
const WHOLE: [&str; 3] = ["MS Gothic", "MS PGothic", "MS UI Gothic"];
/// 大きさ 20 の REAL。
const TWENTY: &str = "41a00000";
/// 書体が GDI+ で使えない LOGFONT の状態 (NotTrueTypeFont)。
const NOT_TRUETYPE: &str = "-16";
/// 名前の族が無い状態 (FontFamilyNotFound)。
const ABSENT: &str = "14";

/// 一つの族。
#[derive(Clone, PartialEq, Eq)]
struct Family {
    english: Vec<u16>,
    neutral: Vec<u16>,
    face: Vec<u16>,
    cells: Vec<u16>,
    charset: u8,
}

/// 族でない名前。
struct Other {
    name: Vec<u16>,
    family: Option<usize>,
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("数でない: {text}"))
}

/// 四桁の 16 進の続きの名前。
fn units(text: &str) -> Result<Vec<u16>, String> {
    let mut found = Vec::new();
    for at in (0..text.len()).step_by(4) {
        let digits = text.get(at..at.saturating_add(4)).ok_or_else(|| format!("四桁ずつでない名前: {text}"))?;
        found.push(u16::from_str_radix(digits, 16).map_err(|error| format!("16 進でない名前 {text}: {error}"))?);
    }
    Ok(found)
}

fn family(rest: &[&str]) -> Result<Family, String> {
    let [english, neutral, face, em, ascent, descent, line, charset] = rest else { return Err(format!("族の行の欄の数が違う: {rest:?}")) };
    let cells = [em, ascent, descent, line].into_iter().map(|text| number(text)).collect::<Result<Vec<_>, _>>()?;
    Ok(Family { english: units(english)?, neutral: units(neutral)?, face: units(face)?, cells, charset: number(charset)? })
}

/// 英語の名前が `name` の族の番号。
fn index_of(families: &[Family], name: &[u16]) -> Result<usize, String> {
    families.iter().position(|family| family.english == name).ok_or_else(|| format!("並びに無い族: {name:x?}"))
}

/// 名前の並びを表の字句にする。
fn literal(name: &[u16]) -> String {
    let listed: Vec<String> = name.iter().map(|unit| format!("{unit:#06x}")).collect();
    format!("&[{}]", listed.join(", "))
}

/// 12 個の答えを表の字句にする。
fn shapes(answers: &[&str]) -> Result<String, String> {
    if answers.len() != 12 {
        return Err(format!("LOGFONT の答えが 12 個でない: {answers:?}"));
    }
    let mut listed = Vec::new();
    for answer in answers {
        if *answer == NOT_TRUETYPE {
            listed.push("None".to_owned());
            continue;
        }
        let Some((family, rest)) = answer.split_once(',') else { return Err(format!("知らない LOGFONT の答え: {answer}")) };
        let Some((style, TWENTY)) = rest.split_once(',') else { return Err(format!("大きさが 20 でない: {answer}")) };
        listed.push(format!("Some(Drawn {{ family: {}, style: {} }})", number::<usize>(family)?, number::<u32>(style)?));
    }
    Ok(format!("[{}]", listed.join(", ")))
}

/// ASCII の名前 `name` の大文字。
fn raised(name: &[u16]) -> Result<Vec<u8>, String> {
    name.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii).map(|byte| byte.to_ascii_uppercase())).collect::<Option<_>>().ok_or_else(|| format!("英語の名前が ASCII でない: {name:x?}"))
}

/// 並びの順が、大文字にした名前の順か。
fn sorted(families: &[Family]) -> Result<bool, String> {
    let keys = families.iter().map(|family| raised(&family.english)).collect::<Result<Vec<_>, _>>()?;
    Ok(keys.windows(2).all(|pair| matches!(pair, [one, next] if one < next)))
}

/// 出力の行を種類ごとに分けたもの。
#[derive(Default)]
struct Lists {
    /// 共通の族。
    shared: Vec<Family>,
    /// 族の並び。
    families: Vec<Family>,
    /// 族でない名前と、別名の指す英語の名前。
    aliases: Vec<(Vec<u16>, Option<Vec<u16>>)>,
    /// 英語の名前と違う名前の、族の番号と言語。
    named: Vec<(usize, u16, Vec<u16>)>,
    /// LOGFONT の名前と、選ぶ書体の字句。
    faces: Vec<(Vec<u16>, String)>,
}

impl Lists {
    /// 出力 `golden` の全ての行を分ける。
    fn read(golden: &str) -> Result<Lists, String> {
        let mut lists = Lists::default();
        for line in golden.lines() {
            let fields: Vec<&str> = line.split(' ').collect();
            let Some((kind, rest)) = fields.split_first() else { return Err("空の行がある".to_owned()) };
            match *kind {
                "sans" | "serif" | "mono" => lists.shared.push(family(rest)?),
                "family" => lists.families.push(family(rest)?),
                "alias" => lists.aliases.push(alias(rest)?),
                "named" => {
                    let [index, language, text] = rest else { return Err(format!("名前の行の欄の数が違う: {line}")) };
                    lists.named.push((number(index)?, number(language)?, units(text)?));
                }
                "face" => {
                    let Some((face, answers)) = rest.split_first() else { return Err(format!("名前の無い行: {line}")) };
                    lists.faces.push((units(face)?, shapes(answers)?));
                }
                "count=0" | "found=0" => {}
                _ => return Err(format!("知らない行: {line}")),
            }
        }
        Ok(lists)
    }
}

/// `alias` の行の欄。
fn alias(rest: &[&str]) -> Result<(Vec<u16>, Option<Vec<u16>>), String> {
    match *rest {
        [name, ABSENT] => Ok((units(name)?, None)),
        [name, "0", english] => Ok((units(name)?, Some(units(english)?))),
        _ => Err(format!("知らない別名の行: {rest:?}")),
    }
}

/// 族 `index` の名前の字句: 英語、違えば言語を決めない名前、違う言語の名前。
fn titles(index: usize, family: &Family, named: &[(usize, u16, Vec<u16>)]) -> String {
    let mut names = vec![format!("Called {{ language: 0x409, units: {} }}", literal(&family.english))];
    if family.neutral != family.english {
        names.push(format!("Called {{ language: 0, units: {} }}", literal(&family.neutral)));
    }
    for (at, language, text) in named {
        if *at == index {
            names.push(format!("Called {{ language: {language:#x}, units: {} }}", literal(text)));
        }
    }
    names.join(", ")
}

/// 出力 `golden` から、表 `name` の Rust を作る。
///
/// # Errors
/// 行の形が違うか、確かめる事実に合わなければ、その説明。
pub fn generate(golden: &str, name: &str, windows: &str) -> Result<String, String> {
    let Lists { shared, families, aliases, named, faces } = Lists::read(golden)?;
    if !sorted(&families)? {
        return Err("族の並びが大文字にした名前の順でない".to_owned());
    }
    let [sans, serif, mono] = shared.as_slice() else { return Err("共通の族が三つでない".to_owned()) };
    let mut places = Vec::new();
    for generic in [sans, serif, mono] {
        let index = index_of(&families, &generic.english)?;
        if families.get(index) != Some(generic) {
            return Err("共通の族が並びの中の族と違う".to_owned());
        }
        places.push(index.to_string());
    }
    let mut others = Vec::new();
    for (name, english) in aliases {
        others.push(Other { family: english.map(|english| index_of(&families, &english)).transpose()?, name });
    }
    let expected = families.iter().map(|family| &family.english).chain(others.iter().map(|other| &other.name)).chain(named.iter().map(|(.., text)| text));
    if !faces.iter().map(|(name, _)| name).eq(expected) {
        return Err("LOGFONT の名前の並びが、族と族でない英語でない名前の並びと違う".to_owned());
    }
    let localized = faces.iter().skip(families.len().saturating_add(others.len()));
    for ((index, ..), (_, answer)) in named.iter().zip(localized) {
        if faces.get(*index).map(|(_, english)| english) != Some(answer) {
            return Err("英語でない名前の LOGFONT の答えが、英語の名前の答えと違う".to_owned());
        }
    }
    let mut out = String::new();
    out.line(format_args!("/// {windows} で測った機械の書体の族。"));
    out.line(format_args!("static {name}: Machine = Machine {{"));
    out.line(format_args!("    families: &["));
    let mut answers = faces.iter().map(|(_, shapes)| shapes);
    for ((index, family), shapes) in families.iter().enumerate().zip(answers.by_ref()) {
        let [em, ascent, descent, line] = family.cells.as_slice() else { return Err("寸法が四つでない".to_owned()) };
        let whole = WHOLE.iter().any(|name| name.encode_utf16().eq(family.english.iter().copied()));
        if whole && em != line {
            return Err("全ての高さを測った族の行の高さが em と違う".to_owned());
        }
        out.line(format_args!("        Listed {{"));
        out.line(format_args!("            names: &[{}],", titles(index, family, &named)));
        out.line(format_args!("            face: {},", literal(&family.face)));
        out.line(format_args!("            cells: Cells {{ em: {em}, ascent: {ascent}, descent: {descent}, line: {line} }},"));
        out.line(format_args!("            charset: {},", family.charset));
        out.line(format_args!("            whole: {whole},"));
        out.line(format_args!("            shapes: {shapes},"));
        out.line(format_args!("        }},"));
    }
    out.line(format_args!("    ],"));
    out.line(format_args!("    others: &["));
    for (other, shapes) in others.iter().zip(answers) {
        out.line(format_args!("        Other {{ name: {}, family: {:?}, shapes: {shapes} }},", literal(&other.name), other.family));
    }
    out.line(format_args!("    ],"));
    out.line(format_args!("    shared: [{}],", places.join(", ")));
    out.line(format_args!("}};"));
    Ok(out)
}
