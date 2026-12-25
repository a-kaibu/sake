//! 書体に無い文字の代わりの書体の表 (win/dwrite/fallback.rs) を、全ての文字を測った Windows 実機の出力 (guest/dwfallmap.golden と
//! .ja-golden) から作る。
//!
//! 文字の範囲は `OUT_DIR` の .bin に書く (4 バイトの語の並び)。Rust の配列の字句にすると、要素の数だけ検査の時間とメモリが要る。

use std::collections::{BTreeMap, BTreeSet};

use sake_tablegen::Lines;

/// 測った言語の地域。並びは win/dwrite/fallback.rs の `Tongue` の順。
const LOCALES: [&str; 6] = ["en-us", "ja-JP", "zh-CN", "zh-TW", "ko-KR", "zh-HK"];

/// 文字の数。
const POINTS: u32 = 0x11_0000;

/// 組の番号のビットの数。上に文字が入る。
const GROUP_BITS: u32 = 11;

/// `OUT_DIR` に書くファイルの名前と中身。
pub type Files = Vec<(String, Vec<u8>)>;

/// 結合する文字の、後に続く文字の組。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lead {
    /// 結合しない文字は続かない。
    Alone,
    /// この組の文字が続く。
    Group(usize),
    /// 書体の持つどの文字も続く。
    Glue,
}

/// 一行に見出しがあり、次の行から文字の範囲が並ぶもの。
#[derive(Clone, Copy)]
enum Head {
    /// 組の番号。
    Group(u32),
    /// `Locale::marks` の番号。
    Mark(usize),
    /// 前の文字の書体に無くても続く文字。
    Always,
    /// この組の後には続かない、`Always` の文字。
    Apart(usize),
    /// 書体に無い文字。
    Lack,
    /// 範囲の並ばない行。
    Other,
}

/// 一つの地域の表。
struct Locale<'a> {
    name: &'a str,
    /// 同じ表の地域の番号。
    same: usize,
    /// 結合しない文字の組の家族。
    groups: Vec<Option<&'a str>>,
    /// 結合しない文字の範囲: 初め、終わり、組。
    runs: Vec<(u32, u32, u32)>,
    /// 結合する文字の、後に続く組と家族。
    marks: Vec<(Lead, Option<&'a str>)>,
    /// 結合する文字ごとの、`marks` の番号。
    marked: BTreeMap<u32, usize>,
    /// `Head::Always` の文字。
    always: BTreeSet<u32>,
    /// `Head::Apart` の文字ごとの組。
    apart: BTreeMap<u32, Vec<usize>>,
}

/// 家族の一つの書体に無い文字の範囲。
struct Lack<'a> {
    family: &'a str,
    font: u32,
    runs: Vec<(u32, u32)>,
}

/// `初め-終わり` か `文字` を `,` で並べた行の範囲。
fn ranges(line: &str) -> Result<Vec<(u32, u32)>, String> {
    let point = |text: &str| u32::from_str_radix(text, 16).map_err(|error| format!("{line}: {error}"));
    line.trim()
        .split(',')
        .map(|range| {
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            Ok((point(first)?, point(last)?))
        })
        .collect()
}

/// `"名前"/太さ/...` の名前。`none` は `None`。
fn family(text: &str) -> Result<Option<&str>, String> {
    if text == "none" {
        return Ok(None);
    }
    let (name, _) = text.strip_prefix('"').and_then(|rest| rest.split_once('"')).ok_or_else(|| format!("書体の書き方: {text}"))?;
    Ok(Some(name))
}

impl<'a> Locale<'a> {
    /// 地域の名前を除いた見出し `rest` を加える。見出しでなければ `None`。
    fn head(&mut self, rest: &'a str) -> Result<Option<Head>, String> {
        let broken = || format!("{} の見出しの書き方: {rest}", self.name);
        if let Some((number, font)) = rest.strip_prefix(" group ").and_then(|rest| rest.split_once(' ')) {
            if self.groups.len().to_string() != number {
                return Err(broken());
            }
            self.groups.push(family(font)?);
            return Ok(Some(Head::Group(number.parse().map_err(|_| broken())?)));
        }
        if let Some((lead, font)) = rest.strip_prefix(" mark ").and_then(|rest| rest.split_once(' ')) {
            let lead = match lead {
                "alone" => Lead::Alone,
                "glue" => Lead::Glue,
                number => Lead::Group(number.parse().map_err(|_| broken())?),
            };
            let number = self.marks.len();
            self.marks.push((lead, family(font)?));
            return Ok(Some(Head::Mark(number)));
        }
        if let Some(group) = rest.strip_prefix(" apart ") {
            return Ok(Some(Head::Apart(group.parse().map_err(|_| broken())?)));
        }
        Ok((rest == " always").then_some(Head::Always))
    }

    /// 見出し `head` の文字の範囲を加える。
    fn add(&mut self, head: Head, (first, last): (u32, u32)) {
        match head {
            Head::Group(group) => self.runs.push((first, last, group)),
            Head::Mark(mark) => self.marked.extend((first..=last).map(|point| (point, mark))),
            Head::Always => self.always.extend(first..=last),
            Head::Apart(group) => (first..=last).for_each(|point| self.apart.entry(point).or_default().push(group)),
            Head::Lack | Head::Other => {}
        }
    }

    /// 組の Rust のソースと、全ての文字の範囲。結合する文字の組は、結合しない文字の組の後に置く。
    fn grouped(&self, families: &[&str]) -> Result<(Vec<String>, Vec<(u32, u32, u32)>), String> {
        let group = |family: Option<&str>, bond: &str| {
            let stand = family.map_or("None".to_owned(), |family| format!("Some({})", families.iter().take_while(|known| **known != family).count()));
            format!("Group {{ stand: {stand}, bond: {bond} }}")
        };
        let mut groups: Vec<String> = self.groups.iter().map(|family| group(*family, "Bond::Own")).collect();
        let mut runs = self.runs.clone();
        for (point, mark) in &self.marked {
            let (lead, family) = self.marks.get(*mark).ok_or("結合する文字の組")?;
            let after = if let Lead::Group(group) = lead { format!("Some({group})") } else { "None".to_owned() };
            let bond = match (self.always.contains(point), *lead == Lead::Glue) {
                (true, true) => return Err(format!("{}: {point:x} はいつも続き、どの文字も後に続く", self.name)),
                (true, false) => format!("Bond::Always {{ lead: {after}, apart: &{:?} }}", self.apart.get(point).map_or(&[][..], Vec::as_slice)),
                (false, glue) => format!("Bond::Mark {{ lead: {after}, glue: {glue} }}"),
            };
            let source = group(*family, &bond);
            let number = groups.iter().position(|known| *known == source).unwrap_or(groups.len());
            if number == groups.len() {
                groups.push(source);
            }
            let number = u32::try_from(number).map_err(|error| error.to_string())?;
            match runs.last_mut() {
                Some((_, last, held)) if *held == number && last.checked_add(1) == Some(*point) => *last = *point,
                Some(_) | None => runs.push((*point, *point, number)),
            }
        }
        Ok((groups, runs))
    }
}

/// 測った出力 `golden` の、地域の表と、家族の書体に無い文字。
fn read(golden: &str) -> Result<(Vec<Locale<'_>>, Vec<Lack<'_>>), String> {
    let (mut locales, mut lacks): (Vec<Locale<'_>>, Vec<Lack<'_>>) = (Vec::new(), Vec::new());
    let mut head = Head::Other;
    for line in golden.lines() {
        let broken = || format!("行の書き方: {line}");
        if line.starts_with("odd ") {
            return Err(format!("結合する文字の規則に合わない: {line}"));
        }
        if let Some(rest) = line.strip_prefix("lacks ") {
            let (font, name) = rest.split_once(' ').ok_or_else(broken)?;
            lacks.push(Lack { family: family(name)?.ok_or_else(broken)?, font: font.parse().map_err(|_| broken())?, runs: Vec::new() });
            head = Head::Lack;
            continue;
        }
        if let Some((name, same)) = line.split_once(" as ") {
            let same = same.parse().map_err(|_| broken())?;
            locales.push(Locale { name, same, groups: Vec::new(), runs: Vec::new(), marks: Vec::new(), marked: BTreeMap::new(), always: BTreeSet::new(), apart: BTreeMap::new() });
            head = Head::Other;
            continue;
        }
        let known = locales.last_mut().and_then(|locale| line.strip_prefix(locale.name).map(|rest| locale.head(rest))).transpose()?.flatten();
        if let Some(known) = known {
            head = known;
        } else if line.starts_with(' ') && !line.contains(" class ") {
            for range in ranges(line)? {
                match (head, lacks.last_mut(), locales.last_mut()) {
                    (Head::Lack, Some(lack), _) => lack.runs.push(range),
                    (Head::Group(_) | Head::Mark(_) | Head::Always | Head::Apart(_), _, Some(locale)) => locale.add(head, range),
                    (Head::Lack | Head::Other | Head::Group(_) | Head::Mark(_) | Head::Always | Head::Apart(_), _, _) => return Err(broken()),
                }
            }
        } else {
            head = Head::Other;
        }
    }
    Ok((locales, lacks))
}

/// 範囲 `runs` の、隙間の無いことを確かめた、`初めの文字 << GROUP_BITS | 組` の語の並び。
fn packed(name: &str, mut runs: Vec<(u32, u32, u32)>) -> Result<Vec<u8>, String> {
    runs.sort_unstable();
    let (mut words, mut next) = (Vec::new(), 0);
    for (first, last, group) in runs {
        if first != next || last < first || group >> GROUP_BITS != 0 {
            return Err(format!("{name}: {first:x} の範囲が前と続かない"));
        }
        words.extend((first << GROUP_BITS | group).to_le_bytes());
        next = last.checked_add(1).ok_or("範囲の終わり")?;
    }
    if next == POINTS { Ok(words) } else { Err(format!("{name}: {next:x} の後の範囲が無い")) }
}

/// 範囲 `runs` の、入る所と出る所の文字の語の並び。
fn edges(runs: &[(u32, u32)]) -> Result<Vec<u8>, String> {
    let (mut words, mut before) = (Vec::new(), None);
    for (first, last) in runs {
        if before.is_some_and(|before| *first <= before) || last < first {
            return Err(format!("{first:x} の範囲が文字の順でない"));
        }
        let end = last.checked_add(1).ok_or("範囲の終わり")?;
        words.extend(first.to_le_bytes());
        words.extend(end.to_le_bytes());
        before = Some(end);
    }
    Ok(words)
}

/// 機械 `machine` の出力 `golden` の、表の Rust のソースと、それが読む `OUT_DIR` のファイル。
///
/// # Errors
/// 出力の書き方が違うか、地域か文字の範囲が欠けている。
pub fn generate(machine: &str, golden: &str) -> Result<(String, Files), String> {
    let (locales, lacks) = read(golden)?;
    let mut families: Vec<&str> = Vec::new();
    for family in locales.iter().flat_map(|locale| locale.groups.iter().chain(locale.marks.iter().map(|(_, family)| family))).flatten() {
        if !families.contains(family) {
            families.push(family);
        }
    }
    let (mut files, mut tongues): (Files, Vec<String>) = (Vec::new(), Vec::new());
    for name in LOCALES {
        let asked = locales.iter().find(|locale| locale.name == name).ok_or_else(|| format!("地域 {name} が無い"))?;
        let locale = locales.get(asked.same).ok_or_else(|| format!("地域 {name} と同じ地域が無い"))?;
        let file = format!("dwfall_{machine}_{}.bin", locale.name);
        let (groups, runs) = locale.grouped(&families)?;
        tongues.push(format!("Language {{ runs: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{file}\")), groups: &[{}] }}", groups.join(", ")));
        if files.iter().all(|(known, _)| *known != file) {
            files.push((file, packed(name, runs)?));
        }
    }
    let mut rows = Vec::new();
    for (number, family) in families.iter().enumerate() {
        let mut fonts = Vec::new();
        for lack in lacks.iter().filter(|lack| lack.family == *family) {
            let file = format!("dwlack_{machine}_{number}_{}.bin", lack.font);
            fonts.push(format!("Lack {{ font: {}, edges: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{file}\")) }}", lack.font));
            files.push((file, edges(&lack.runs)?));
        }
        rows.push(format!("Stand {{ name: {family:?}, lacks: &[{}] }}", fonts.join(", ")));
    }
    let mut out = String::new();
    out.item("測った機械の、代わりの書体の表。", format_args!("pub(super) static {machine}_FALLBACK: Fallbacks = Fallbacks {{ languages: [{}], stands: &[{}] }};", tongues.join(", "), rows.join(", ")));
    Ok((out, files))
}
