//! 反映の答える構造体の並び。番地の欄は番地の幅で、番地の幅の境界に置く。

use sake_num::host_len;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

/// 構造体の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    /// 32 ビットの値。
    Value(u32),
    /// 番地 (NULL は 0)。
    Address(u32),
}

/// 欄と、構造体の先頭からの位置。x64 の番地の欄は 8 バイトの境界に置き、空いた所は詰め物。
fn placed(fields: &[Field], word: Word) -> impl Iterator<Item = (u32, Field)> + '_ {
    let mut next = 0u32;
    fields.iter().map(move |&field| {
        let size = match field {
            Field::Value(_) => 4,
            Field::Address(_) => word.size(),
        };
        let at = next.next_multiple_of(size);
        next = at.wrapping_add(size);
        (at, field)
    })
}

/// x64 の構造体のバイト列。詰め物 (末尾の 8 バイトの境界までを含む) は 0。
fn wide_bytes(fields: &[Field]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (at, field) in placed(fields, Word::Wide) {
        bytes.resize(host_len(at), 0);
        match field {
            Field::Value(value) => bytes.extend(value.to_le_bytes()),
            Field::Address(value) => bytes.extend(u64::from(value).to_le_bytes()),
        }
    }
    bytes.resize(bytes.len().next_multiple_of(8), 0);
    bytes
}

/// 構造体 `fields` を `out` へ書いて S_OK を返す。x64 の実機は詰め物を 0 にして構造体をまるごと写す。
///
/// # Errors
/// 書けない。
pub(crate) fn answer(guest: &mut Guest<'_>, out: Va, word: Word, fields: &[Field]) -> Result<Answer, Halt> {
    if word == Word::Narrow {
        let words: Vec<u32> = fields.iter().map(|&(Field::Value(value) | Field::Address(value))| value).collect();
        return guest.answer_words(out, &words);
    }
    guest.write(out, &wide_bytes(fields))?;
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::{any, prop_assert, proptest};
    use sake_winapi::word::Word;

    use super::{Field, placed};

    proptest! {
        #[test]
        fn fields_are_aligned_and_do_not_overlap(kinds in proptest::collection::vec(any::<bool>(), 0..40)) {
            let fields: Vec<Field> = kinds.iter().map(|&address| if address { Field::Address(0) } else { Field::Value(0) }).collect();
            let mut end = 0;
            for (at, field) in placed(&fields, Word::Wide) {
                let size = if matches!(field, Field::Address(_)) { 8 } else { 4 };
                prop_assert!(at >= end && at.is_multiple_of(size) && at.wrapping_sub(end) < size);
                end = at.wrapping_add(size);
            }
        }
    }
}
