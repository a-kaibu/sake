//! Flux の内部の誤りになる守りの検査の試験。

use super::{BORROWED_OPTION, BRACED, CHAINED_FIELD, GUARDED_LITERAL, FIELD, GUARDED_NONE, GUARDED_NONE_FIELDS, GUARDED_NONE_LITERAL, GUARDED_NONE_TUPLE, GUARDED_PAIR, GUARDED_WILD, LITERALS, VARIANTS, check};
use crate::Report;

#[test]
fn guards_are_local_to_one_match_and_receiver() {
    let count = |text: &str| {
        let mut report = Report::new("flux-ice");
        check("sample.rs", text, &mut report);
        report.findings.len()
    };
    assert_eq!(count(FIELD), 1);
    assert_eq!(count(GUARDED_NONE), 1);
    assert_eq!(count(&GUARDED_NONE.replace("None if handle == 0 => 6,", "")), 0);
    assert_eq!(count(&GUARDED_NONE.replace("Some(Object::Section(key, rights)) => key.0 + rights.0,", "Some(found) => found.0,")), 0);
    assert_eq!(count(GUARDED_NONE_FIELDS), 1);
    assert_eq!(count(&GUARDED_NONE_FIELDS.replace("None if released => 0,", "")), 0);
    assert_eq!(count(GUARDED_NONE_LITERAL), 1);
    assert_eq!(count(&GUARDED_NONE_LITERAL.replace("None if named => 1,", "")), 0);
    assert_eq!(count(&GUARDED_NONE_LITERAL.replace("Some(0) => 2,", "")), 0);
    assert_eq!(count(GUARDED_NONE_TUPLE), 1);
    assert_eq!(count(&GUARDED_NONE_TUPLE.replace("Some((true, DcKind::Own))", "Some(given)")), 0);
    assert_eq!(count(BORROWED_OPTION), 1);
    assert_eq!(count(&BORROWED_OPTION.replace("&mut Option<Handle>", "&Option<Handle>")), 0);
    assert_eq!(count("fn ok(handed: &mut Handed) -> &mut Option<Handle> { &mut handed.desktop }"), 0);
    assert_eq!(count(VARIANTS), 1);
    assert_eq!(count(GUARDED_LITERAL), 1);
    assert_eq!(count(&GUARDED_LITERAL.replace(" if !strict", "")), 0);
    assert_eq!(count(&GUARDED_LITERAL.replace("b'-' | b'_'", "mark")), 0);
    assert_eq!(count(&FIELD.replace("b.active", "other.active")), 0);
    assert_eq!(count(&FIELD.replace("b.advance", "other.advance")), 0);
    assert_eq!(count(&VARIANTS.replace("Dib(..) if mono", "Dib(..) if flag")), 0);
    assert_eq!(count(&VARIANTS.replace("Brush::Dib", "Other::Dib")), 0);
    assert_eq!(count("fn ok() { match b { B::A(..) if mono => (), B::A(x) => a(x) } match b { B::B(..) if mono => (), B::B(x) => b(x) } }"), 0);
    assert_eq!(count("fn ok() { match b { B::A(x) => if mono { a(x) }, B::B(y) => if mono { b(y) } } }"), 0);
    assert_eq!(count("fn ok() { /* match b.x { Some(x) if b.y => b.f(x), _ => 0 } */ }"), 0);
    assert_eq!(count(LITERALS), 1);
    assert_eq!(count(&LITERALS.replace(" if plain", "")), 0);
    assert_eq!(count(&LITERALS.replace("in_combo: true, multiline: false", "..")), 0);
    assert_eq!(count(GUARDED_WILD), 1);
    assert_eq!(count(&GUARDED_WILD.replace("_ if !existed => 1,", "")), 0);
    assert_eq!(count(&GUARDED_WILD.replace("Some(length) if always => emptied(length),", "")), 0);
    assert_eq!(count(GUARDED_PAIR), 1);
    assert_eq!(count(&GUARDED_PAIR.replace("(focus, first) if focus == first => None,", "")), 0);
    assert_eq!(count(&GUARDED_PAIR.replace(" if focus.0 != 0", "")), 0);
    assert_eq!(count(CHAINED_FIELD), 1);
    assert_eq!(count(&CHAINED_FIELD.replace(" && coming.0 == hwnd.0", "")), 0);
    assert_eq!(count(&CHAINED_FIELD.replace("= self.coming", "= coming")), 0);
    assert_eq!(count(&CHAINED_FIELD.replace("self.replace(self.focused, None)", "replace(coming)")), 0);
    assert_eq!(count(BRACED), 1);
    assert_eq!(count(&BRACED.replace("Effect::XmmLoad { .. } | ", "")), 0);
    assert_eq!(count("fn bad() { match (k, r) { (K::A { .. } | K::B { .. }, true) if f() => 1, (K::A { .. } | K::B { .. }, true) => 2 } }"), 1);
    assert_eq!(count("fn ok() { match e { E::A { x } => if x { 1 } else { 2 }, E::B { .. } => 3 } }"), 0);
    assert_eq!(count("fn ok() { match e { E::A { x } if x => 1, E::A { .. } | E::B => 2 } }"), 0);
    assert_eq!(count("fn ok() { match e { E::A { x: 0 } => 1, E::A { x } if f(x) => 2, E::A { x } => 3 } }"), 0);
}
