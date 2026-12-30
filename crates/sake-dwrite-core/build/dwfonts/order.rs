//! 模倣した書体の元と、書体の集まりの中の順。

use super::{Family, Font};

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
pub(super) type Origin = (usize, u32, Vec<u32>, usize);

/// 家族の並び `families` の全ての書体の、家族の順の見分け。模倣した書体は元の書体の見分け。
pub(super) fn origins(families: &[Family]) -> Result<Vec<Vec<Origin>>, String> {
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
pub(super) fn stored(family: &Family, paths: &[String], renewed: bool) -> Result<Vec<usize>, String> {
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
