//! 問い合わせの道の一段を読む。

use super::*;

/// `path` の初めの区切り。
///
/// # 契約
/// - 拒む: 書き方の誤り @test(names_are_read_as_windows)
/// - 後: 区切りと、数を十進として読んだか (誤りでも) @test(names_are_read_as_windows)
pub(super) fn step(path: &[u16], whole: bool) -> (Result<Step<'_>, Miss>, bool) {
    let mut cleared = false;
    (step_of(path, whole, &mut cleared), cleared)
}

/// [`step`] の中身。十進の数を読めば `cleared` を真にする。
///
/// # 契約
/// - 拒む: 書き方の誤り。名前が二つある区切りは `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 区切り @test(names_are_read_as_windows)
/// - 失敗: 変えうる cleared — 誤りより前の数を読んだ
#[flux_rs::spec(fn(&[u16], bool, &mut bool) -> Result<Step, Miss>)]
pub(super) fn step_of<'p>(path: &'p [u16], whole: bool, cleared: &mut bool) -> Result<Step<'p>, Miss> {
    let mut read = Step { index: None, star: false, word: Word::Nothing, junk: false, braced: false, tail: None, next: None };
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match unit {
            SLASH => {
                read.next = Some(rest);
                break;
            }
            OPEN if read.index.is_some() => return Err(Miss::Word),
            OPEN if rest.first() == Some(&STAR) => {
                if !whole {
                    return Err(Miss::Star);
                }
                let Some((&CLOSE, after)) = rest.split_first().and_then(|(_, rest)| rest.split_first()) else { return Err(Miss::Kind) };
                if read.star {
                    return Err(Miss::Unmeasured);
                }
                read.star = true;
                path = after;
            }
            OPEN => {
                let (index, after) = index(rest)?;
                read.index = Some(index);
                path = after;
            }
            LEFT => {
                let (typed, after) = typed(rest)?;
                path = after;
                let word = match typed {
                    Some((kind, value)) => {
                        let (word, decimal) = kind.word(&value);
                        *cleared |= decimal;
                        word?
                    }
                    None => Word::Nothing,
                };
                if word != Word::Nothing {
                    if read.word != Word::Nothing || read.junk {
                        return Err(Miss::Unmeasured);
                    }
                    read.word = word;
                    read.braced = true;
                }
            }
            _ if read.word == Word::Nothing => {
                let (word, after) = bare(path)?;
                read.word = Word::Wide(word);
                path = after;
            }
            _ => {
                read.tail = read.tail.or(Some(path));
                read.junk = true;
                path = if unit == ESCAPE { rest.split_first().ok_or(Miss::Word)?.1 } else { rest };
            }
        }
    }
    Ok(read)
}

/// `[` の後の番目。
///
/// # 契約
/// - 拒む: 数字だけでないか終わらなければ `Index`、16 ビットに収まらなければ `Far` @test(names_are_read_as_windows)
/// - 後: 番目と、`]` の後 @test(names_are_read_as_windows)
pub(super) fn index(path: &[u16]) -> Result<(u16, &[u16]), Miss> {
    let mut value = None;
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match (unit, value) {
            (0x30..=0x39, _) => value = Some(value.absent(Absent::Unset, 0_u32).saturating_mul(10).saturating_add(u32::from(unit.wrapping_sub(0x30)))),
            (CLOSE, Some(value)) => return u16::try_from(value).map(|value| (value, rest)).map_err(|_| Miss::Far),
            _ => return Err(Miss::Index),
        }
        path = rest;
    }
    Err(Miss::Index)
}

/// 言葉。
///
/// # 契約
/// - 拒む: `\` で終われば `Word` @test(names_are_read_as_windows)
/// - 後: 次の `/` か `[` か `{` までの言葉と、その後 @test(names_are_read_as_windows)
pub(super) fn bare(path: &[u16]) -> Result<(Vec<u16>, &[u16]), Miss> {
    let mut word = Vec::new();
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match unit {
            SLASH | OPEN | LEFT => break,
            ESCAPE => {
                let (&unit, rest) = rest.split_first().ok_or(Miss::Word)?;
                word.push(unit);
                path = rest;
            }
            _ => {
                word.push(unit);
                path = rest;
            }
        }
    }
    Ok((word, path))
}

/// `{型=値}` の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typed {
    /// str。
    Ansi,
    /// wstr。
    Wide,
    /// guid。
    Guid,
    /// 数。
    Number(Numeric),
}

impl Typed {
    /// 型の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は `Kind` @test(names_are_read_as_windows)
    /// - 後: 大文字と小文字を区別しない型 @test(names_are_read_as_windows)
    pub(super) fn named(name: &[u16]) -> Result<Typed, Miss> {
        if same("str", name) {
            Ok(Typed::Ansi)
        } else if same("wstr", name) {
            Ok(Typed::Wide)
        } else if same("guid", name) {
            Ok(Typed::Guid)
        } else {
            Numeric::named(|known| same(known, name)).map(Typed::Number).ok_or(Miss::Kind)
        }
    }

    /// 値 `value` の名前。
    ///
    /// # 契約
    /// - 拒む: 読めない GUID は `Argument`、読めない数はその訳 @test(names_are_read_as_windows)
    /// - 後: 名前と、十進として読んだか (読めなくても) @test(names_are_read_as_windows)
    pub(super) fn word(self, value: &[u16]) -> (Result<Word, Miss>, bool) {
        match self {
            Typed::Ansi => (Ok(Word::Ansi(value.to_vec())), false),
            Typed::Wide => (Ok(Word::Wide(value.to_vec())), false),
            Typed::Guid => (guid(value).map(Word::Guid).ok_or(Miss::Argument), false),
            Typed::Number(kind) => {
                let (key, decimal) = number::key(kind, value);
                (key.map(Word::Number), decimal)
            }
        }
    }
}

/// `{` の後の型と値。
///
/// # 契約
/// - 拒む: 知らない型か `=` が無ければ `Kind`、値が終わらなければ `Word` @test(names_are_read_as_windows)
/// - 後: 型と値と、`}` の後。`{}` は `None` @test(names_are_read_as_windows)
pub(super) fn typed(path: &[u16]) -> Result<(Option<(Typed, Vec<u16>)>, &[u16]), Miss> {
    if let Some((&RIGHT, rest)) = path.split_first() {
        return Ok((None, rest));
    }
    let mut name = Vec::new();
    let mut path = path;
    loop {
        let (&unit, rest) = path.split_first().ok_or(Miss::Kind)?;
        path = rest;
        if unit == EQUAL {
            break;
        }
        name.push(unit);
    }
    let kind = Typed::named(&name)?;
    let mut value = Vec::new();
    loop {
        let (&unit, rest) = path.split_first().ok_or(Miss::Word)?;
        path = rest;
        match unit {
            RIGHT => return Ok((Some((kind, value)), path)),
            ESCAPE => {
                let (&unit, rest) = path.split_first().ok_or(Miss::Word)?;
                value.push(unit);
                path = rest;
            }
            _ => value.push(unit),
        }
    }
}

/// `568D8936-C0A9-4923-905D-DF2B38238FBC` の形の GUID を、メモリの並びにする。
///
/// # 契約
/// - 拒む: 桁の数か区切りが違えば `None` @test(names_are_read_as_windows)
/// - 後: 初めの三つの数は小さい桁から並ぶ 16 バイト @test(names_are_read_as_windows)
pub(super) fn guid(text: &[u16]) -> Option<[u8; 16]> {
    if text.len() != 36 {
        return None;
    }
    let mut digits = Vec::new();
    for (at, &unit) in text.iter().enumerate() {
        if matches!(at, 8 | 13 | 18 | 23) {
            if unit != 0x2d {
                return None;
            }
        } else {
            digits.push(super::number::digit(unit, 16)?);
        }
    }
    let mut bytes = Vec::new();
    for pair in digits.as_chunks::<2>().0 {
        let [high, low] = *pair;
        bytes.push(high.wrapping_shl(4) | low);
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = <[u8; 16]>::try_from(bytes).ok()?;
    Some([d, c, b, a, f, e, h, g, i, j, k, l, m, n, o, p])
}
