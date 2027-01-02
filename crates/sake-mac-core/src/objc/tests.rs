//! 乱数で作ったクラスの木を、素直な辿り方のモデルと比べる。

use proptest::prelude::*;

use super::{Declared, Definition, Extension, Ivar, Runtime, Side, Slide, Unloadable, Unrecognized, documented_by_root};

const NAMES: [&str; 4] = ["init", "run", "title", "value:"];

#[derive(Clone, Debug)]
struct Shape {
    /// 上のクラスの番号 (自分より小さい番号。剰余が自分の番号なら根)。
    parent: usize,
    methods: Vec<usize>,
    class_methods: Vec<usize>,
    /// ファイルが仮定した上の大きさと、自分のインスタンス変数の揃え (指数)。
    assumed: u32,
    ivars: Vec<u32>,
}

#[derive(Clone, Debug)]
struct Plan {
    classes: Vec<Shape>,
    extensions: Vec<(usize, Vec<usize>, Vec<usize>)>,
    /// 登録する順。
    order: Vec<usize>,
}

fn at(number: usize) -> u64 {
    u64::try_from(number).unwrap().saturating_mul(32).saturating_add(0x1000)
}

fn meta(number: usize) -> u64 {
    at(number).saturating_add(16)
}

/// 0 番だけが根。
fn parent(plan: &Plan, number: usize) -> Option<usize> {
    number.checked_sub(1).map(|_| plan.classes[number].parent.checked_rem(number).unwrap())
}

/// 実装の番地は、どのクラスのどの一覧かが分かる数。
fn imp(source: usize, list: usize, name: usize) -> u64 {
    u64::try_from(source.saturating_mul(100).saturating_add(list.saturating_mul(10)).saturating_add(name)).unwrap()
}

fn methods(source: usize, list: usize, names: &[usize]) -> Vec<(Vec<u8>, u64)> {
    names.iter().map(|name| (NAMES[*name].as_bytes().to_vec(), imp(source, list, *name))).collect()
}

fn definition(plan: &Plan, number: usize) -> Definition {
    let shape = &plan.classes[number];
    let start = if number == 0 { 0 } else { shape.assumed };
    let mut offset = start;
    let mut ivars = Vec::new();
    for (index, alignment) in shape.ivars.iter().enumerate() {
        offset = offset.next_multiple_of(1 << alignment);
        let slot = at(number).saturating_add(0x10_0000).saturating_add(u64::try_from(index).unwrap().saturating_mul(4));
        // (名前は 2 つを使い回すので、上のクラスと同じ名前も現れる)
        ivars.push(Ivar { name: format!("_v{}", index.checked_rem(2).unwrap()).into_bytes(), slot, offset, alignment: *alignment });
        offset = offset.saturating_add(1 << alignment);
    }
    Definition {
        at: at(number),
        meta: meta(number),
        superclass: parent(plan, number).map(at),
        name: format!("C{number}").into_bytes(),
        instance_start: start,
        instance_size: if number == 0 { offset.max(8) } else { offset },
        methods: methods(number, 0, &shape.methods),
        class_methods: methods(number, 1, &shape.class_methods),
        ivars,
    }
}

fn register(plan: &Plan) -> (Runtime, Vec<Slide>) {
    let definitions: Vec<Definition> = plan.order.iter().map(|number| definition(plan, *number)).collect();
    let extensions: Vec<Extension> = (10..).zip(&plan.extensions).map(|(source, (class, own, shared))| Extension { class: at(class.checked_rem(plan.classes.len()).unwrap()), methods: methods(source, 0, own), class_methods: methods(source, 1, shared) }).collect();
    Runtime::new(&definitions, &extensions).unwrap()
}

/// クラス `number` 一つが持つ実装: 後のカテゴリから先に、次にクラス自身。
fn held(plan: &Plan, number: usize, list: usize, name: usize) -> Option<u64> {
    for (source, (class, own, shared)) in (10_usize..).zip(&plan.extensions).rev_order() {
        let names = if list == 0 { own } else { shared };
        if class.checked_rem(plan.classes.len()) == Some(number) && names.contains(&name) {
            return Some(imp(source, list, name));
        }
    }
    let shape = &plan.classes[number];
    let names = if list == 0 { &shape.methods } else { &shape.class_methods };
    names.contains(&name).then(|| imp(number, list, name))
}

trait Backwards: Iterator + Sized {
    fn rev_order(self) -> std::iter::Rev<std::vec::IntoIter<Self::Item>> {
        self.collect::<Vec<_>>().into_iter().rev()
    }
}

impl<I: Iterator> Backwards for I {}

fn lineage(plan: &Plan, number: usize) -> Vec<usize> {
    std::iter::successors(Some(number), |number| parent(plan, *number)).collect()
}

fn instance(plan: &Plan, number: usize, name: usize) -> Option<u64> {
    lineage(plan, number).into_iter().find_map(|number| held(plan, number, 0, name))
}

fn class(plan: &Plan, number: usize, name: usize) -> Option<u64> {
    lineage(plan, number).into_iter().find_map(|number| held(plan, number, 1, name)).or_else(|| held(plan, 0, 0, name))
}

fn plan() -> impl Strategy<Value = Plan> {
    let names = || prop::collection::vec(0..NAMES.len(), 0..3);
    let shape = (any::<usize>(), names(), names(), 0_u32..40, prop::collection::vec(0_u32..4, 0..4)).prop_map(|(parent, methods, class_methods, assumed, ivars)| Shape { parent, methods, class_methods, assumed, ivars });
    let classes = prop::collection::vec(shape, 1..6);
    let extensions = prop::collection::vec((any::<usize>(), names(), names()), 0..4);
    (classes, extensions).prop_flat_map(|(classes, extensions)| {
        let order = Just((0..classes.len()).collect::<Vec<_>>()).prop_shuffle();
        (Just(classes), Just(extensions), order).prop_map(|(classes, extensions, order)| Plan { classes, extensions, order })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn lookup_and_layout_match_the_model(plan in plan()) {
        let (runtime, slides) = register(&plan);
        for number in 0..plan.classes.len() {
            for (index, name) in NAMES.iter().enumerate() {
                let name = name.as_bytes();
                prop_assert_eq!(runtime.lookup(at(number), name), instance(&plan, number, index));
                prop_assert_eq!(runtime.declared(at(number), name).map(|(imp, _)| imp), instance(&plan, number, index));
                if let Some((_, above)) = runtime.declared(at(number), name) {
                    let holder = lineage(&plan, number).into_iter().find(|number| held(&plan, *number, 0, index).is_some()).unwrap();
                    prop_assert_eq!(above, parent(&plan, holder).map(at));
                }
                prop_assert_eq!(runtime.lookup(meta(number), name), class(&plan, number, index));
                let above = parent(&plan, number);
                prop_assert_eq!(runtime.lookup_super(at(number), name), above.and_then(|above| instance(&plan, above, index)));
                let expected = match above {
                    Some(above) => class(&plan, above, index),
                    None => instance(&plan, number, index),
                };
                prop_assert_eq!(runtime.lookup_super(meta(number), name), expected);
                // 受け手の無いメッセージの行は、名前の前に、クラスへ送ったなら `+`、インスタンスへなら `-` を付ける。
                for (isa, sign, kind) in [(at(number), '-', "instance"), (meta(number), '+', "class")] {
                    let line = runtime.unrecognized(&Unrecognized { process: 7, isa, receiver: isa, selector: name }).unwrap();
                    let head = format!("objc[7]: {sign}[C{number} {}]: unrecognized selector sent to {kind} {isa:#x} (", NAMES[index]);
                    prop_assert!(line.starts_with(head.as_bytes()) && line.ends_with(b")\n"));
                }
            }
            prop_assert!(runtime.is_class(at(number)));
            prop_assert!(!runtime.is_class(meta(number)));
            prop_assert_eq!(runtime.class_of(at(number)), Some(at(number)));
            prop_assert_eq!(runtime.class_of(meta(number)), Some(at(number)));
            prop_assert_eq!(runtime.meta(at(number)), Some(meta(number)));
            let named = definition(&plan, number);
            prop_assert_eq!(runtime.name(at(number)), named.name.as_slice());
            prop_assert_eq!(runtime.named(&named.name).map(|found| runtime.name(found)), Some(named.name.as_slice()));

            // インスタンス変数は、揃っていて、上のクラスより後ろで、大きさの中
            let definition = definition(&plan, number);
            let size = runtime.instance_size(at(number)).unwrap();
            let above = parent(&plan, number).map_or(0, |above| runtime.instance_size(at(above)).unwrap());
            prop_assert!(size >= definition.instance_size);
            for ivar in &definition.ivars {
                let moved = slides.iter().find(|slide| slide.slot == ivar.slot).map_or(ivar.offset, |slide| slide.offset);
                prop_assert!(moved >= above);
                prop_assert_eq!(moved.checked_rem(1 << ivar.alignment), Some(0));
                prop_assert!(moved.saturating_add(1 << ivar.alignment) <= size);
                // ずれる量はクラスの中で同じ
                prop_assert_eq!(moved.saturating_sub(ivar.offset), size.saturating_sub(definition.instance_size));
            }
            // 名前で引くと、自分から上へ辿って最初の、同じ名前の中では先のインスタンス変数の位置
            for name in ["_v0", "_v1", "_v2"] {
                let expected = lineage(&plan, number).into_iter().find_map(|number| {
                    let held = self::definition(&plan, number);
                    let ivar = held.ivars.iter().find(|ivar| ivar.name == name.as_bytes())?;
                    Some(slides.iter().find(|slide| slide.slot == ivar.slot).map_or(ivar.offset, |slide| slide.offset))
                });
                prop_assert_eq!(runtime.ivar(at(number), name.as_bytes()), expected);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn reflection_matches_the_model(plan in plan()) {
        let (mut runtime, _) = register(&plan);
        for number in 0..plan.classes.len() {
            let line = lineage(&plan, number);
            let (class, meta) = (at(number), meta(number));
            prop_assert!(!runtime.is_meta(class) && runtime.is_meta(meta));
            let plan_name = format!("C{number}");
            prop_assert_eq!(runtime.class_name(meta), Some(plan_name.as_bytes()));
            prop_assert_eq!(runtime.class_name(class), runtime.class_name(meta));
            prop_assert_eq!(runtime.superclass(class), Ok(parent(&plan, number).map(at)));
            prop_assert_eq!(runtime.superclass(meta), Ok(Some(parent(&plan, number).map_or(class, self::meta))));
            prop_assert_eq!(runtime.isa(class), Some(meta));
            prop_assert_eq!(runtime.isa(meta), Some(self::meta(0)));
            let size = u64::from(runtime.instance_size(class).unwrap()).next_multiple_of(8);
            prop_assert_eq!(runtime.aligned_size(class), Some(size));
            prop_assert_eq!(runtime.aligned_size(meta), Some(40));
            prop_assert_eq!(runtime.own_table(meta), Some(Declared { class, side: Side::Class }));
            for other in 0..plan.classes.len() {
                prop_assert_eq!(runtime.inherits_any(class, &[at(other)]), line.contains(&other));
            }
            for (index, name) in NAMES.iter().enumerate() {
                let name = name.as_bytes();
                for isa in [class, meta] {
                    let found = runtime.declaring(isa, name);
                    prop_assert_eq!(found.and_then(|place| runtime.declared_at(place, name)), runtime.lookup(isa, name));
                }
                prop_assert_eq!(runtime.declared_at(Declared { class, side: Side::Instance }, name), held(&plan, number, 0, index));
                prop_assert_eq!(runtime.declared_at(Declared { class, side: Side::Class }, name), held(&plan, number, 1, index));
            }
            for name in ["_v0", "_v1", "_v2"] {
                let found = runtime.variable(class, name.as_bytes()).map(|slot| runtime.variable_at(slot).map(|(name, offset)| (name.to_vec(), offset)));
                prop_assert_eq!(found, runtime.ivar(class, name.as_bytes()).map(|offset| Some((name.as_bytes().to_vec(), offset))));
            }
        }
        prop_assert!(documented_by_root(b"description"));
        let place = Declared { class: at(0), side: Side::Instance };
        let before = runtime.declared_at(place, b"run");
        prop_assert_eq!(runtime.replace(place, b"run", 5), Ok(before));
        prop_assert_eq!(runtime.declared_at(place, b"run"), Some(5));
        prop_assert_eq!(runtime.replace(Declared { class: 1, side: Side::Class }, b"run", 5), Err(super::Unregistered));
    }
}

#[test]
fn a_broken_table_is_refused() {
    let class = |at: u64, superclass: Option<u64>| Definition { at, meta: at.saturating_add(1), superclass, instance_size: 8, ..Definition::default() };
    let refused = |classes: &[Definition], extensions: &[Extension]| Runtime::new(classes, extensions).err();
    assert_eq!(refused(&[class(2, Some(4))], &[]), Some(Unloadable::Superclass(2)));
    assert!(matches!(refused(&[class(2, Some(4)), class(4, Some(2))], &[]), Some(Unloadable::Cycle(_))));
    assert_eq!(refused(&[class(2, None), class(2, None)], &[]), Some(Unloadable::Duplicate(2)));
    assert_eq!(refused(&[class(2, None), class(3, None)], &[]), Some(Unloadable::Duplicate(3)));
    assert_eq!(refused(&[class(2, None)], &[Extension { class: 6, ..Extension::default() }]), Some(Unloadable::Extended(6)));
    let huge = Definition { instance_size: u32::MAX, ..class(2, None) };
    let child = Definition { instance_size: 16, instance_start: 8, ..class(4, Some(2)) };
    assert_eq!(refused(&[huge, child], &[]), Some(Unloadable::Size(4)));
}

/// objc4 の `objc_defaultForwardHandler` の行。メタクラスが受けるなら `+`、登録していない `isa` には無い。
#[test]
fn an_unknown_selector_is_reported_as_objc4_does() {
    let root = Definition { at: 0x10, meta: 0x20, name: b"Root".to_vec(), instance_size: 8, ..Definition::default() };
    let (runtime, _) = Runtime::new(&[root], &[]).unwrap();
    let line = |isa| runtime.unrecognized(&Unrecognized { process: 7, isa, receiver: 0x1234, selector: b"fly:" }).map(|line| String::from_utf8(line).unwrap());
    assert_eq!(line(0x10), Some("objc[7]: -[Root fly:]: unrecognized selector sent to instance 0x1234 (no message forward handler is installed)\n".to_owned()));
    assert_eq!(line(0x20), Some("objc[7]: +[Root fly:]: unrecognized selector sent to class 0x1234 (no message forward handler is installed)\n".to_owned()));
    assert_eq!(line(0x30), None);
}
