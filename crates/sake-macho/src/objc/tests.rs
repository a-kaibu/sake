//! Objective-C の表を持つファイルを組み、組んだ値が返ることを確かめる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Category, Class, Ivar, Method, Objc, Reference, Selector, Target, Text, Unreadable, objc};
use crate::linking::tests::{Chained, command, put, segment};

const BASE: u64 = 0x1_0000_0000;
const PAGE: usize = 0x1000;
/// 表を置くセグメントの、ファイルの中の位置 (番地は `BASE` にこれを足したもの)。
const DATA: usize = 0x2000;
/// 取り込む名前。
const IMPORTS: [&str; 2] = ["_OBJC_CLASS_$_NSObject", "___CFConstantStringClassReference"];

fn address(at: usize) -> u64 {
    BASE.saturating_add(u64::try_from(DATA.saturating_add(at)).unwrap())
}

fn small(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

/// 番地の欄の中身。
#[derive(Clone, Copy)]
enum Slot {
    /// セグメントの中の位置を指す。
    To(usize),
    Import(usize),
}

/// 組んでいるセグメント。
#[derive(Default)]
struct Segment {
    bytes: Vec<u8>,
    slots: BTreeMap<usize, Slot>,
    sections: Vec<(&'static str, usize, usize)>,
}

impl Segment {
    /// 0 の `size` バイトを 8 の境に取る。
    fn take(&mut self, size: usize) -> usize {
        let at = self.bytes.len().next_multiple_of(8);
        self.bytes.resize(at.saturating_add(size), 0);
        at
    }

    fn text(&mut self, text: &str) -> usize {
        let at = self.take(text.len().saturating_add(1));
        put(&mut self.bytes, at, text.as_bytes());
        at
    }

    fn word(&mut self, at: usize, value: u32) {
        put(&mut self.bytes, at, &value.to_le_bytes());
    }

    fn long(&mut self, at: usize, value: u64) {
        put(&mut self.bytes, at, &value.to_le_bytes());
    }

    fn point(&mut self, at: usize, to: usize) {
        self.slots.insert(at, Slot::To(to));
    }

    /// `at` の欄に、`to` までの符号付きの距離を書く。
    fn relative(&mut self, at: usize, to: usize) {
        let distance = i32::try_from(to).unwrap().checked_sub(i32::try_from(at).unwrap()).unwrap();
        self.word(at, distance.cast_unsigned());
    }

    /// `name` のセクションに `size` バイトを取る。
    fn section(&mut self, name: &'static str, size: usize) -> usize {
        let at = self.take(size);
        self.sections.push((name, at, size));
        at
    }

    /// ファイルにする。
    fn file(mut self) -> Vec<u8> {
        let size = self.bytes.len().next_multiple_of(PAGE).max(PAGE);
        self.bytes.resize(size, 0);
        let pages = size / PAGE;
        // 鎖: ページごとに、欄を前から繋ぐ
        let mut firsts = vec![0xFFFF_u16; pages];
        let slots: Vec<(usize, Slot)> = self.slots.iter().map(|(at, slot)| (*at, *slot)).collect();
        for (index, (at, slot)) in slots.iter().enumerate() {
            let next = slots.get(index.saturating_add(1)).filter(|(later, _)| later / PAGE == at / PAGE).map_or(0, |(later, _)| later.saturating_sub(*at) / 4);
            let raw = match slot {
                Slot::To(to) => u64::try_from(DATA.saturating_add(*to)).unwrap(),
                Slot::Import(import) => 1 << 63 | u64::try_from(*import).unwrap(),
            };
            self.long(*at, raw | u64::try_from(next).unwrap() << 51);
            let first = firsts.get_mut(at / PAGE).unwrap();
            if *first == 0xFFFF {
                *first = u16::try_from(at % PAGE).unwrap();
            }
        }
        let mut names = vec![0];
        let mut entries = Vec::new();
        for name in IMPORTS {
            entries.extend_from_slice(&(1_u32 | small(names.len()) << 9).to_le_bytes());
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        let blob = Chained { format: 1, count: IMPORTS.len(), entries: &entries, names: &names, pointers: 6, firsts: &firsts }.blob();

        let start = u64::try_from(DATA).unwrap();
        let length = u64::try_from(size).unwrap();
        let mut body = segment(address(0), start, length).get(8..).unwrap().to_vec();
        put(&mut body, 56, &small(self.sections.len()).to_le_bytes());
        for (name, at, size) in &self.sections {
            let mut section = vec![0; 80];
            put(&mut section, 0, name.as_bytes());
            put(&mut section, 32, &address(*at).to_le_bytes());
            put(&mut section, 40, &u64::try_from(*size).unwrap().to_le_bytes());
            body.extend_from_slice(&section);
        }
        let mut commands = segment(BASE, 0, start);
        commands.extend(command(0x19, &body));
        let mut library = vec![0; 16];
        put(&mut library, 0, &24_u32.to_le_bytes());
        library.extend_from_slice(b"/usr/lib/libobjc.A.dylib\0");
        commands.extend(command(0xC, &library));
        let place = DATA.saturating_add(size);
        let mut chains = small(place).to_le_bytes().to_vec();
        chains.extend_from_slice(&small(blob.len()).to_le_bytes());
        commands.extend(command(0x8000_0034, &chains));
        let mut out = vec![0; DATA];
        for (at, value) in [0xFEED_FACF, 0x0100_0007, 3, 2, 4, small(commands.len()), 4].into_iter().enumerate() {
            put(&mut out, at.saturating_mul(4), &value.to_le_bytes());
        }
        put(&mut out, 32, &commands);
        out.extend_from_slice(&self.bytes);
        out.extend_from_slice(&blob);
        out
    }
}

#[derive(Clone, Debug)]
struct Member {
    name: String,
    /// 実装の位置。
    imp: usize,
}

#[derive(Clone, Debug)]
struct Plan {
    classes: Vec<Definition>,
    categories: Vec<(String, Vec<Member>, Vec<Member>)>,
    selectors: Vec<String>,
    constants: Vec<Vec<u16>>,
    relative: bool,
    loads: bool,
}

#[derive(Clone, Debug)]
struct Definition {
    name: String,
    /// 上のクラスが取り込んだものか、前のクラスか。
    imported: bool,
    size: u32,
    methods: Vec<Member>,
    class_methods: Vec<Member>,
    /// 名前と大きさ。名前の無いものは詰め物。
    ivars: Vec<(Option<String>, u32)>,
}

/// メソッドの型の文字列。
const TYPES: &str = "v16@0:8";

/// メソッドの一覧を作り、`at` の欄から指す。空なら欄は空のまま。
fn methods(out: &mut Segment, at: usize, members: &[Member], relative: bool) {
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

fn answered(members: &[Member]) -> Vec<Method<'_>> {
    members.iter().map(|member| Method { name: member.name.as_bytes(), types: TYPES.as_bytes(), imp: address(member.imp) }).collect()
}

/// `plan` のファイルと、読み方の答え。
fn build(plan: &Plan) -> (Vec<u8>, Objc<'_>) {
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
        answer.loads.push(first.at);
    }
    let file = out.file();
    // 1 バイトの文字列は、ファイルの中身をそのまま指す
    (file, answer)
}

/// ASCII の定数の中身は、ファイルを借りずに組んだ値と比べる。
fn expected(plan: &Plan, read: &Objc<'_>) -> bool {
    let units: Vec<Vec<u16>> = read.constants.iter().map(|constant| match &constant.text {
        Text::Eight(bytes) => bytes.iter().map(|byte| u16::from(*byte)).collect(),
        Text::Sixteen(units) => units.clone(),
    }).collect();
    units == plan.constants
}

fn members() -> impl Strategy<Value = Vec<Member>> {
    // (実装は、表のセグメントの中のどこでも指せる)
    prop::collection::vec(("[a-z]{1,8}:?", 0_usize..PAGE).prop_map(|(name, imp)| Member { name, imp }), 0..3)
}

fn plan() -> impl Strategy<Value = Plan> {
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn tables_read_back_as_built(plan in plan()) {
        let (file, mut answer) = build(&plan);
        let read = objc(&file).unwrap();
        prop_assert!(expected(&plan, &read));
        for (constant, at) in read.constants.iter().zip(0_u64..) {
            prop_assert_eq!(constant.at, read.constants.first().map_or(0, |first| first.at).saturating_add(at.saturating_mul(32)));
        }
        answer.constants.clone_from(&read.constants);
        prop_assert_eq!(read, answer);
    }

    /// どのバイトを変えても、止まらずに答える。
    #[test]
    fn any_changed_byte_is_answered(plan in plan(), changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6)) {
        let (mut file, _) = build(&plan);
        for (at, value) in changes {
            let at = DATA.saturating_add(at.index(file.len().saturating_sub(DATA)));
            file[at] = value;
        }
        if let Ok(read) = objc(&file) {
            prop_assert!(read.classes.len() <= file.len() / 8);
        }
    }
}

/// 一つのクラスと一つの定数。
fn small_plan() -> Plan {
    let member = Member { name: "run".to_owned(), imp: 0 };
    let class = Definition { name: "App".to_owned(), imported: true, size: 16, methods: vec![member], class_methods: Vec::new(), ivars: vec![(Some("_a".to_owned()), 8)] };
    Plan { classes: vec![class], categories: Vec::new(), selectors: vec!["run".to_owned()], constants: vec![vec![0x61]], relative: false, loads: false }
}

#[test]
fn a_broken_table_is_refused() {
    let plan = small_plan();
    let (file, _) = build(&plan);
    let read = objc(&file).unwrap();
    let class = read.classes.first().unwrap();
    let constant = read.constants.first().unwrap().at;
    let inside = |at: u64| usize::try_from(at.saturating_sub(BASE)).unwrap();
    let changed = |at: usize, bytes: &[u8]| {
        let mut file = file.clone();
        put(&mut file, at, bytes);
        objc(&file).unwrap_err()
    };
    assert_eq!(changed(inside(constant) + 8, &[1]), Unreadable::Constant(constant));
    // 定数の中身の長さが、ファイルを越える
    assert!(matches!(changed(inside(constant) + 24, &[0, 0, 0, 1]), Unreadable::Outside(_)));
    // クラスの番地の欄は鎖の一つで、下の位置を変えると、表の外か形の違う所を指す
    assert!(matches!(changed(inside(class.at) + 32, &[0xF1, 0xFF, 0xFF]), Unreadable::Swift(_) | Unreadable::Outside(_) | Unreadable::Pointer(_)));
    assert!(matches!(objc(&[0; 32]), Err(Unreadable::Linking(_))));
}

#[test]
fn a_method_list_of_a_wrong_shape_is_refused() {
    let plan = small_plan();
    let (file, _) = build(&plan);
    // 要素の大きさ 24 と旗 3 の欄
    let head = [27_u8, 0, 0, 0, 1, 0, 0, 0];
    let at = file.windows(head.len()).position(|window| window == head).unwrap();
    for bytes in [[16_u8, 0, 0, 0], [24, 0, 1, 0], [24, 0, 0, 0x40]] {
        let mut file = file.clone();
        put(&mut file, at, &bytes);
        assert!(matches!(objc(&file), Err(Unreadable::List(_))));
    }
    let mut many = file.clone();
    put(&mut many, at.saturating_add(4), &u32::MAX.to_le_bytes());
    assert!(matches!(objc(&many), Err(Unreadable::List(_))));
}

/// 同じ一覧を指すクラスが多くても、読む要素の数はファイルの大きさまで。
#[test]
fn shared_lists_are_counted_once_per_use() {
    let method = |number: usize| Member { name: format!("m{number}"), imp: 0 };
    let shared: Vec<Member> = (0..600).map(method).collect();
    let mut plan = small_plan();
    plan.categories = vec![("A".to_owned(), shared, Vec::new())];
    let (file, _) = build(&plan);
    let read = objc(&file).unwrap();
    let section = read.selectors.first().unwrap().at;
    // セレクタのセクションを、ファイルの大きさを越える数の要素に広げる
    let header = file.windows(13).position(|window| window == b"__objc_selref").unwrap();
    let mut wide = file.clone();
    put(&mut wide, header.saturating_add(40), &u64::MAX.to_le_bytes());
    assert_eq!(objc(&wide), Err(Unreadable::List(section)));
}
