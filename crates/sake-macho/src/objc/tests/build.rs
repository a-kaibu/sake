//! Objective-C の表を持つファイルを、組む値の乱数の形から作り、読み方の答えも作る。

use proptest::prelude::*;
use super::segment::{Segment, Slot, address, small, PAGE};
use crate::linking::tests::put;
use crate::objc::{Category, Class, Ivar, Method, Objc, Reference, Selector, Target, Text};

#[derive(Clone, Debug)]
pub(super) struct Member {
    pub(super) name: String,
    /// 実装の位置。
    pub(super) imp: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Plan {
    pub(super) classes: Vec<Definition>,
    pub(super) categories: Vec<(String, Vec<Member>, Vec<Member>)>,
    pub(super) selectors: Vec<String>,
    pub(super) constants: Vec<Vec<u16>>,
    pub(super) relative: bool,
    pub(super) loads: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Definition {
    pub(super) name: String,
    /// 上のクラスが取り込んだものか、前のクラスか。
    pub(super) imported: bool,
    pub(super) size: u32,
    pub(super) methods: Vec<Member>,
    pub(super) class_methods: Vec<Member>,
    /// 名前と大きさ。名前の無いものは詰め物。
    pub(super) ivars: Vec<(Option<String>, u32)>,
}

/// メソッドの型の文字列。
pub(super) const TYPES: &str = "v16@0:8";

/// メソッドの一覧を作り、`at` の欄から指す。空なら欄は空のまま。
pub(super) fn methods(out: &mut Segment, at: usize, members: &[Member], relative: bool) {
    if members.is_empty() {
        return;
    }
    let entry = if relative { 12 } else { 24 };
    let list = out.take(8_usize.saturating_add(members.len().saturating_mul(entry)));
    out.point(at, list);
    out.word(list, small(entry) | if relative { 0x8000_0000 } else { 3 });
    out.word(list.saturating_add(4), small(members.len()));
    for (number, member) in members.iter().enumerate() {
        let here = list.saturating_add(8).saturating_add(number.saturating_mul(entry));
        let (name, types) = (out.text(&member.name), out.text(TYPES));
        if relative {
            let selector = out.take(8);
            out.point(selector, name);
            out.relative(here, selector);
            out.relative(here.saturating_add(4), types);
            out.relative(here.saturating_add(8), member.imp);
        } else {
            out.point(here, name);
            out.point(here.saturating_add(8), types);
            out.point(here.saturating_add(16), member.imp);
        }
    }
}

pub(super) fn answered(members: &[Member]) -> Vec<Method<'_>> {
    members.iter().map(|member| Method { name: member.name.as_bytes(), types: TYPES.as_bytes(), imp: address(member.imp) }).collect()
}

/// `plan` のファイルと、読み方の答え。
pub(super) fn build(plan: &Plan) -> (Vec<u8>, Objc<'_>) {
    let mut out = Segment::default();
    let mut answer = Objc::default();
    let list = out.section("__objc_classlist", plan.classes.len().saturating_mul(8));
    let references = out.section("__objc_classrefs", plan.classes.len().saturating_add(1).saturating_mul(8));
    let supers = out.section("__objc_superrefs", plan.classes.len().saturating_mul(8));
    out.slots.insert(references, Slot::Import(0));
    answer.class_references.push(Reference { at: address(references), target: Target::Import { import: 0, addend: 0 } });
    let mut previous = None;
    for (number, class) in plan.classes.iter().enumerate() {
        let (at, meta, own, shared) = (out.take(40), out.take(40), out.take(72), out.take(72));
        let step = number.saturating_mul(8);
        out.point(list.saturating_add(step), at);
        out.point(references.saturating_add(8).saturating_add(step), at);
        out.point(supers.saturating_add(step), at);
        answer.class_references.push(Reference { at: address(references.saturating_add(8).saturating_add(step)), target: Target::Local(address(at)) });
        answer.super_references.push(Reference { at: address(supers.saturating_add(step)), target: Target::Local(address(at)) });
        out.point(at, meta);
        out.point(at.saturating_add(32), own);
        out.point(meta.saturating_add(32), shared);
        let superclass = if let Some(before) = previous.filter(|_| !class.imported) {
            out.point(at.saturating_add(8), before);
            Target::Local(address(before))
        } else {
            out.slots.insert(at.saturating_add(8), Slot::Import(0));
            Target::Import { import: 0, addend: 0 }
        };
        previous = Some(at);
        let name = out.text(&class.name);
        out.point(own.saturating_add(24), name);
        out.word(own.saturating_add(4), 8);
        out.word(own.saturating_add(8), class.size);
        methods(&mut out, own.saturating_add(32), &class.methods, plan.relative);
        methods(&mut out, shared.saturating_add(32), &class.class_methods, plan.relative);
        let mut ivars = Vec::new();
        if !class.ivars.is_empty() {
            let table = out.take(8_usize.saturating_add(class.ivars.len().saturating_mul(32)));
            out.point(own.saturating_add(48), table);
            out.word(table, 32);
            out.word(table.saturating_add(4), small(class.ivars.len()));
            for (index, (name, size)) in class.ivars.iter().enumerate() {
                let here = table.saturating_add(8).saturating_add(index.saturating_mul(32));
                out.word(here.saturating_add(24), 3);
                out.word(here.saturating_add(28), *size);
                let Some(name) = name else { continue };
                let (slot, text) = (out.take(4), out.text(name));
                let offset = small(index).saturating_mul(8).saturating_add(8);
                out.word(slot, offset);
                out.point(here, slot);
                out.point(here.saturating_add(8), text);
                ivars.push(Ivar { slot: address(slot), offset, name: name.as_bytes(), alignment: 3, size: *size });
            }
        }
        answer.classes.push(Class { at: address(at), meta: address(meta), superclass: Some(superclass), name: class.name.as_bytes(), instance_start: 8, instance_size: class.size, methods: answered(&class.methods), class_methods: answered(&class.class_methods), ivars });
    }
    let categories = out.section("__objc_catlist", plan.categories.len().saturating_mul(8));
    for (number, (name, own, shared)) in plan.categories.iter().enumerate() {
        let at = out.take(48);
        out.point(categories.saturating_add(number.saturating_mul(8)), at);
        let text = out.text(name);
        out.point(at, text);
        out.slots.insert(at.saturating_add(8), Slot::Import(0));
        methods(&mut out, at.saturating_add(16), own, plan.relative);
        methods(&mut out, at.saturating_add(24), shared, plan.relative);
        answer.categories.push(Category { name: name.as_bytes(), class: Target::Import { import: 0, addend: 0 }, methods: answered(own), class_methods: answered(shared) });
    }
    let selectors = out.section("__objc_selrefs", plan.selectors.len().saturating_mul(8));
    for (number, name) in plan.selectors.iter().enumerate() {
        let at = selectors.saturating_add(number.saturating_mul(8));
        let text = out.text(name);
        out.point(at, text);
        answer.selectors.push(Selector { at: address(at), name: name.as_bytes() });
    }
    let constants = out.section("__cfstring", plan.constants.len().saturating_mul(32));
    for (number, units) in plan.constants.iter().enumerate() {
        let at = constants.saturating_add(number.saturating_mul(32));
        out.slots.insert(at, Slot::Import(1));
        let ascii: Option<Vec<u8>> = units.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect();
        let (flags, bytes) = match &ascii {
            Some(bytes) => (0x7C8, bytes.clone()),
            None => (0x7D0, units.iter().flat_map(|unit| unit.to_le_bytes()).collect()),
        };
        let data = out.take(bytes.len().saturating_add(2));
        put(&mut out.bytes, data, &bytes);
        out.long(at.saturating_add(8), flags);
        out.point(at.saturating_add(16), data);
        out.long(at.saturating_add(24), u64::try_from(units.len()).unwrap());
    }
    if let Some(first) = answer.classes.first().filter(|_| plan.loads) {
        let slot = out.section("__objc_nlclslist", 8);
        out.point(slot, usize::try_from(first.at.saturating_sub(address(0))).unwrap());
        answer.loads.push(crate::objc::Load::Class(first.at));
    }
    let file = out.file();
    // 1 バイトの文字列は、ファイルの中身をそのまま指す
    (file, answer)
}

/// ASCII の定数の中身は、ファイルを借りずに組んだ値と比べる。
pub(super) fn expected(plan: &Plan, read: &Objc<'_>) -> bool {
    let units: Vec<Vec<u16>> = read.constants.iter().map(|constant| match &constant.text {
        Text::Eight(bytes) => bytes.iter().map(|byte| u16::from(*byte)).collect(),
        Text::Sixteen(units) => units.clone(),
    }).collect();
    units == plan.constants
}

pub(super) fn members() -> impl Strategy<Value = Vec<Member>> {
    // (実装は、表のセグメントの中のどこでも指せる)
    prop::collection::vec(("[a-z]{1,8}:?", 0_usize..PAGE).prop_map(|(name, imp)| Member { name, imp }), 0..3)
}

pub(super) fn plan() -> impl Strategy<Value = Plan> {
    let definition = ("[A-Z][a-z]{0,8}", any::<bool>(), 8_u32..4096, members(), members(), prop::collection::vec((prop::option::weighted(0.8, "_[a-z]{1,6}"), 1_u32..64), 0..4))
        .prop_map(|(name, imported, size, methods, class_methods, ivars)| Definition { name, imported, size, methods, class_methods, ivars });
    let units = prop_oneof![prop::collection::vec(0x20_u16..0x7F, 0..12), prop::collection::vec(any::<u16>(), 1..12).prop_filter("ASCII でない", |units| units.iter().any(|unit| *unit > 0x7F))];
    (
        prop::collection::vec(definition, 0..5),
        prop::collection::vec(("[A-Z][a-z]{0,8}", members(), members()), 0..3),
        prop::collection::vec("[a-z]{1,8}:?", 0..4),
        prop::collection::vec(units, 0..4),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(classes, categories, selectors, constants, relative, loads)| Plan { classes, categories, selectors, constants, relative, loads })
}
