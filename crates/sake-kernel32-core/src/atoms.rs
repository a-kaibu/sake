//! アトムの表 (kernel32 の `AddAtom` の類と `GlobalAddAtom` の類)。名前と番号と参照の数だけを持つ。

#[cfg(kani)]
mod proofs;

use sake_save::Save;

/// 最初の名前のアトム (MAXINTATOM)。
pub const FIRST_STRING_ATOM: u16 = 0xC000;

/// 名前の最も長い単位の数。
pub const NAME_MAX: usize = 255;

/// 名前のアトムの表の一つの項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Entry {
    /// 最初に足したときの綴り。
    #[save(1)]
    name: Vec<u16>,
    /// 参照の数 (1 以上)。
    #[save(2)]
    refs: u32,
}

/// 名前のアトムの表。番号 `FIRST_STRING_ATOM + i` が `entries[i]`。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Atoms {
    #[save(1)]
    entries: Vec<Option<Entry>>,
    /// 消した番号の位置 (最後が次に使い直す位置)。
    #[save(2)]
    free: Vec<usize>,
}

/// アトムの名前の引数の読み方。
#[derive(Debug, PartialEq, Eq)]
pub enum Named {
    /// MAKEINTATOM(0) (NULL)。
    Null,
    /// 整数のアトム (1 から 0xBFFF)。
    Integer(u16),
    /// 整数のアトムにならない数 (MAKEINTATOM の 0xC000 以上)。
    Reserved,
    /// "#10 進" の、整数のアトムにならない数 (0 と 0xC000 以上)。
    ReservedText,
    /// 名前 (1 から 255 単位)。
    Text(Vec<u16>),
    /// 空の名前。
    Empty,
    /// 255 文字を超える名前。
    Long,
}

impl Atoms {
    /// 名前 `name` のアトム (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 大文字と小文字を区別せずに同じ名前の生きているアトム @test(the_atoms_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    pub fn find(&self, name: &[u16]) -> Option<u16> {
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(entry) = entry
                && same_name(&entry.name, name)
            {
                return atom_of(index);
            }
        }
        None
    }

    /// 名前 `name` を足す。あれば参照の数を増やす。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きるか参照の数があふれれば `None`
    /// - 後: 同じ名前があればその参照の数を 1 増やし、無ければ最後に消した番号 (無ければ次の番号) に参照の数 1 で置き、その番号を返す @test(the_atoms_scenario_translated_matches_windows) @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u16]) -> Option<u16>)]
    pub fn add(&mut self, name: &[u16]) -> Option<u16> {
        if let Some(atom) = self.find(name) {
            let entry = self.entry_mut(atom)?;
            entry.refs = entry.refs.checked_add(1)?;
            return Some(atom);
        }
        let entry = Entry { name: name.to_vec(), refs: 1 };
        if let Some(&index) = self.free.last() {
            let atom = atom_of(index)?;
            *self.entries.get_mut(index)? = Some(entry);
            self.free.pop();
            return Some(atom);
        }
        let atom = atom_of(self.entries.len())?;
        self.entries.push(Some(entry));
        Some(atom)
    }

    /// 番号 `atom` の参照の数を減らし、0 になれば消す。
    ///
    /// # 契約
    /// - 拒む: 生きている名前のアトムでなければ `false`
    /// - 後: 参照の数を 1 減らし、0 なら消してその位置を使い直す番号の最後に積み、`true` @test(the_atoms_scenario_translated_matches_windows) @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u16) -> bool)]
    pub fn delete(&mut self, atom: u16) -> bool {
        let Some(index) = index_of(atom) else { return false };
        let refs = match self.entries.get(index) {
            Some(Some(entry)) => entry.refs,
            Some(None) | None => return false,
        };
        let left = refs.saturating_sub(1);
        if left > 0 {
            if let Some(entry) = self.entry_mut(atom) {
                entry.refs = left;
            }
            return true;
        }
        if let Some(slot) = self.entries.get_mut(index) {
            *slot = None;
        }
        self.free.push(index);
        true
    }

    /// 番号 `atom` の名前 (最初に足した綴り)。
    ///
    /// # 契約
    /// - 拒む: 生きている名前のアトムでなければ `None`
    /// - 後: その名前 @test(the_atoms_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub fn name(&self, atom: u16) -> Option<&[u16]> {
        let entry = self.entries.get(index_of(atom)?)?.as_ref()?;
        Some(&entry.name)
    }

    /// その項目。
    #[flux_rs::spec(fn(&mut Self, u16) -> Option<&mut Entry>)]
    fn entry_mut(&mut self, atom: u16) -> Option<&mut Entry> {
        self.entries.get_mut(index_of(atom)?)?.as_mut()
    }
}

/// 位置 `index` の番号。
fn atom_of(index: usize) -> Option<u16> {
    FIRST_STRING_ATOM.checked_add(u16::try_from(index).ok()?)
}

/// 番号 `atom` の位置。
fn index_of(atom: u16) -> Option<usize> {
    atom.checked_sub(FIRST_STRING_ATOM).map(usize::from)
}

/// アトムの名前を比べるときの単位。
///
/// # 契約
/// - 後: `a` から `z` は大文字、他はそのまま @kani(atom_names) @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、どの値もとる
const fn folded(unit: u16) -> u16 {
    match unit {
        0x61..=0x7A => unit ^ 0x20,
        _ => unit,
    }
}

/// 名前 `a` と `b` が、ASCII の大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: 長さと、ASCII の小文字を大文字にした単位が同じなら真 @kani(atom_names) @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
fn same_name(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(one, other)| folded(*one) == folded(*other))
}

/// "#10 進" の名前 `text` の数。
///
/// # 契約
/// - 拒む: "#" と一つ以上の数字だけでなければ `None`
/// - 後: 数字を左から読んだ値 (32 ビットを超えた桁は捨てる) @kani(atom_numbers) @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (読むだけ)
fn number_of(text: &[u16]) -> Option<u32> {
    let (hash, digits) = text.split_first()?;
    if *hash != u16::from(b'#') || digits.is_empty() {
        return None;
    }
    let mut value = 0u32;
    for digit in digits {
        let digit = digit.checked_sub(u16::from(b'0')).filter(|digit| *digit < 10)?;
        value = value.wrapping_mul(10).wrapping_add(u32::from(digit));
    }
    Some(value)
}

/// 読んだ名前を整数のアトムか名前に分ける。
///
/// # 契約
/// - 後: 空は `Empty`、255 単位を超えれば `Long`。"#10 進" は 1 から 0xBFFF なら `Integer`、他は `ReservedText`。残りは `Text` @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (分けるだけ)
#[must_use]
pub fn classify(text: Vec<u16>) -> Named {
    if text.is_empty() {
        return Named::Empty;
    }
    if text.len() > NAME_MAX {
        return Named::Long;
    }
    let Some(value) = number_of(&text) else { return Named::Text(text) };
    match u16::try_from(value) {
        Ok(atom) if (1..FIRST_STRING_ATOM).contains(&atom) => Named::Integer(atom),
        Ok(_) | Err(_) => Named::ReservedText,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Atoms, FIRST_STRING_ATOM, Named, classify};

    proptest! {
        /// "#10 進" は 1 から 0xBFFF なら整数のアトム、他の数はアトムにならない。数字でない字を混ぜれば、255 単位までは名前。
        #[test]
        fn names_are_read_by_their_shape(number in prop_oneof![0u32..0x1_0010, any::<u32>()], text in "[a-z#]{0,300}") {
            let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
            let expected = u16::try_from(number).ok().filter(|atom| (1..FIRST_STRING_ATOM).contains(atom)).map_or(Named::ReservedText, Named::Integer);
            prop_assert_eq!(classify(units(&format!("#{number}"))), expected);
            let expected = match text.len() {
                0 => Named::Empty,
                1..=255 => Named::Text(units(&text)),
                _ => Named::Long,
            };
            prop_assert_eq!(classify(units(&text)), expected);
        }

        /// 消した番号は、後に消したものから先に使い直す (Windows 実機: guest/atoms.c の reuse)。足すたびの番号は
        /// 生きている番号と重ならず、全て 0xC000 以上。
        #[test]
        fn freed_numbers_come_back_last_in_first_out(count in 1usize..12, deleted in proptest::collection::vec(any::<prop::sample::Index>(), 0..12)) {
            let mut atoms = Atoms::default();
            let mut live = Vec::new();
            for number in 0..count {
                let atom = atoms.add(&format!("Name{number}").encode_utf16().collect::<Vec<u16>>());
                prop_assert!(atom.is_some_and(|atom| atom >= FIRST_STRING_ATOM && !live.contains(&atom)));
                live.extend(atom);
            }
            let mut freed = Vec::new();
            for index in deleted {
                if live.is_empty() {
                    break;
                }
                let atom = live.remove(index.index(live.len()));
                prop_assert!(atoms.delete(atom));
                prop_assert!(!atoms.delete(atom));
                freed.push(atom);
            }
            for (number, expected) in freed.iter().rev().enumerate() {
                prop_assert_eq!(atoms.add(&format!("Fresh{number}").encode_utf16().collect::<Vec<u16>>()), Some(*expected));
            }
        }
    }
}
