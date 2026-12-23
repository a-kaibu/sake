//! 字の並びの組み替え: 書体の GSUB の表のうち、頼まれなくても働く特徴 (結合文字の合成 ccmp と、合字 liga)。
//!
//! Windows 実機 (guest/dwlines.golden) で、一行に収まる書体の並びごとに ccmp、次に liga の置き換えを番号の順に掛ける。特徴の並びは用字系ごとに
//! 引くが、機械の書体 (MS ゴシックとメイリオ) ではどの用字系でも同じ置き換えなので、表の全ての用字系の特徴を合わせて使う。

/// 並びの中の一つのグリフ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) struct Glyph {
    /// グリフの番号。
    pub(in crate::win::dwrite) glyph: u16,
    /// 元の文字の数。前のグリフと同じ文字から作られたグリフは 0。
    pub(in crate::win::dwrite) points: usize,
}

/// 働く特徴の、掛ける順の並び。
const FEATURES: [[u8; 4]; 2] = [*b"ccmp", *b"liga"];

/// 表の一部。位置はその初めから数える。
#[derive(Clone, Copy)]
struct Part<'a>(&'a [u8]);

impl<'a> Part<'a> {
    /// 位置 `at` の 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: ビッグエンディアンの数 @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u16>)]
    fn word(&self, at: usize) -> Option<u16> {
        self.0.get(at..)?.first_chunk().map(|bytes| u16::from_be_bytes(*bytes))
    }

    /// 位置 `at` から `index` 番目の 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: [`Part::word`] の値 @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize, usize) -> Option<u16>)]
    fn nth(&self, at: usize, index: usize) -> Option<u16> {
        self.word(index.checked_mul(2)?.checked_add(at)?)
    }

    /// 位置 `at` に数、続けてその数だけ並ぶ 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: 並びの順の数 @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Vec<u16>>)]
    fn list(&self, at: usize) -> Option<Vec<u16>> {
        let first = at.checked_add(2)?;
        (0..usize::from(self.word(at)?)).map(|index| self.nth(first, index)).collect()
    }

    /// 初めから `offset` の所の部分。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: そこから終わりまで @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Self>)]
    fn at(&self, offset: usize) -> Option<Part<'a>> {
        self.0.get(offset..).map(Part)
    }

    /// 位置 `at` の 16 ビットの数だけ進んだ所の部分。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: [`Part::at`] の部分 @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Self>)]
    fn follow(&self, at: usize) -> Option<Part<'a>> {
        self.at(usize::from(self.word(at)?))
    }

    /// Coverage の表での、グリフ `glyph` の番号。
    ///
    /// # 契約
    /// - 拒む: 読めないか知らない書き方の表なら `None`
    /// - 後: 並びか範囲にあればその番号、無ければ [`Covered::Nowhere`] @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Option<Covered>)]
    fn covers(&self, glyph: u16) -> Option<Covered> {
        match self.word(0)? {
            1 => Some(self.list(2)?.iter().position(|known| *known == glyph).map_or(Covered::Nowhere, Covered::At)),
            2 => {
                for index in 0..usize::from(self.word(2)?) {
                    let range = self.at(index.checked_mul(6)?.checked_add(4)?)?;
                    let (first, last, start) = (range.word(0)?, range.word(2)?, range.word(4)?);
                    if (first..=last).contains(&glyph) {
                        return usize::from(start).checked_add(usize::from(glyph.checked_sub(first)?)).map(Covered::At);
                    }
                }
                Some(Covered::Nowhere)
            }
            _ => None,
        }
    }
}

/// 置き換えの一覧と、そこで働く特徴の番号の並び。
struct Lookups<'a> {
    list: Part<'a>,
    stages: Vec<Vec<u16>>,
}

/// Coverage の表の中の、グリフの在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Covered {
    /// 表に無い。
    Nowhere,
    /// 表の中の番号。
    At(usize),
}

/// 一つの置き換えの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// 当たらない。
    Missed,
    /// 当たった。次に見るグリフまでの数。
    Passed(usize),
}

impl<'a> Lookups<'a> {
    /// GSUB の表 `table` の、[`FEATURES`] の置き換え。
    ///
    /// # 契約
    /// - 拒む: 読めない表なら `None`
    /// - 後: 特徴ごとの、小さい順で重なりの無い置き換えの番号 @test(letters_are_joined_and_split)
    ///
    /// 篩型で絞らない: 表はどのバイト列でも (範囲を確かめる)
    #[flux_rs::spec(fn(Part) -> Option<Self>)]
    fn read(table: Part<'a>) -> Option<Self> {
        let features = table.follow(6)?;
        let mut stages = Vec::new();
        for wanted in FEATURES {
            let mut lookups = Vec::new();
            for index in 0..usize::from(features.word(0)?) {
                let record = features.at(index.checked_mul(6)?.checked_add(2)?)?;
                if record.0.first_chunk() == Some(&wanted) {
                    lookups.extend(features.at(usize::from(record.word(4)?))?.list(2)?);
                }
            }
            lookups.sort_unstable();
            lookups.dedup();
            stages.push(lookups);
        }
        Some(Self { list: table.follow(8)?, stages })
    }

    /// 置き換え `lookup` を、並び `run` の `at` 番目のグリフに掛ける。`inner` は別の置き換えの中からか。
    ///
    /// # 契約
    /// - 拒む: 読めない表、飛ばすグリフのある置き換え、[`substituted`] の知らない種類なら `None`
    /// - 後: 部分の表のうち初めに当たったものの置き換え @test(letters_are_joined_and_split)
    /// - 変える: run
    /// - 失敗: 変えうる run — 中の置き換えの途中で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16, &mut Vec<Glyph>, usize, bool) -> Option<Outcome>)]
    fn apply(&self, lookup: u16, run: &mut Vec<Glyph>, at: usize, inner: bool) -> Option<Outcome> {
        let lookup = self.list.at(usize::from(self.list.nth(2, usize::from(lookup))?))?;
        if lookup.word(2)? != 0 {
            return None;
        }
        for offset in lookup.list(4)? {
            let mut part = lookup.at(usize::from(offset))?;
            let mut kind = lookup.word(0)?;
            if kind == 7 {
                kind = part.word(2)?;
                part = part.at(usize::from(part.word(4)?).checked_mul(0x1_0000)?.checked_add(usize::from(part.word(6)?))?)?;
            }
            let outcome = if kind == 6 && !inner { self.chained(part, run, at)? } else { substituted(kind, part, run, at)? };
            if outcome != Outcome::Missed {
                return Some(outcome);
            }
        }
        Some(Outcome::Missed)
    }

    /// 前後のグリフを見る置き換え (種類 6 の書き方 3) `part` を掛ける。
    ///
    /// # 契約
    /// - 拒む: 読めない表か、他の書き方なら `None`
    /// - 後: 前・中・後ろのグリフが全て Coverage にあれば、書かれた所に置き換えを掛けて、中のグリフの数だけ進む @test(letters_are_joined_and_split)
    /// - 変える: run
    /// - 失敗: 変えうる run — 中の置き換えの途中で止まる
    ///
    /// 篩型で絞らない: 表はどのバイト列でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, Part, &mut Vec<Glyph>, usize) -> Option<Outcome>)]
    fn chained(&self, part: Part<'a>, run: &mut Vec<Glyph>, at: usize) -> Option<Outcome> {
        if part.word(0)? != 3 {
            return None;
        }
        let mut place = 2_usize;
        let mut sides = Vec::new();
        for _ in 0..3 {
            let side = part.list(place)?;
            place = side.len().checked_mul(2)?.checked_add(place)?.checked_add(2)?;
            sides.push(side);
        }
        let [before, input, after] = sides.as_slice() else { return None };
        let end = at.checked_add(input.len())?;
        for (index, offset) in before.iter().enumerate() {
            let Some(known) = at.checked_sub(index.checked_add(1)?).and_then(|at| run.get(at)) else { return Some(Outcome::Missed) };
            if part.at(usize::from(*offset))?.covers(known.glyph)? == Covered::Nowhere {
                return Some(Outcome::Missed);
            }
        }
        for (index, offset) in input.iter().chain(after).enumerate() {
            let Some(known) = run.get(at.checked_add(index)?) else { return Some(Outcome::Missed) };
            if part.at(usize::from(*offset))?.covers(known.glyph)? == Covered::Nowhere {
                return Some(Outcome::Missed);
            }
        }
        let length = run.len();
        for index in 0..usize::from(part.word(place)?) {
            let record = part.at(index.checked_mul(4)?.checked_add(place)?.checked_add(2)?)?;
            self.apply(record.word(2)?, run, at.checked_add(usize::from(record.word(0)?))?, true)?;
        }
        Some(Outcome::Passed(end.checked_add(run.len())?.checked_sub(length)?.checked_sub(at)?))
    }
}

/// 置き換えの種類 `kind` の部分の表 `part` を、並び `run` の `at` 番目のグリフに掛ける。
///
/// # 契約
/// - 拒む: 読めない表か、一つ (1)・複数 (2)・合字 (4) の他の種類なら `None`
/// - 後: 当たれば、一つは別のグリフに、複数は同じ文字からのグリフの並びに、合字は続くグリフを合わせた一つに替える @test(letters_are_joined_and_split)
/// - 変える: run
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 表はどのバイト列でも (範囲を確かめる)
#[flux_rs::spec(fn(u16, Part, &mut Vec<Glyph>, usize) -> Option<Outcome>)]
fn substituted(kind: u16, part: Part<'_>, run: &mut Vec<Glyph>, at: usize) -> Option<Outcome> {
    let Some(first) = run.get(at).copied() else { return Some(Outcome::Missed) };
    let Covered::At(index) = part.follow(2)?.covers(first.glyph)? else { return Some(Outcome::Missed) };
    match (kind, part.word(0)?) {
        (1, 1) => run.get_mut(at)?.glyph = first.glyph.wrapping_add(part.word(4)?),
        (1, 2) => run.get_mut(at)?.glyph = part.nth(6, index)?,
        (2, 1) => {
            let glyphs = part.at(usize::from(part.nth(6, index)?))?.list(0)?;
            let count = glyphs.len();
            let made = glyphs.into_iter().enumerate().map(|(index, glyph)| Glyph { glyph, points: if index == 0 { first.points } else { 0 } });
            run.splice(at..at.checked_add(1)?, made);
            return Some(Outcome::Passed(count));
        }
        (4, 1) => {
            let set = part.at(usize::from(part.nth(6, index)?))?;
            for offset in set.list(0)? {
                let ligature = set.at(usize::from(offset))?;
                let rest = usize::from(ligature.word(2)?).checked_sub(1)?;
                let (start, end) = (at.checked_add(1)?, at.checked_add(1)?.checked_add(rest)?);
                let Some(joined) = run.get(start..end) else { continue };
                let mut points = first.points;
                let mut same = true;
                for (index, known) in joined.iter().enumerate() {
                    same = same && ligature.nth(4, index)? == known.glyph;
                    points = points.checked_add(known.points)?;
                }
                if same {
                    run.splice(at..end, [Glyph { glyph: ligature.word(0)?, points }]);
                    return Some(Outcome::Passed(1));
                }
            }
            return Some(Outcome::Missed);
        }
        _ => return None,
    }
    Some(Outcome::Passed(1))
}

/// 一つの文字ずつのグリフの並び `glyphs` を、GSUB の表 `table` で組み替えた並び。
///
/// # 契約
/// - 拒む: 読めない表か、知らない種類の置き換えなら `None`
/// - 後: 特徴の順、置き換えの番号の順に、初めのグリフから掛けた並び。元の文字の数の和は変わらない @test(letters_are_joined_and_split) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表はどのバイト列でも (範囲を確かめる)
#[flux_rs::spec(fn(&[u8], &[u16]) -> Option<Vec<Glyph>>)]
pub(in crate::win::dwrite) fn shaped(table: &[u8], glyphs: &[u16]) -> Option<Vec<Glyph>> {
    let lookups = Lookups::read(Part(table))?;
    let mut run: Vec<Glyph> = glyphs.iter().map(|glyph| Glyph { glyph: *glyph, points: 1 }).collect();
    for lookup in lookups.stages.iter().flatten() {
        let mut at = 0_usize;
        while at < run.len() {
            let passed = match lookups.apply(*lookup, &mut run, at, false)? {
                Outcome::Passed(count) => count.max(1),
                Outcome::Missed => 1,
            };
            at = at.checked_add(passed)?;
        }
    }
    Some(run)
}

/// GDEF の表 `table` で、グリフ `glyph` が結合する記号の組か。
///
/// # 契約
/// - 拒む: 読めない表なら `None`
/// - 後: グリフの組 (GlyphClassDef) が 3 なら真。組の表が無いか、どの組にも無いグリフは偽 @test(marks_are_read_from_their_table) @test(sake::guests dwcluster::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表もグリフもどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&[u8], u16) -> Option<bool>)]
pub(in crate::win::dwrite) fn is_mark(table: &[u8], glyph: u16) -> Option<bool> {
    const MARK: u16 = 3;
    if Part(table).word(4)? == 0 {
        return Some(false);
    }
    let classes = Part(table).follow(4)?;
    if classes.word(0)? == 1 {
        let Some(index) = glyph.checked_sub(classes.word(2)?) else { return Some(false) };
        return Some(index < classes.word(4)? && classes.nth(6, usize::from(index))? == MARK);
    }
    for range in 0..usize::from(classes.word(2)?) {
        let part = classes.at(range.checked_mul(6)?.checked_add(4)?)?;
        if (part.word(0)?..=part.word(2)?).contains(&glyph) {
            return Some(part.word(4)? == MARK);
        }
    }
    Some(false)
}
