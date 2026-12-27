//! 定数の表を名前の道筋で引く。

use sake_num::{Absent, OrAbsent};

use super::{Table, name};

/// 名前の道筋の一歩。
enum Step<'a> {
    Field(&'a [u8]),
    Item(u32),
}

/// 道筋の初めの名前と、残り。
fn ident(path: &[u8]) -> (&[u8], &[u8]) {
    path.iter().position(|&byte| byte == b'.' || byte == b'[').and_then(|end| path.split_at_checked(end)).absent(Absent::NotFound, (path, &[]))
}

/// 測っていない書き方の名前 (`[` の前と中の他の空白)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

const fn trimmed_end(mut text: &[u8]) -> &[u8] {
    while let Some((b' ', rest)) = text.split_last() {
        text = rest;
    }
    text
}

const fn trimmed(mut text: &[u8]) -> &[u8] {
    while let Some((b' ', rest)) = text.split_first() {
        text = rest;
    }
    trimmed_end(text)
}

/// `[` と `]` の間の番号。前後の空白は読み飛ばし、32 ビットで回る。数字でなければ `None`。
///
/// # 契約
/// - 後: 10 進の数字の列の値 (32 ビットで回る) @test(numbers_wrap)
#[must_use]
pub fn number(text: &[u8]) -> Option<u32> {
    let digits = trimmed(text);
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0u32, |sum, &digit| digit.is_ascii_digit().then(|| sum.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0')))))
}

/// `.名前` か `[番号]` の一歩と、残り。
fn step(path: &[u8]) -> Option<(Step<'_>, &[u8])> {
    match path.split_first()? {
        (b'.', rest) => {
            let (field, rest) = ident(rest);
            (!field.is_empty()).then_some((Step::Field(field), rest))
        }
        (b'[', rest) => {
            let end = rest.iter().position(|&byte| byte == b']')?;
            let (inside, rest) = rest.split_at_checked(end)?;
            Some((Step::Item(number(inside)?), rest.split_first()?.1))
        }
        _ => None,
    }
}

/// 名前の中の空白を、測った所 (`[` の前と中) でだけ読み飛ばす。
fn spaced(name: &[u8], next: &[u8]) -> Result<bool, Unmeasured> {
    let kept = trimmed(name);
    if kept.len() != name.len() && (trimmed_end(name).len() != kept.len() || next.first() != Some(&b'[')) {
        return Err(Unmeasured);
    }
    Ok(kept.len() != name.len())
}

impl Table {
    /// `parent` (`None` は表) の `number` 番目の定数。表の定数か構造体の欄。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(sorted_names_are_found)
    #[must_use]
    pub fn child(&self, parent: Option<usize>, number: u32) -> Option<usize> {
        let list = match parent {
            None => &self.top,
            Some(at) => &self.constants.get(at)?.fields,
        };
        list.get(usize::try_from(number).ok()?).copied()
    }

    /// `at` の `number` 番目の要素。配列でない定数の 0 番目はそれ自身。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(sorted_names_are_found)
    #[must_use]
    pub fn item(&self, at: usize, number: u32) -> Option<usize> {
        let constant = self.constants.get(at)?;
        if constant.items.is_empty() {
            return (number == 0).then_some(at);
        }
        constant.items.get(usize::try_from(number).ok()?).copied()
    }

    fn named<'a>(&self, data: &'a [u8], at: usize) -> &'a [u8] {
        self.constants.get(at).and_then(|constant| name(data, constant.name)).absent(Absent::NotFound, &[])
    }

    /// 表の定数を名前の二分探索で引く。名前の順でない表では、在る名前も見つからないことがある。
    fn searched(&self, data: &[u8], wanted: &[u8]) -> Option<usize> {
        let (mut low, mut high) = (0, self.top.len());
        while low < high {
            let middle = low.midpoint(high);
            let at = *self.top.get(middle)?;
            match wanted.cmp(self.named(data, at)) {
                core::cmp::Ordering::Less => high = middle,
                core::cmp::Ordering::Equal => return Some(at),
                core::cmp::Ordering::Greater => low = middle.checked_add(1)?,
            }
        }
        None
    }

    fn field(&self, data: &[u8], at: usize, wanted: &[u8]) -> Option<usize> {
        self.constants.get(at)?.fields.iter().copied().find(|&field| self.named(data, field) == wanted)
    }

    /// `parent` (`None` は表) から、名前の道筋 `path` (`a.b[1].c` の形) の定数を引く。
    ///
    /// # 契約
    /// - 拒む: `[` の前と中の他に空白があれば [`Unmeasured`]
    /// - 後: 道筋の通りに無ければ `None` @test(sorted_names_are_found) @test(spaces_before_brackets_are_skipped)
    pub fn find(&self, data: &[u8], parent: Option<usize>, path: &[u8]) -> Result<Option<usize>, Unmeasured> {
        let (mut at, mut rest) = match parent {
            Some(at) if path.first() == Some(&b'[') => (at, path),
            parent @ (Some(_) | None) => {
                let (first, rest) = ident(path);
                spaced(first, rest)?;
                let first = trimmed_end(first);
                let found = match parent {
                    Some(at) => self.field(data, at, first),
                    None => self.searched(data, first),
                };
                match found {
                    Some(at) => (at, rest),
                    None => return Ok(None),
                }
            }
        };
        while !rest.is_empty() {
            let Some((next, after)) = step(rest) else { return Ok(None) };
            let found = match next {
                Step::Field(wanted) => {
                    spaced(wanted, after)?;
                    self.field(data, at, trimmed_end(wanted))
                }
                Step::Item(number) => self.item(at, number),
            };
            match found {
                Some(found) => at = found,
                None => return Ok(None),
            }
            rest = after;
        }
        Ok(Some(at))
    }
}
