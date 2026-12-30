//! 置く前の実行ファイルのメモリを、番地で読む: 欄の指す先、一覧、クラスとカテゴリと文字列の定数。

use core::cell::Cell;
use core::num::NonZeroU64;

use sake_ordered::BTreeMap;

use super::{Category, Class, Constant, Ivar, Method, Target, Text, Unreadable};
use crate::bytes::{long, word};
use crate::linking::{Segment, Value};

/// 相対の番地で書くメソッドの一覧の印と、要素の大きさを取り出すマスク (`method_list_t`)。
const RELATIVE: u32 = 0x8000_0000;
const ENTRY: u32 = 0xFFFC;
/// 一覧の旗の全てのビット。
const FLAGS: u32 = 0xFFFF_0003;
/// ASCII と UTF-16 の文字列の定数の旗 (`__CFString` の情報の欄)。
const EIGHT: u64 = 0x7C8;
const SIXTEEN: u64 = 0x7D0;
/// 文字列の定数の構造体の大きさ。
pub(super) const CONSTANT: NonZeroU64 = NonZeroU64::new(32).unwrap();
/// 番地の大きさ。
pub(super) const POINTER: NonZeroU64 = NonZeroU64::new(8).unwrap();

pub(super) fn after(at: u64, offset: u64) -> Result<u64, Unreadable> {
    at.checked_add(offset).ok_or(Unreadable::Outside(at))
}

/// 置く前の実行ファイルのメモリ。
pub(super) struct Memory<'a> {
    pub(super) program: &'a [u8],
    pub(super) segments: Vec<Segment>,
    pub(super) fixups: BTreeMap<u64, Value>,
    /// まだ読める要素の数。同じ一覧や文字列を何度も指すファイルで、答えがファイルより大きくならないようにする。
    pub(super) left: Cell<usize>,
}

impl<'a> Memory<'a> {
    /// `at` から、ファイルにあるセグメントの終わりまで。
    pub(super) fn rest(&self, at: u64) -> Result<&'a [u8], Unreadable> {
        let inside = |segment: &Segment| {
            let within = at.checked_sub(segment.address).filter(|within| *within < segment.bytes)?;
            let start = usize::try_from(segment.offset.checked_add(within)?).ok()?;
            let end = usize::try_from(segment.offset.checked_add(segment.bytes)?).ok()?;
            self.program.get(start..end)
        };
        self.segments.iter().find_map(inside).ok_or(Unreadable::Outside(at))
    }

    /// `at` の一覧の `count` 個の要素を読む分を引く。
    pub(super) fn spend(&self, at: u64, count: usize) -> Result<(), Unreadable> {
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

    pub(super) fn required(&self, at: u64) -> Result<Target, Unreadable> {
        self.pointer(at)?.ok_or(Unreadable::Pointer(at))
    }

    /// `at` の欄の指す、このファイルの番地。
    pub(super) fn local(&self, at: u64) -> Result<u64, Unreadable> {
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
    pub(super) fn text(&self, at: u64) -> Result<&'a [u8], Unreadable> {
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

    pub(super) fn class(&self, at: u64) -> Result<Class<'a>, Unreadable> {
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

    pub(super) fn category(&self, at: u64) -> Result<Category<'a>, Unreadable> {
        Ok(Category { name: self.text(self.local(at)?)?, class: self.required(after(at, 8)?)?, methods: self.methods(after(at, 16)?)?, class_methods: self.methods(after(at, 24)?)? })
    }

    pub(super) fn constant(&self, at: u64) -> Result<Constant<'a>, Unreadable> {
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
