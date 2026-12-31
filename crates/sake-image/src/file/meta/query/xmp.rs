//! XMP の塊の中の名前の探し方。

use super::*;
use super::super::namespace;
use super::path::bare;

impl Meta {
    /// 番目 `at` の XMP の塊の中の、番目 `index` の入れ子の塊。
    pub(super) fn nested(&self, at: usize, index: u32) -> Option<&Rc<Block>> {
        let Entry::Block(root) = self.entries.get(at)? else { return None };
        root.inside().into_iter().nth(usize::try_from(index).ok()?)
    }

    /// XMP の塊 `block` (所は `place`) の中の、区切りの指すもの。
    pub(super) fn xmp_item(&self, place: Place, block: &Block, step: &Step<'_>, opened: &BTreeSet<Place>, answer: &mut Answer) -> Result<Found, Miss> {
        let value = xmp::value(block, step)?;
        let (at, own) = match place {
            Place::Entry(at) => (at, 0),
            Place::Nested(at, index) => (at, index.saturating_add(1)),
            Place::Whole | Place::Xmp(_) | Place::Directory(..) | Place::Item(..) => return Ok(Found::Value(value.clone())),
        };
        // 値を初めて開くと、最後のエラーが 0 になる。
        let index = block.items.iter().position(|item| std::ptr::eq(&raw const item.value, value)).and_then(|index| u32::try_from(index).ok()).ok_or(Miss::Unmeasured)?;
        let item = Place::Item(at, own, index);
        if !opened.contains(&item) && !answer.opened.contains(&item) {
            answer.opened.push(item);
            answer.cleared = true;
        }
        let Value::Block(inner) = value else { return Ok(Found::Value(value.clone())) };
        let Some(Entry::Block(root)) = self.entries.get(at) else { return Err(Miss::Unmeasured) };
        let index = root.inside().into_iter().position(|other| Rc::ptr_eq(other, inner)).and_then(|index| u32::try_from(index).ok());
        index.map(|index| Found::Block(Place::Nested(at, index))).ok_or(Miss::Unmeasured)
    }
}

impl Block {
    /// この塊の中の入れ子の塊の全て (深さ優先の順)。
    fn inside(&self) -> Vec<&Rc<Block>> {
        let mut found = Vec::new();
        for item in &self.items {
            if let Value::Block(inner) = &item.value {
                found.push(inner);
                found.extend(inner.inside());
            }
        }
        found
    }
}


/// XMP の塊とその中の塊の種類か。
///
/// # 契約
/// - 後: `xmp`・構造・並びなら真 @test(sake_image::file::meta::tests::xmp::names_in_xmp_are_read_as_windows)
pub(super) const fn of_xmp(kind: Kind) -> bool {
    matches!(kind, Kind::Xmp | Kind::XmpStruct | Kind::XmpSeq | Kind::XmpBag | Kind::XmpAlt)
}

/// XMP の塊 `block` の中の、区切り `step` の指す値。
///
/// # 契約
/// - 拒む: 番目の付いた区切りは `Argument`。無い名前は `Absent`、並びに名前を尋ねれば `Argument`。測っていない尋ね方は `Unmeasured` @test(sake_image::file::meta::tests::xmp::names_in_xmp_are_read_as_windows)
/// - 後: 初めに当たる値 @test(sake_image::file::meta::tests::xmp::names_in_xmp_are_read_as_windows)
pub(super) fn value<'b>(block: &'b Block, step: &Step<'_>) -> Result<&'b Value, Miss> {
    if step.index.is_some() {
        // 塊の名前に番目を付けると、値の無いのと同じ答え (guest/wicnames.golden)。
        return Err(if matches!(&step.word, Word::Wide(word) if handler(word).is_ok()) { Miss::Absent } else { Miss::Argument });
    }
    if matches!(block.kind, Kind::Xmp | Kind::XmpStruct) { property(block, step) } else { member(block, step) }
}

/// 並びの項目: 番目か、空の名前 (初めの項目)。Alt は言語の名前でも指せる。
fn member<'b>(block: &'b Block, step: &Step<'_>) -> Result<&'b Value, Miss> {
    let item = match &step.word {
        Word::Nothing => Some(block.items.first().ok_or(Miss::Unmeasured)?),
        Word::Number(Some(at)) => block.items.get(usize::from(*at)),
        Word::Number(None) | Word::Guid(_) => return Err(Miss::Unmeasured),
        Word::Wide(language) if block.kind == Kind::XmpAlt => {
            if step.tail.is_some() {
                return Err(Miss::Unmeasured);
            }
            block.items.iter().find(|item| matches!(&item.name, Name::Word(word) if word.encode_utf16().eq(language.iter().copied())))
        }
        Word::Ansi(_) if block.kind == Kind::XmpAlt => return Err(Miss::Unmeasured),
        Word::Wide(_) | Word::Ansi(_) => return Err(Miss::Argument),
    };
    item.map(|item| &item.value).ok_or(Miss::Absent)
}

/// 構造の値: `接頭辞:名前` か名前だけ、または `{wstr=名前空間}:名前`。
fn property<'b>(block: &'b Block, step: &Step<'_>) -> Result<&'b Value, Miss> {
    // 値の無い XMP は、どう書いた言葉にも値が無いと答える (guest/wicnames.golden)。
    let unasked = if block.items.is_empty() { Miss::Absent } else { Miss::Unmeasured };
    let word = match &step.word {
        Word::Wide(word) => word,
        Word::Ansi(word) if word.contains(&COLON) => return Err(Miss::Absent),
        Word::Ansi(_) | Word::Guid(_) => return Err(unasked),
        Word::Nothing | Word::Number(_) => return Err(Miss::Argument),
    };
    let (schema, local) = match (step.braced, step.tail) {
        (true, Some(tail)) => {
            let after = tail.split_first().filter(|(first, _)| **first == COLON).ok_or(Miss::Unmeasured)?.1;
            let (local, rest) = bare(after)?;
            if !rest.is_empty() {
                return Err(Miss::Unmeasured);
            }
            (Some(word.as_slice()), local)
        }
        (true, None) => return Err(if word.contains(&COLON) { Miss::Absent } else { unasked }),
        (false, Some(_)) => return Err(Miss::Unmeasured),
        (false, None) => match word.iter().rposition(|&unit| unit == COLON) {
            Some(at) => {
                let (schema, local) = word.split_at_checked(at).ok_or(Miss::Unmeasured)?;
                let local = local.get(1..).ok_or(Miss::Unmeasured)?;
                (Some(schema).filter(|schema| !schema.is_empty()), local.to_vec())
            }
            None => (None, word.clone()),
        },
    };
    if local.is_empty() {
        return Err(Miss::Argument);
    }
    let found = block.items.iter().find(|item| match &item.name {
        Name::Property(property) => property.local.encode_utf16().eq(local.iter().copied()) && schema.is_none_or(|schema| names(&property.uri, schema)),
        Name::Word(_) | Name::Text(_) | Name::Number(_) | Name::Index(_) | Name::Nothing => false,
    });
    match found {
        Some(item) => Ok(&item.value),
        None => Err(Miss::Absent),
    }
}

/// `schema` が名前空間 `uri` を指すか: 決まった接頭辞 (大文字と小文字は区別しない) か名前空間そのもの。
fn names(uri: &str, schema: &[u16]) -> bool {
    namespace::prefix(uri).is_some_and(|prefix| same(prefix, schema)) || uri.encode_utf16().eq(schema.iter().copied())
}

/// `:`。
const COLON: u16 = 0x3a;
