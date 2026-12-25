//! DirectWrite のシステムの書体の集まりの表 (win/dwrite/fonts.rs) を、機械ごとの Windows 実機の出力 (guest/dwfonts.c・dwfresh.c・dwtypo.c・
//! dwtypofresh.c の出力) から作る。
//!
//! 出力の行 (書き方は guest/dwfonts.c):
//! - family.F 地域="名前" ...: 家族 F の名前。
//! - font.F.N w=太さ st=幅 sy=傾き sim=模倣 sym=記号の書体か m=設計の寸法の 10 語: 家族 F の N 番目の書体。
//! - face.F.N 地域="名前" ...: 書体の名前。
//! - file.F.N type=face の種類 index=ファイルの中の番号 sim=模倣 glyphs=字の数 path=道筋: 書体の実体。
//!
//! 家族と書体の番号が 0 から隙間なく続くこと、face の模倣が書体の模倣と同じこと、模倣した書体の元が同じ家族に
//! 一つだけあり、寸法・記号の印・字の数が元と同じこと、家族の書体が並べ替えの手順を測った数を超えないことも確かめ、合わなければビルドを失敗させる。

use sake_tablegen::{Lines, each};
use crate::localenames::unescape;

/// 測った機械。
pub struct Machine {
    /// 表の名前。
    pub name: &'static str,
    /// 表の説明。
    pub about: &'static str,
    /// 出力のファイルの拡張子。
    pub extension: &'static str,
    /// 配布物 (Windows Terminal) の中の書体のファイルの置き場所。出力は版で変わらない名前だけを書くので、測った機械の道筋を補う。
    package: &'static str,
}

/// 測った機械の並び。
pub const MACHINES: [Machine; 2] = [
    Machine {
        name: "WESTERN",
        about: "CI の windows-2025 (1252) の書体の集まり。",
        extension: "golden",
        package: "C:\\PROGRAM FILES\\WINDOWSAPPS\\MICROSOFT.WINDOWSTERMINAL_1.23.20211.0_X64__8WEKYB3D8BBWE\\",
    },
    Machine {
        name: "JAPANESE",
        about: "日本語版 Windows 11 実機 (932、808 の PC) の書体の集まり。",
        extension: "ja-golden",
        package: "C:\\PROGRAM FILES\\WINDOWSAPPS\\MICROSOFT.WINDOWSTERMINAL_1.25.3521.0_X64__8WEKYB3D8BBWE\\",
    },
];

/// 一つの書体。
#[derive(PartialEq, Eq)]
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

/// 配布物を `package` に置く機械の、書体のファイルの名前 `path` の道筋の字句。
fn located(package: &str, path: &str) -> String {
    if path.contains('\\') { format!("{path:?}") } else { format!("{:?}", format!("{package}{path}")) }
}

/// 行 `key 残り` の番号の部分 `F.N` と残り。
fn numbered<'a>(line: &'a str, prefix: &str) -> Option<(&'a str, &'a str)> {
    line.strip_prefix(prefix)?.split_once(' ')
}

/// 配布物を `package` に置く機械の、出力 `golden` の家族の並び。名前の並びと道筋は `names` と `paths` に一度だけ置く。
fn families(package: &str, golden: &str, names: &mut Vec<String>, paths: &mut Vec<String>) -> Result<Vec<Family>, String> {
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
                family.fonts.push(Font { numbers: values, metrics, names: text, kind: *kind, index: *index, glyphs: *glyphs, path: place(paths, located(package, &unescape(path)?)) });
            }
            _ => return Err(format!("行の順が違う: {line}")),
        }
    }
    if families.is_empty() || font.is_some() {
        return Err("家族が無いか、最後の書体が終わっていない".to_owned());
    }
    Ok(families)
}

/// 模倣した書体 `font` の模倣の元: 同じ実体で模倣していない、太さと幅が同じ書体 (太字の模倣は太さを残さないので、ただ一つの書体) の番号。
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

/// 模倣していない書体を方式の違う集まりの間でも見分けるもの: 実体 (道筋と番号)、形 (太さ・幅・傾き)、同じ実体と形の書体の中での順。
/// 可変の書体の大きさ向け (Sitka の Small・Text など) は形が同じで、どの方式でも同じ順に並ぶ。
type Origin = (usize, u32, Vec<u32>, usize);

/// 家族の並び `families` の全ての書体の、家族の順の見分け。模倣した書体は元の書体の見分け。
fn origins(families: &[Family]) -> Result<Vec<Vec<Origin>>, String> {
    let mut seen: Vec<Origin> = Vec::new();
    let mut all = Vec::new();
    for family in families {
        let mut real: Vec<Option<Origin>> = Vec::new();
        for font in &family.fonts {
            let [weight, stretch, style, simulations, _] = font.numbers.as_slice() else { return Err("書体の欄が足りない".to_owned()) };
            if *simulations != 0 {
                real.push(None);
                continue;
            }
            let shape = vec![*weight, *stretch, *style];
            let order = seen.iter().filter(|(path, index, known, _)| (*path, *index, known) == (font.path, font.index, &shape)).count();
            seen.push((font.path, font.index, shape, order));
            real.push(seen.last().cloned());
        }
        let mut found = Vec::new();
        for (font, own) in family.fonts.iter().zip(&real) {
            let origin = match own {
                Some(own) => own.clone(),
                None => match real.get(instance(family, font)?) {
                    Some(Some(origin)) => origin.clone(),
                    Some(None) | None => return Err("模倣した書体の元が模倣している".to_owned()),
                },
            };
            found.push(origin);
        }
        all.push(found);
    }
    Ok(all)
}

/// 測った並べ替えの手順が決まる、家族の模倣していない書体の最大の数: これより多いと、Windows は軸を先頭・中央・末の三つでなく九つの要素から
/// 選ぶ (win/dwrite/sorting.rs)。
const MOST: usize = 41;

/// 家族 `family` の模倣していない書体の番号の、もとの書体の集まりの中の順。`renewed` は更新を確かめた後の集まりか。
///
/// guest/dwpick.golden・dwtypomatch.golden・dwsim.golden の全ての組の選ぶ順から決めた規則:
/// - 初めの集まりは、Windows のフォルダの書体が先で、配布物の書体が後。その中では、形ごとの初めの書体、二つ目の書体、の順 (可変の書体の
///   大きさ向けの名前ごとに、全ての太さと傾きが続く)。
/// - 更新を確かめた後の集まりは、配布物の書体が先で、Windows のフォルダの書体が後。その中では、ファイルごとに、同じ順。
fn stored(family: &Family, paths: &[String], renewed: bool) -> Result<Vec<usize>, String> {
    let mut files: Vec<usize> = Vec::new();
    let mut seen: Vec<(Option<usize>, bool, &[u32])> = Vec::new();
    let mut keyed = Vec::new();
    for (number, font) in family.fonts.iter().enumerate() {
        let (Some(shape), Some(simulations)) = (font.numbers.get(..3), font.numbers.get(3)) else { return Err("書体の欄が足りない".to_owned()) };
        if *simulations != 0 {
            continue;
        }
        let packaged = paths.get(font.path).ok_or("道筋が無い")?.contains("WINDOWSAPPS");
        let file = files.iter().position(|known| *known == font.path).unwrap_or_else(|| {
            files.push(font.path);
            files.len().saturating_sub(1)
        });
        let group = (renewed.then_some(file), packaged, shape);
        let order = seen.iter().filter(|known| **known == group).count();
        seen.push(group);
        keyed.push(((packaged != renewed, group.0, order), number));
    }
    if keyed.len() > MOST {
        return Err(format!("並べ替えの手順を測っていない数の書体: {}", keyed.len()));
    }
    keyed.sort_by_key(|(key, _)| *key);
    Ok(keyed.into_iter().map(|(_, number)| number).collect())
}

/// 道筋 `path` のファイルの、出力に現れた実体の数 (一番大きい番号の次)。
fn faces_in(read: &[Vec<Family>], path: usize) -> u32 {
    let mut faces = 1;
    for families in read {
        for family in families {
            for font in &family.fonts {
                if font.path == path {
                    faces = faces.max(font.index.saturating_add(1));
                }
            }
        }
    }
    faces
}

/// 機械の表の欄と、更新を確かめた後の集まりか ([`generate`] の受ける出力の順)。
const FIELDS: [(&str, bool); 4] = [("shapes", false), ("shapes_renewed", true), ("typographic", false), ("typographic_renewed", true)];

/// 全ての機械の、一度だけ置く行。
#[derive(Default)]
struct Shared {
    /// 名前の並び。
    names: Vec<String>,
    /// 道筋。
    paths: Vec<String>,
    /// 書体の行。
    fonts: Vec<String>,
}

/// 機械 `machine` の四つの出力 (`FIELDS` の順) の表の Rust のソース。
fn collections(machine: &Machine, goldens: &[String; 4], shared: &mut Shared) -> Result<String, String> {
    let mut read = Vec::new();
    for golden in goldens {
        read.push(families(machine.package, golden, &mut shared.names, &mut shared.paths)?);
    }
    let mut instances: Vec<Origin> = Vec::new();
    let mut out = format!("/// {}\npub(super) static {}: Collections = Collections {{", machine.about, machine.name);
    for (families, (field, renewed)) in read.iter().zip(FIELDS) {
        let mut rows = Vec::new();
        for (family, origins) in families.iter().zip(origins(families)?) {
            let mut listed = Vec::new();
            for (font, origin) in family.fonts.iter().zip(origins) {
                let [weight, stretch, style, simulations, symbol] = font.numbers.as_slice() else { return Err("書体の欄が足りない".to_owned()) };
                let instance = instances.iter().position(|known| *known == origin).unwrap_or(instances.len());
                if instance == instances.len() {
                    instances.push(origin);
                }
                let faces = faces_in(&read, font.path);
                let row = format!(
                    "FontRow {{ instance: {instance}, shape: Shape {{ weight: {weight}, stretch: {stretch}, style: {style} }}, simulations: {simulations}, symbol: {symbol}, metrics: {:?}, names: NAMES_{}, kind: {}, index: {}, faces: {faces}, glyphs: {}, path: PATH_{} }}",
                    font.metrics, font.names, font.kind, font.index, font.glyphs, font.path
                );
                listed.push(format!("&FONT_{}", place(&mut shared.fonts, row)));
            }
            let real = stored(family, &shared.paths, renewed)?.into_iter().map(|number| listed.get(number).cloned().ok_or("書体が無い")).collect::<Result<Vec<_>, _>>()?;
            rows.push(format!("\n    FamilyRow {{ names: NAMES_{}, fonts: &[{}], real: &[{}] }}", family.names, listed.join(", "), real.join(", ")));
        }
        out.put(format_args!("\n{field}: &[{}],", rows.join(", ")));
    }
    out.push_str("\n};\n");
    Ok(out)
}

/// 機械ごとの四つの出力 (`MACHINES` の順の、`FIELDS` の順) の表の Rust のソース。同じ書体は一つの行にまとめる。
///
/// # Errors
/// 出力の行が上の書き方と違うか、確かめる事実と合わない。
pub fn generate(goldens: &[[String; 4]; 2]) -> Result<String, String> {
    let mut shared = Shared::default();
    let mut machines = String::new();
    for (machine, goldens) in MACHINES.iter().zip(goldens) {
        machines.push_str(&collections(machine, goldens, &mut shared).map_err(|error| format!("{}: {error}", machine.name))?);
    }
    let mut out = each("家族か書体の名前の並び。", "const NAMES", "Strings", &shared.names);
    out.push_str(&each("書体のファイルの道筋。", "const PATH", "&str", &shared.paths));
    out.push_str(&each("書体。", "static FONT", "FontRow", &shared.fonts));
    out.push_str(&machines);
    Ok(out)
}
