//! IDWriteGdiInterop の表を、機械ごとに測った出力 (guest/dwgdiname.golden と .ja-golden) から作る。
//!
//! 出力の行 (書き方は guest/dwgdiname.c):
//! - font F N hr=0 lf=太さ 傾き "GDI の家族の名前": 家族 F の N 番目の書体の LOGFONT。
//! - name "GDI の名前": 続く行が、その名前の LOGFONT が選ぶ書体の変わる所。
//! - ` 太さ 傾き hr=0 w st sy sim lf=太さ 傾き "家族" "書体" glyphs=字の数`: 頼む太さがこれ以上なら選ぶ書体。失敗なら hr の値だけ。

use std::collections::BTreeMap;

use sake_tablegen::unescape;

/// LOGFONT に入る名前の長さ (終わりの NUL を除く)。
const LONGEST: usize = 31;

/// 引用符で囲んだ名前を、並んだ順に。
fn quoted(line: &str) -> Result<Vec<String>, String> {
    line.split('"').skip(1).step_by(2).map(unescape).collect()
}

/// 空白で区切った `index` 番目の数 (`key=` が前に付いていてもよい)。
fn number(words: &[&str], index: usize, line: &str) -> Result<u32, String> {
    let word = words.get(index).ok_or_else(|| format!("欄が足りない: {line}"))?;
    let digits = word.rsplit('=').next().unwrap_or(word);
    digits.parse().map_err(|error| format!("{line}: {error}"))
}

/// 一つの名前の、傾き無しと有りの変わり目の字句。
type Steps = (String, [Vec<String>; 2]);

/// 測った出力の、書体ごとの LOGFONT の字句と、名前ごとの変わり目。
fn read(golden: &str) -> Result<(Vec<Vec<String>>, BTreeMap<Vec<u16>, Steps>), String> {
    let mut converted: Vec<Vec<String>> = Vec::new();
    let mut names: BTreeMap<Vec<u16>, Steps> = BTreeMap::new();
    let mut current: Option<Vec<u16>> = None;
    for line in golden.lines().map(|line| line.trim_end_matches('\r')) {
        let words: Vec<&str> = line.split(' ').collect();
        if line.starts_with("font ") {
            let (family, font) = (number(&words, 1, line)?, number(&words, 2, line)?);
            if usize::try_from(family) == Ok(converted.len()) {
                converted.push(Vec::new());
            }
            let row = converted.last_mut().ok_or_else(|| format!("家族の順でない: {line}"))?;
            if usize::try_from(font) != Ok(row.len()) {
                return Err(format!("書体の順でない: {line}"));
            }
            let face = quoted(line)?.pop().ok_or_else(|| format!("名前が無い: {line}"))?;
            row.push(format!("({}, {}, {face:?})", number(&words, 4, line)?, number(&words, 5, line)?));
        } else if line.starts_with("name ") {
            let name = quoted(line)?.pop().ok_or_else(|| format!("名前が無い: {line}"))?;
            let units: Vec<u16> = name.encode_utf16().take(LONGEST).collect();
            // 切ると同じになる名前は、同じ頼みなので初めの測定だけを持つ。
            current = (!names.contains_key(&units)).then(|| units.clone());
            if current.is_some() {
                names.insert(units, (name, [Vec::new(), Vec::new()]));
            }
        } else if line.starts_with(' ') {
            let Some(name) = &current else { continue };
            let (from, italic) = (number(&words, 1, line)?, number(&words, 2, line)?);
            let steps = names.get_mut(name).and_then(|(_, steps)| steps.get_mut(usize::from(italic != 0))).ok_or_else(|| format!("名前の前の行: {line}"))?;
            let found = if words.get(3) == Some(&"hr=0") {
                let texts = quoted(line)?;
                let [family, face] = texts.as_slice() else { return Err(format!("名前が足りない: {line}")) };
                let glyphs = number(&words, words.len().saturating_sub(1), line)?;
                format!(
                    "Some(Found {{ shape: Shape {{ weight: {}, stretch: {}, style: {} }}, simulations: {}, weight: {}, family: {family:?}, face: {face:?}, glyphs: {glyphs} }})",
                    number(&words, 4, line)?,
                    number(&words, 5, line)?,
                    number(&words, 6, line)?,
                    number(&words, 7, line)?,
                    number(&words, 8, line)?
                )
            } else {
                "None".to_owned()
            };
            steps.push(format!("Step {{ from: {from}, found: {found} }}"));
        }
    }
    Ok((converted, names))
}

/// 測った出力 `golden` の表の Rust のソース。
pub(crate) fn generate(machine: &str, golden: &str) -> Result<String, String> {
    let (converted, names) = read(golden)?;
    let mut source = format!("/// 家族と書体の順の、LOGFONT の (太さ, 傾き, GDI の家族の名前)。\nconst CONVERTED_{machine}: &[&[(u32, u8, &str)]] = &[\n");
    for family in converted {
        source.push_str(&format!("    &[{}],\n", family.join(", ")));
    }
    source.push_str(&format!("];\n/// GDI の名前ごとの、傾き無しと有りの変わり目。\nconst NAMES_{machine}: &[(&str, [&[Step]; 2])] = &[\n"));
    for (name, [upright, italic]) in names.into_values() {
        source.push_str(&format!("    ({name:?}, [&[{}], &[{}]]),\n", upright.join(", "), italic.join(", ")));
    }
    source.push_str("];\n");
    Ok(source)
}
