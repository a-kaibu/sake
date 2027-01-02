//! Objective-C の表: 実行ファイルが定めるクラスとカテゴリ、使うセレクタとクラス、文字列の定数。
//!
//! 形は Apple の公開ソース objc4 (`objc-runtime-new.h`) と clang の出す表。番地は全てファイルの決めた番地 (ずらす前) で、
//! 番地を持つ欄は動的リンカの書き換え ([`crate::linking`]) を当てた後の値を読む。メモリへ置くことと、クラスを
//! 登録してメッセージを配ることは呼ぶ側が行う。

mod memory;
mod model;

use core::cell::Cell;
use core::num::NonZeroU64;

use crate::linking::{Linking, Section, open, resolve};
use memory::{CONSTANT, Memory, POINTER, after};

pub use model::{Category, Class, Constant, Ivar, Load, Method, Objc, Reference, Selector, Target, Text, Unreadable};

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
    let mut categories = Vec::new();
    for slot in listed(b"__objc_catlist", POINTER)? {
        let at = memory.local(slot)?;
        categories.push(at);
        objc.categories.push(memory.category(at)?);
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
    for slot in listed(b"__objc_nlclslist", POINTER)? {
        objc.loads.push(Load::Class(memory.local(slot)?));
    }
    for slot in listed(b"__objc_nlcatlist", POINTER)? {
        let at = memory.local(slot)?;
        let number = categories.iter().position(|category| *category == at).ok_or(Unreadable::List(slot))?;
        objc.loads.push(Load::Category(number));
    }
    Ok(objc)
}

#[cfg(test)]
mod tests;
