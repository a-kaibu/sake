//! DirectWrite のシステムの書体の集まりの表 (win/dwrite/fonts.rs) を、Windows 実機の出力 (guest/dwfonts.c の出力) から作る。
//!
//! 出力の行 (書き方は guest/dwfonts.c):
//! - family.F 地域="名前" ...: 家族 F の名前。
//! - font.F.N w=太さ st=幅 sy=傾き sim=模倣 sym=記号の書体か m=設計の寸法の 10 語: 家族 F の N 番目の書体。
//! - face.F.N 地域="名前" ...: 書体の名前。
//! - file.F.N type=face の種類 index=ファイルの中の番号 sim=模倣 glyphs=字の数 path=道筋: 書体の実体。
//!
//! 家族と書体の番号が 0 から隙間なく続くこと、face の模倣が書体の模倣と同じこと、模倣した書体の元が同じ家族に
//! 一つだけあり、寸法・記号の印・字の数が元と同じことも確かめ、合わなければビルドを失敗させる。

use crate::emit::{Lines, table};
use crate::localenames::unescape;

/// 一つの書体。
struct Font {
    numbers: Vec<u32>,
    metrics: Vec<u32>,
    names: usize,
    kind: u32,
    index: u32,
    glyphs: u32,
    path: usize,
}

/// 一つの家族。
struct Family {
    names: usize,
    fonts: Vec<Font>,
}

/// `key=数` の並びの値 (`keys` の順)。
fn numbers(text: &str, keys: &[&str]) -> Result<Vec<u32>, String> {
    let mut fields = text.split(' ');
    let mut values = Vec::new();
    for key in keys {
        let field = fields.next().and_then(|field| field.strip_prefix(key)).and_then(|field| field.strip_prefix('=')).ok_or_else(|| format!("{key} が無い: {text}"))?;
        values.push(field.parse::<u32>().map_err(|error| format!("{text}: {error}"))?);
    }
    Ok(values)
}

/// ` 地域="名前"` の並びの Rust の配列の字句。
fn strings(text: &str) -> Result<String, String> {
    let mut out = String::from("&[");
    let mut rest = text;
    while !rest.is_empty() {
        let (locale, tail) = rest.split_once("=\"").ok_or_else(|| format!("名前の無い地域: {text}"))?;
        let (value, tail) = tail.split_once('"').ok_or_else(|| format!("閉じない名前: {text}"))?;
        out.put(format_args!("({:?}, {:?}), ", locale.trim_start(), unescape(value)?));
        rest = tail;
    }
    out.push(']');
    Ok(out)
}

/// `items` の中の `item` の番号 (無ければ足す)。
fn place(items: &mut Vec<String>, item: String) -> usize {
    items.iter().position(|known| *known == item).unwrap_or_else(|| {
        items.push(item);
        items.len().saturating_sub(1)
    })
}

/// 行 `key 残り` の番号の部分 `F.N` と残り。
fn numbered<'a>(line: &'a str, prefix: &str) -> Option<(&'a str, &'a str)> {
    line.strip_prefix(prefix)?.split_once(' ')
}

/// 出力 `golden` の家族の並び。名前の並びと道筋は `names` と `paths` に一度だけ置く。
fn families(golden: &str, names: &mut Vec<String>, paths: &mut Vec<String>) -> Result<Vec<Family>, String> {
    let mut families: Vec<Family> = Vec::new();
    let mut font: Option<(Vec<u32>, Vec<u32>, Option<usize>)> = None;
    for line in golden.lines().map(|line| line.trim_end_matches('\r')) {
        if let Some((number, rest)) = numbered(line, "family.") {
            if number != families.len().to_string() || font.is_some() {
                return Err(format!("家族の順でない: {line}"));
            }
            families.push(Family { names: place(names, strings(rest)?), fonts: Vec::new() });
            continue;
        }
        let Some(((kind, number), rest)) = line.split_once(' ').and_then(|(head, rest)| Some((head.split_once('.')?, rest))) else { continue };
        let family = families.last().ok_or_else(|| format!("家族の前の書体: {line}"))?.fonts.len();
        if number != format!("{}.{family}", families.len().saturating_sub(1)) {
            return Err(format!("書体の順でない: {line}"));
        }
        match (kind, font.take()) {
            ("font", None) => {
                let (head, metrics) = rest.split_once(" m=").ok_or_else(|| format!("寸法が無い: {line}"))?;
                let metrics = metrics.split(',').map(|word| u32::from_str_radix(word, 16).map_err(|error| format!("{line}: {error}"))).collect::<Result<Vec<_>, _>>()?;
                font = Some((numbers(head, &["w", "st", "sy", "sim", "sym"])?, metrics, None));
            }
            ("face", Some((values, metrics, None))) => font = Some((values, metrics, Some(place(names, strings(rest)?)))),
            ("file", Some((values, metrics, Some(text)))) => {
                let (head, path) = rest.split_once(" path=").ok_or_else(|| format!("道筋が無い: {line}"))?;
                let made = numbers(head, &["type", "index", "sim", "glyphs"])?;
                let [kind, index, simulations, glyphs] = made.as_slice() else { return Err(format!("実体の欄が足りない: {line}")) };
                if values.get(3) != Some(simulations) || metrics.len() != 10 {
                    return Err(format!("書体と実体が合わない: {line}"));
                }
                let family = families.last_mut().ok_or("家族が無い")?;
                family.fonts.push(Font { numbers: values, metrics, names: text, kind: *kind, index: *index, glyphs: *glyphs, path: place(paths, format!("{:?}", unescape(path)?)) });
            }
            _ => return Err(format!("行の順が違う: {line}")),
        }
    }
    if families.is_empty() || font.is_some() {
        return Err("家族が無いか、最後の書体が終わっていない".to_owned());
    }
    Ok(families)
}

/// 書体 `font` の模倣の元: 同じ実体で模倣していない、太さと幅が同じ書体 (太字の模倣は太さを残さないので、ただ一つの書体) の番号。
/// 元と、寸法・記号の印・字の数が同じことも確かめる。
fn instance(family: &Family, font: &Font) -> Result<usize, String> {
    let missing = || format!("模倣した書体の元が一つに決まらない: {:?}", font.numbers);
    let [weight, stretch, _, simulations, symbol] = font.numbers.as_slice() else { return Err("書体の欄が足りない".to_owned()) };
    let mut origins = Vec::new();
    for (number, other) in family.fonts.iter().enumerate() {
        let [known, wide, _, real, _] = other.numbers.as_slice() else { return Err("書体の欄が足りない".to_owned()) };
        if *real == 0 && (other.path, other.index, wide) == (font.path, font.index, stretch) && (simulations & 1 != 0 || known == weight) {
            origins.push((number, other));
        }
    }
    let [(number, origin)] = origins.as_slice() else { return Err(missing()) };
    if (&origin.metrics, origin.numbers.get(4), origin.glyphs) != (&font.metrics, Some(symbol), font.glyphs) {
        return Err(missing());
    }
    Ok(*number)
}

/// 表の Rust のソース。
///
/// # Errors
/// 出力の行が上の書き方と違うか、確かめる事実と合わない。
pub fn generate(golden: &str) -> Result<String, String> {
    let (mut names, mut paths) = (Vec::new(), Vec::new());
    let families = families(golden, &mut names, &mut paths)?;
    let mut rows = Vec::new();
    let mut before = 0usize;
    for family in &families {
        let mut fonts = String::new();
        for font in &family.fonts {
            let [weight, stretch, style, simulations, symbol] = font.numbers.as_slice() else { return Err("書体の欄が足りない".to_owned()) };
            let origin = before.saturating_add(instance(family, font)?);
            fonts.line(format_args!(
                "        FontRow {{ instance: {origin}, shape: Shape {{ weight: {weight}, stretch: {stretch}, style: {style} }}, simulations: {simulations}, symbol: {symbol}, metrics: {:?}, names: NAMES[{}], kind: {}, index: {}, glyphs: {}, path: PATHS[{}] }},",
                font.metrics, font.names, font.kind, font.index, font.glyphs, font.path
            ));
        }
        before = before.saturating_add(family.fonts.len());
        rows.push(format!("\n    FamilyRow {{ names: NAMES[{}], fonts: &[\n{fonts}    ] }}", family.names));
    }
    let mut out = table("家族と書体の名前の並び。", "const NAMES", "Strings", &names);
    out.push_str(&table("書体のファイルの道筋 (WindowsApps の下のファイルは、版で変わらない名前だけ)。", "const PATHS", "&str", &paths));
    out.push_str(&table("家族の並び。", "pub(super) static FAMILIES", "FamilyRow", &rows));
    Ok(out)
}
