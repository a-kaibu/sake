//! Objective-C の表: 実行ファイルが定めるクラスとカテゴリ、使うセレクタとクラス、文字列の定数。
//!
//! 形は Apple の公開ソース objc4 (`objc-runtime-new.h`) と clang の出す表。番地は全てファイルの決めた番地 (ずらす前) で、
//! 番地を持つ欄は動的リンカの書き換え ([`crate::linking`]) を当てた後の値を読む。メモリへ置くことと、クラスを
//! 登録してメッセージを配ることは呼ぶ側が行う。

use core::cell::Cell;
use core::num::NonZeroU64;

use sake_ordered::BTreeMap;

use crate::bytes::{long, word};
use crate::linking::{Linking, Section, Segment, Unlinkable, Value, open, resolve};

/// 番地を持つ欄の指す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// このファイルの番地。
    Local(u64),
    /// 取り込む名前 ([`Linking::imports`] の位置) の番地に `addend` を足した所。
    Import {
        /// [`Linking::imports`] の位置。
        import: usize,
        /// 足す数。
        addend: u64,
    },
}

/// メソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Method<'a> {
    /// セレクタの名前。
    pub name: &'a [u8],
    /// 引数と戻り値の型の文字列。
    pub types: &'a [u8],
    /// 実装の番地。
    pub imp: u64,
}

/// インスタンス変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ivar<'a> {
    /// 位置を持つ 4 バイトの番地。上のクラスが大きくなれば、ランタイムがここを書き換える。
    pub slot: u64,
    /// ファイルの決めた、インスタンスの先頭からの位置。
    pub offset: u32,
    /// 名前。
    pub name: &'a [u8],
    /// 位置の揃え (2 の冪の指数。全てのビットが 1 なら番地の大きさ)。
    pub alignment: u32,
    /// バイト数。
    pub size: u32,
}

/// このファイルが定めるクラス。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Class<'a> {
    /// クラスの構造体の番地。
    pub at: u64,
    /// メタクラスの構造体の番地。
    pub meta: u64,
    /// 上のクラス。根のクラスは `None`。
    pub superclass: Option<Target>,
    /// 名前。
    pub name: &'a [u8],
    /// 自分のインスタンス変数の始まりの位置。
    pub instance_start: u32,
    /// インスタンスのバイト数。
    pub instance_size: u32,
    /// インスタンスメソッド。
    pub methods: Vec<Method<'a>>,
    /// クラスメソッド。
    pub class_methods: Vec<Method<'a>>,
    /// インスタンス変数 (名前の無いビットの詰め物は含まない)。
    pub ivars: Vec<Ivar<'a>>,
}

/// クラスに後から足すメソッドの組。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category<'a> {
    /// 名前。
    pub name: &'a [u8],
    /// 足す先のクラス。
    pub class: Target,
    /// インスタンスメソッド。
    pub methods: Vec<Method<'a>>,
    /// クラスメソッド。
    pub class_methods: Vec<Method<'a>>,
}

/// 使うセレクタ。ランタイムは `at` の番地を、同じ名前のただ一つの番地へ書き換える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selector<'a> {
    /// 番地を持つ欄の番地。
    pub at: u64,
    /// 名前。
    pub name: &'a [u8],
}

/// 使うクラスを指す欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    /// 欄の番地。
    pub at: u64,
    /// 指す先。
    pub target: Target,
}

/// 文字列の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text<'a> {
    /// 1 バイトの文字 (ASCII)。
    Eight(&'a [u8]),
    /// UTF-16。
    Sixteen(Vec<u16>),
}

/// `@"…"` の定数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant<'a> {
    /// 構造体の番地。
    pub at: u64,
    /// 中身。
    pub text: Text<'a>,
}

/// 実行ファイルの Objective-C の表。どれもファイルの順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objc<'a> {
    /// 定めるクラス。
    pub classes: Vec<Class<'a>>,
    /// 定めるカテゴリ。
    pub categories: Vec<Category<'a>>,
    /// 使うセレクタ。
    pub selectors: Vec<Selector<'a>>,
    /// 使うクラス。
    pub class_references: Vec<Reference>,
    /// `super` へ送るときのクラス。
    pub super_references: Vec<Reference>,
    /// 文字列の定数。
    pub constants: Vec<Constant<'a>>,
    /// 始める前に `+load` を呼ぶクラスとカテゴリの番地。
    pub loads: Vec<u64>,
}

/// 読めない理由。番地は読めなかった所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// ファイルか書き換えの表が読めない。
    Linking(Unlinkable),
    /// ファイルに無い番地。
    Outside(u64),
    /// 番地を持つはずの欄が空か、書き換えの無い数。
    Pointer(u64),
    /// 一覧の大きさや形が合わない。
    List(u64),
    /// Swift のクラス。
    Swift(u64),
    /// 知らない旗の文字列の定数。
    Constant(u64),
}

/// 相対の番地で書くメソッドの一覧の印と、要素の大きさを取り出すマスク (`method_list_t`)。
const RELATIVE: u32 = 0x8000_0000;
const ENTRY: u32 = 0xFFFC;
/// 一覧の旗の全てのビット。
const FLAGS: u32 = 0xFFFF_0003;
/// ASCII と UTF-16 の文字列の定数の旗 (`__CFString` の情報の欄)。
const EIGHT: u64 = 0x7C8;
const SIXTEEN: u64 = 0x7D0;
/// 文字列の定数の構造体の大きさ。
const CONSTANT: NonZeroU64 = NonZeroU64::new(32).unwrap();
/// 番地の大きさ。
const POINTER: NonZeroU64 = NonZeroU64::new(8).unwrap();

fn after(at: u64, offset: u64) -> Result<u64, Unreadable> {
    at.checked_add(offset).ok_or(Unreadable::Outside(at))
}

/// 置く前の実行ファイルのメモリ。
struct Memory<'a> {
    program: &'a [u8],
    segments: Vec<Segment>,
    fixups: BTreeMap<u64, Value>,
    /// まだ読める要素の数。同じ一覧や文字列を何度も指すファイルで、答えがファイルより大きくならないようにする。
    left: Cell<usize>,
}

impl<'a> Memory<'a> {
    /// `at` から、ファイルにあるセグメントの終わりまで。
    fn rest(&self, at: u64) -> Result<&'a [u8], Unreadable> {
        let inside = |segment: &Segment| {
            let within = at.checked_sub(segment.address).filter(|within| *within < segment.bytes)?;
            let start = usize::try_from(segment.offset.checked_add(within)?).ok()?;
            let end = usize::try_from(segment.offset.checked_add(segment.bytes)?).ok()?;
            self.program.get(start..end)
        };
        self.segments.iter().find_map(inside).ok_or(Unreadable::Outside(at))
    }

    /// `at` の一覧の `count` 個の要素を読む分を引く。
    fn spend(&self, at: u64, count: usize) -> Result<(), Unreadable> {
        self.left.set(self.left.get().checked_sub(count).ok_or(Unreadable::List(at))?);
        Ok(())
    }

    fn word(&self, at: u64) -> Result<u32, Unreadable> {
        word(self.rest(at)?, 0).ok_or(Unreadable::Outside(at))
    }

    fn long(&self, at: u64) -> Result<u64, Unreadable> {
        long(self.rest(at)?, 0).ok_or(Unreadable::Outside(at))
    }

    /// `at` の欄の指す先。空は `None`。
    fn pointer(&self, at: u64) -> Result<Option<Target>, Unreadable> {
        if let Some(value) = self.fixups.get(&at) {
            return Ok(Some(match value {
                Value::Rebase(to) => Target::Local(*to),
                Value::Bind { import, addend } => Target::Import { import: *import, addend: *addend },
            }));
        }
        if self.long(at)? == 0 { Ok(None) } else { Err(Unreadable::Pointer(at)) }
    }

    fn required(&self, at: u64) -> Result<Target, Unreadable> {
        self.pointer(at)?.ok_or(Unreadable::Pointer(at))
    }

    /// `at` の欄の指す、このファイルの番地。
    fn local(&self, at: u64) -> Result<u64, Unreadable> {
        match self.required(at)? {
            Target::Local(to) => Ok(to),
            Target::Import { .. } => Err(Unreadable::Pointer(at)),
        }
    }

    /// このファイルの番地か、空。
    fn optional(&self, at: u64) -> Result<Option<u64>, Unreadable> {
        match self.pointer(at)? {
            None => Ok(None),
            Some(Target::Local(to)) => Ok(Some(to)),
            Some(Target::Import { .. }) => Err(Unreadable::Pointer(at)),
        }
    }

    /// `at` から 0 の手前まで。
    fn text(&self, at: u64) -> Result<&'a [u8], Unreadable> {
        let rest = self.rest(at)?;
        let end = rest.iter().position(|byte| *byte == 0).ok_or(Unreadable::Outside(at))?;
        rest.get(..end).ok_or(Unreadable::Outside(at))
    }

    /// 頭 (要素の大きさと旗、数) を持つ一覧の、要素の番地。`least` は要素の大きさの下限。
    fn list(&self, at: u64, entry: u32, count: u32, least: u32) -> Result<Vec<u64>, Unreadable> {
        let bytes = u64::from(entry).checked_mul(u64::from(count)).ok_or(Unreadable::List(at))?;
        let fits = usize::try_from(bytes).ok().and_then(|bytes| bytes.checked_add(8)).is_some_and(|end| self.rest(at).is_ok_and(|rest| end <= rest.len()));
        if entry < least || !fits {
            return Err(Unreadable::List(at));
        }
        self.spend(at, usize::try_from(count).map_err(|_| Unreadable::List(at))?)?;
        let mut entries = Vec::new();
        let mut next = after(at, 8)?;
        for _ in 0..count {
            entries.push(next);
            next = after(next, u64::from(entry))?;
        }
        Ok(entries)
    }

    /// `at` の欄の指すメソッドの一覧。
    fn methods(&self, at: u64) -> Result<Vec<Method<'a>>, Unreadable> {
        let Some(list) = self.optional(at)? else { return Ok(Vec::new()) };
        let head = self.word(list)?;
        let count = self.word(after(list, 4)?)?;
        // (下の二ビットは、実行中にランタイムが使う印)
        let relative = head & FLAGS & !3 == RELATIVE;
        if head & FLAGS & !3 != 0 && !relative {
            return Err(Unreadable::List(list));
        }
        let mut methods = Vec::new();
        for entry in self.list(list, head & ENTRY, count, if relative { 12 } else { 24 })? {
            methods.push(if relative {
                // (名前はセレクタを指す欄、他は先を、欄の番地からの符号付きの距離で指す)
                let target = |at: u64| -> Result<u64, Unreadable> { at.checked_add_signed(i64::from(self.word(at)?.cast_signed())).ok_or(Unreadable::Outside(at)) };
                Method { name: self.text(self.local(target(entry)?)?)?, types: self.text(target(after(entry, 4)?)?)?, imp: target(after(entry, 8)?)? }
            } else {
                Method { name: self.text(self.local(entry)?)?, types: self.text(self.local(after(entry, 8)?)?)?, imp: self.local(after(entry, 16)?)? }
            });
        }
        Ok(methods)
    }

    /// `at` の欄の指すインスタンス変数の一覧。
    fn ivars(&self, at: u64) -> Result<Vec<Ivar<'a>>, Unreadable> {
        let Some(list) = self.optional(at)? else { return Ok(Vec::new()) };
        let entry = self.word(list)?;
        let count = self.word(after(list, 4)?)?;
        let mut ivars = Vec::new();
        for entry in self.list(list, entry, count, 32)? {
            // 位置の欄の無いものは、名前の無いビットの詰め物
            let Some(slot) = self.optional(entry)? else { continue };
            ivars.push(Ivar { slot, offset: self.word(slot)?, name: self.text(self.local(after(entry, 8)?)?)?, alignment: self.word(after(entry, 24)?)?, size: self.word(after(entry, 28)?)? });
        }
        Ok(ivars)
    }

    /// `class_t` の読み出し専用の部分 (`class_ro_t`) の番地。
    fn contents(&self, class: u64) -> Result<u64, Unreadable> {
        let data = self.local(after(class, 32)?)?;
        // (下の三ビットは Swift の印)
        if data.trailing_zeros() >= 3 { Ok(data) } else { Err(Unreadable::Swift(class)) }
    }

    fn class(&self, at: u64) -> Result<Class<'a>, Unreadable> {
        let meta = self.local(at)?;
        let (own, shared) = (self.contents(at)?, self.contents(meta)?);
        Ok(Class {
            at,
            meta,
            superclass: self.pointer(after(at, 8)?)?,
            name: self.text(self.local(after(own, 24)?)?)?,
            instance_start: self.word(after(own, 4)?)?,
            instance_size: self.word(after(own, 8)?)?,
            methods: self.methods(after(own, 32)?)?,
            class_methods: self.methods(after(shared, 32)?)?,
            ivars: self.ivars(after(own, 48)?)?,
        })
    }

    fn category(&self, at: u64) -> Result<Category<'a>, Unreadable> {
        Ok(Category { name: self.text(self.local(at)?)?, class: self.required(after(at, 8)?)?, methods: self.methods(after(at, 16)?)?, class_methods: self.methods(after(at, 24)?)? })
    }

    fn constant(&self, at: u64) -> Result<Constant<'a>, Unreadable> {
        let flags = self.long(after(at, 8)?)?;
        let length = usize::try_from(self.long(after(at, 24)?)?).map_err(|_| Unreadable::Constant(at))?;
        let data = self.local(after(at, 16)?)?;
        let text = match flags {
            EIGHT => Text::Eight(self.rest(data)?.get(..length).ok_or(Unreadable::Outside(data))?),
            SIXTEEN => {
                let bytes = length.checked_mul(2).ok_or(Unreadable::Constant(at))?;
                let (pairs, _) = self.rest(data)?.get(..bytes).ok_or(Unreadable::Outside(data))?.as_chunks::<2>();
                self.spend(at, length)?;
                Text::Sixteen(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
            }
            _ => return Err(Unreadable::Constant(at)),
        };
        Ok(Constant { at, text })
    }
}

/// `name` という名前のセクションの、`step` バイトごとの要素の番地。
fn entries(memory: &Memory<'_>, sections: &[Section], name: &[u8], step: NonZeroU64) -> Result<Vec<u64>, Unreadable> {
    let mut entries = Vec::new();
    for section in sections {
        if section.name.split(|byte| *byte == 0).next() != Some(name) || section.size == 0 {
            continue;
        }
        // 大きさの合わないセクションは、要素を並べる前に拒む
        let fits = u64::try_from(memory.rest(section.address)?.len()).is_ok_and(|length| section.size <= length);
        if !fits || section.size % step != 0 {
            return Err(Unreadable::List(section.address));
        }
        let count = usize::try_from(section.size / step).map_err(|_| Unreadable::List(section.address))?;
        memory.spend(section.address, count)?;
        let mut at = section.address;
        for _ in 0..count {
            entries.push(at);
            at = after(at, step.get())?;
        }
    }
    Ok(entries)
}

/// `file` の Objective-C の表を読む。表の無いファイルは空。
///
/// # 契約
/// - 拒む: 動的リンクの表が読めなければ `Linking`、ファイルに無い番地は `Outside`、番地を持たない欄は `Pointer`、形の違う一覧は `List`、Swift のクラスは `Swift`、知らない形の文字列は `Constant` @test(sake-macho objc::tests::a_broken_table_is_refused)
/// - 後: ファイルの定めるクラスとカテゴリ、使うセレクタとクラス、文字列の定数 @test(sake-macho objc::tests::tables_read_back_as_built)
///
/// 篩型で絞らない: どのバイトの並びでも
pub fn objc(file: &[u8]) -> Result<Objc<'_>, Unreadable> {
    let (program, found) = open(file).map_err(Unreadable::Linking)?;
    let (segments, sections) = (found.segments.clone(), found.sections.clone());
    let Linking { fixups, .. } = resolve(program, found).map_err(Unreadable::Linking)?;
    let fixups = fixups.into_iter().map(|fixup| (fixup.at, fixup.value)).collect();
    let memory = Memory { program, segments, fixups, left: Cell::new(program.len()) };
    let listed = |name: &[u8], step: NonZeroU64| entries(&memory, &sections, name, step);
    let mut objc = Objc::default();
    for slot in listed(b"__objc_classlist", POINTER)? {
        objc.classes.push(memory.class(memory.local(slot)?)?);
    }
    for slot in listed(b"__objc_catlist", POINTER)? {
        objc.categories.push(memory.category(memory.local(slot)?)?);
    }
    for at in listed(b"__objc_selrefs", POINTER)? {
        objc.selectors.push(Selector { at, name: memory.text(memory.local(at)?)? });
    }
    for at in listed(b"__objc_classrefs", POINTER)? {
        objc.class_references.push(Reference { at, target: memory.required(at)? });
    }
    for at in listed(b"__objc_superrefs", POINTER)? {
        objc.super_references.push(Reference { at, target: memory.required(at)? });
    }
    for at in listed(b"__cfstring", CONSTANT)? {
        objc.constants.push(memory.constant(at)?);
    }
    for name in [b"__objc_nlclslist".as_slice(), b"__objc_nlcatlist"] {
        for slot in listed(name, POINTER)? {
            objc.loads.push(memory.local(slot)?);
        }
    }
    Ok(objc)
}

#[cfg(test)]
mod tests;
