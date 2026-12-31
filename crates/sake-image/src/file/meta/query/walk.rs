//! 道に沿って塊をたどる。

use super::*;

impl Meta {
    /// `place` の塊。
    ///
    /// # 契約
    /// - 拒む: 全体と、読めた塊でない所は `None` @test(names_are_read_as_windows)
    /// - 後: 塊 @test(names_are_read_as_windows)
    #[must_use]
    pub fn block(&self, place: Place) -> Option<&Rc<Block>> {
        let (at, inner) = match place {
            Place::Whole | Place::Item(..) => return None,
            Place::Entry(at) => (at, false),
            Place::Xmp(at) => (at, true),
            Place::Directory(at, nest) => return self.directory(at, nest),
            Place::Nested(at, index) => return self.nested(at, index),
        };
        let Entry::Block(block) = self.entries.get(at)? else { return None };
        if !inner {
            return Some(block);
        }
        block.items.iter().find_map(|item| if let Value::Block(inner) = &item.value { Some(inner) } else { None })
    }

    /// `place` から名前 `path` を探す。`opened` は、もう中を開いた塊。`ansi` は既定の ANSI のコードページへの、似た文字への置き換えもする変換 (測っていない文字は `None`)。
    ///
    /// # 契約
    /// - 前: `place` は全体か、読めた塊 @caller
    /// - 後: Windows の答え @test(names_are_read_as_windows)
    #[must_use]
    pub fn find(&self, place: Place, path: &[u16], opened: &BTreeSet<Place>, ansi: Ansi) -> Answer {
        let mut answer = Answer { result: Err(Miss::Slash), cleared: false, named: false, reached: None, opened: Vec::new() };
        answer.result = match path.split_first() {
            Some((&SLASH, path)) => self.found(place, path, (opened, ansi), &mut answer),
            _ => Err(self.unslashed(place, path)),
        };
        answer
    }

    /// [`Meta::find`] の中身。したことを `answer` に残す。
    ///
    /// # 契約
    /// - 拒む: 見つからなければその訳 @test(names_are_read_as_windows)
    /// - 後: 名前の指すもの @test(names_are_read_as_windows)
    /// - 失敗: 変えうる answer — 見つからない所までにしたこと
    #[flux_rs::spec(fn(&Self, Place, &[u16], (&BTreeSet<Place>, fn(&[u16]) -> Option<Vec<u8>>), &mut Answer) -> Result<Found, Miss>)]
    pub(super) fn found(&self, place: Place, path: &[u16], (opened, ansi): (&BTreeSet<Place>, Ansi), answer: &mut Answer) -> Result<Found, Miss> {
        let mut place = place;
        let mut path = path;
        loop {
            let (step, cleared) = step(path, place == Place::Whole);
            answer.cleared |= cleared;
            let step = step?;
            let block = if place == Place::Whole { None } else { self.block(place) };
            let found = match block {
                None if step.star => return self.starred(&step, (opened, ansi), answer),
                None => {
                    answer.named |= matches!(step.word, Word::Wide(_));
                    let (at, reached) = self.entry(&step, step.index.absent(Absent::Omitted, 0));
                    answer.reached = reached.or(answer.reached);
                    let at = at?;
                    if step.junk {
                        return Err(Miss::Word);
                    }
                    Found::Block(Place::Entry(at))
                }
                Some(block) => {
                    if step.index.is_none() {
                        opening(place, block, opened, answer)?;
                    }
                    answer.cleared |= step.converts(block.kind);
                    if xmp::of_xmp(block.kind) { self.xmp_item(place, block, &step, opened, answer)? } else { block.item(&step, place, ansi)? }
                }
            };
            match (found, step.next) {
                (found, None) => return Ok(found),
                (Found::Value(_), Some(_)) => return Err(Miss::Within),
                (Found::Block(inner), Some(next)) => {
                    place = inner;
                    path = next;
                }
            }
        }
    }

    /// 番目の代わりに `[*]` のある区切り `step` から探す: その種類の塊の一つずつに残りの名前を尋ね、初めに見つかったものを答える。
    ///
    /// # 契約
    /// - 拒む: 塊が無ければ `Absent`、どの塊からも見つからなければその訳 (塊ごとに違えば `Unmeasured`) @test(stars_ask_every_block)
    /// - 後: 名前の指すもの @test(stars_ask_every_block)
    /// - 失敗: 変えうる answer — 見つからない所までにしたこと
    #[flux_rs::spec(fn(&Self, &Step, (&BTreeSet<Place>, fn(&[u16]) -> Option<Vec<u8>>), &mut Answer) -> Result<Found, Miss>)]
    pub(super) fn starred(&self, step: &Step<'_>, (opened, ansi): (&BTreeSet<Place>, Ansi), answer: &mut Answer) -> Result<Found, Miss> {
        if step.junk {
            return Err(Miss::Word);
        }
        answer.named |= matches!(step.word, Word::Wide(_));
        let mut missed = None;
        for index in 0..=u16::MAX {
            let (at, reached) = self.entry(step, index);
            answer.reached = reached.or(answer.reached);
            let place = match at {
                Ok(at) => Place::Entry(at),
                Err(Miss::Absent) => break,
                Err(miss) => return Err(miss),
            };
            let result = match (step.next, self.block(place)) {
                (Some(next), _) => self.found(place, next, (opened, ansi), answer),
                (None, Some(block)) => opening(place, block, opened, answer).and(Err(if matches!(block.kind, Kind::Text | Kind::App0) { Miss::Absent } else { Miss::Argument })),
                (None, None) => Err(Miss::Absent),
            };
            let miss = match result {
                Ok(found) => return Ok(found),
                Err(miss) => miss,
            };
            if missed.is_some_and(|missed| missed != miss) {
                return Err(Miss::Unmeasured);
            }
            missed = Some(miss);
        }
        Err(missed.absent(Absent::Empty, Miss::Absent))
    }

    /// `/` で始まらない名前の答え。
    ///
    /// # 契約
    /// - 後: PNG と JPEG の全体に尋ねる `System.` で始まる名前 (写真の情報の決まった名前) は `Unmeasured`、ほかは `Slash` @test(names_are_read_as_windows) @test(policies_are_unmeasured)
    pub(super) fn unslashed(&self, place: Place, path: &[u16]) -> Miss {
        let policy = path.get(..7).is_some_and(|head| same("System.", head));
        if policy && place == Place::Whole && self.container != Container::Gif { Miss::Unmeasured } else { Miss::Slash }
    }

    /// 全体の並びから、区切りの塊を探す。
    ///
    /// # 契約
    /// - 拒む: 塊の名前でなければ `Word`、無ければ `Absent`。読めない塊に当たればその答え @test(names_are_read_as_windows)
    /// - 後: 塊の番目と、探したなら読んだ塊の数 @test(names_are_read_as_windows)
    pub(super) fn entry(&self, step: &Step<'_>, index: u16) -> (Result<usize, Miss>, Option<usize>) {
        let wanted = match &step.word {
            Word::Wide(word) => match handler(word) {
                Ok(kind) => kind,
                Err(miss) => return (Err(miss), None),
            },
            Word::Guid(guid) => Kind::ALL.into_iter().find(|kind| kind.guid() == *guid),
            Word::Nothing | Word::Ansi(_) | Word::Number(_) => return (Err(Miss::Word), None),
        };
        let mut left = index;
        for (at, entry) in self.entries.iter().enumerate() {
            let reached = Some(at.saturating_add(1));
            match entry {
                Entry::Broken(fault) => return (Err(Miss::Broken(*fault)), reached),
                Entry::Unmeasured => return (Err(Miss::Unmeasured), reached),
                Entry::Block(block) if Some(block.kind) == wanted => {
                    let Some(next) = left.checked_sub(1) else { return (Ok(at), reached) };
                    left = next;
                }
                Entry::Block(_) => {}
            }
        }
        (Err(Miss::Absent), Some(self.entries.len()))
    }
}

impl Meta {
    /// 番目 `at` の XMP の塊の中の、番目 `index` の入れ子の塊。
    fn nested(&self, at: usize, index: u32) -> Option<&Rc<Block>> {
        let Entry::Block(root) = self.entries.get(at)? else { return None };
        root.inside().into_iter().nth(usize::try_from(index).ok()?)
    }

    /// XMP の塊 `block` (所は `place`) の中の、区切りの指すもの。
    fn xmp_item(&self, place: Place, block: &Block, step: &Step<'_>, opened: &BTreeSet<Place>, answer: &mut Answer) -> Result<Found, Miss> {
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

    /// 区切りの指すもの。`place` はこの塊の所。
    ///
    /// # 契約
    /// - 拒む: 無い名前は、種類ごとに `Absent` か `Argument` @test(names_are_read_as_windows)
    /// - 後: iTXt の中の XMP か、値 @test(names_are_read_as_windows)
    pub(super) fn item(&self, step: &Step<'_>, place: Place, ansi: Ansi) -> Result<Found, Miss> {
        let inner = match &step.word {
            Word::Wide(word) => handler(word).ok(),
            Word::Guid(guid) => Some(Kind::ALL.into_iter().find(|kind| kind.guid() == *guid)),
            Word::Nothing | Word::Ansi(_) | Word::Number(_) => None,
        };
        if let Some(inner) = inner {
            if let Some(found) = self.directory_named(inner, place) {
                return Ok(found);
            }
            return match (self.kind, place) {
                (Kind::Itxt, Place::Entry(at)) if inner == Some(Kind::Xmp) && !step.junk => Ok(Found::Block(Place::Xmp(at))),
                (Kind::Itxt | Kind::Unknown, _) => Err(Miss::Argument),
                _ => Err(Miss::Absent),
            };
        }
        if step.index.is_some() {
            return Err(Miss::Argument);
        }
        if let Some(index) = self.unread {
            return Err(Miss::Unread(index));
        }
        let value = self.value(&step.word, ansi)?;
        match (value, place) {
            (Value::Block(inner), Place::Entry(at) | Place::Directory(at, _)) => Ok(Found::Block(inner.place(at))),
            _ => Ok(Found::Value(value.clone())),
        }
    }

    /// 名前 `word` の値。
    ///
    /// # 契約
    /// - 拒む: 無い名前は、種類ごとに `Absent` か `Argument`。tEXt の名前と比べる、ANSI への変換を測っていない名前は `Unmeasured` @test(names_are_read_as_windows)
    /// - 後: 値 @test(names_are_read_as_windows)
    pub(super) fn value(&self, word: &Word, ansi: Ansi) -> Result<&Value, Miss> {
        let text = match word {
            Word::Nothing => {
                if self.kind == Kind::Text {
                    return Err(Miss::Absent);
                }
                if self.kind == Kind::App0 {
                    return self.numbered(0);
                }
                // 縮小した絵の IFD の名前の無い値は、絵の中身。無いときの答えは測っていない。
                if self.kind == Kind::Thumb {
                    return self.items.iter().find(|item| item.name == Name::Nothing).map(|item| &item.value).ok_or(Miss::Unmeasured);
                }
                if self.kind.of_exif() {
                    return Err(Miss::Unmeasured);
                }
                return self.items.iter().find(|item| item.name == Name::Nothing).map(|item| &item.value).ok_or(Miss::Argument);
            }
            Word::Number(key) => {
                return match (self.kind, key) {
                    (Kind::Unknown, _) => Err(Miss::Argument),
                    (Kind::Text, _) | (_, None) => Err(Miss::Absent),
                    (Kind::Ifd | Kind::Exif | Kind::Gps | Kind::Thumb | Kind::Interop, Some(key)) => self.numbered(*key).map_err(|_| Miss::Absent),
                    (Kind::App0 | Kind::App1, Some(key)) => self.numbered(*key),
                    (_, Some(key)) => key.checked_sub(1).and_then(|at| self.items.get(usize::from(at))).map(|item| &item.value).ok_or(Miss::Argument),
                };
            }
            Word::Guid(_) => return Err(Miss::Absent),
            Word::Wide(text) | Word::Ansi(text) => text,
        };
        // Exif の塊の中の言葉の名前は測っていない。
        if self.kind.of_exif() {
            return Err(Miss::Unmeasured);
        }
        for item in &self.items {
            let found = match &item.name {
                Name::Word(name) => same(name, text),
                Name::Text(key) => ansi(text).ok_or(Miss::Unmeasured)? == *key,
                Name::Number(_) | Name::Property(_) | Name::Index(_) | Name::Nothing => false,
            };
            if found {
                return Ok(&item.value);
            }
        }
        Err(if matches!(self.kind, Kind::Text | Kind::App0) { Miss::Absent } else { Miss::Argument })
    }

    /// 番号 `key` の値。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `Argument` @test(names_are_read_as_windows)
    /// - 後: 値 @test(names_are_read_as_windows)
    pub(super) fn numbered(&self, key: u16) -> Result<&Value, Miss> {
        self.items.iter().find(|item| item.name == Name::Number(key)).map(|item| &item.value).ok_or(Miss::Argument)
    }
}

/// 一つの区切り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Step<'p> {
    /// 番目。
    pub(super) index: Option<u16>,
    /// 番目の代わりの `[*]` があるか。
    pub(super) star: bool,
    /// 名前。
    pub(super) word: Word,
    /// 名前が `{型=値}` で書かれたか。
    pub(super) braced: bool,
    /// 名前の後の余りの始まりからの道。
    pub(super) tail: Option<&'p [u16]>,
    /// 使わない余りが付いているか。
    pub(super) junk: bool,
    /// 次の区切り。`/` が無ければ `None`。
    pub(super) next: Option<&'p [u16]>,
}

impl Step<'_> {
    /// 種類 `kind` の塊が、この名前を ANSI の文字列から読み替えるか。
    ///
    /// # 契約
    /// - 後: 言葉の名前を持つ塊と XMP への `{str=…}`、tEXt への無い名前なら真 @test(names_are_read_as_windows)
    pub(super) const fn converts(&self, kind: Kind) -> bool {
        if self.index.is_some() {
            return false;
        }
        match self.word {
            Word::Ansi(_) => !matches!(kind, Kind::Text | Kind::App0 | Kind::Unknown),
            Word::Nothing => matches!(kind, Kind::Text | Kind::XmpSeq | Kind::XmpBag | Kind::XmpAlt),
            Word::Wide(_) | Word::Guid(_) | Word::Number(_) => false,
        }
    }
}
