use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::*;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn upper(unit: u16) -> u16 {
    u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_uppercase()))
}

fn part() -> impl Strategy<Value = Vec<u16>> {
    "[a-zA-Z0-9_]{1,8}(\\.(txt|dat|htm|zip|lnk))?".prop_map(|text| units(&text))
}

fn node() -> impl Strategy<Value = Item> {
    proptest::collection::vec(part(), 1..5).prop_map(Item::Node)
}

#[test]
fn names_are_read_as_windows_reads_them() {
    let below = |parts: &[&str]| Parsed::Below(parts.iter().map(|part| units(part)).collect());
    assert_eq!(parse(&units("")), Parsed::Computer);
    assert_eq!(parse(&units("::{20d04fe0-3aea-1069-a2d8-08002b30309d}")), Parsed::Computer);
    assert_eq!(parse(&units("C:")), Parsed::Drive);
    assert_eq!(parse(&units("c:\\")), Parsed::Drive);
    assert_eq!(parse(&units("C:\\a\\b.\\")), below(&["a", "b"]));
    assert_eq!(parse(&units("Q:\\x")), Parsed::NoDrive);
    assert_eq!(parse(&units("C:/a")), Parsed::Malformed(WinError::NO_TOKEN));
    assert_eq!(parse(&units("C:\\a\\..\\b")), Parsed::Malformed(WinError::MORE_DATA));
    assert_eq!(parse(&units("C:\\a*b")), Parsed::Malformed(WinError::MORE_DATA));
    assert_eq!(parse(&units("http://x")), Parsed::Unmeasured);
    assert_eq!(parse(&units("a\\b")), Parsed::Relative { nested: true, parts: vec![units("a"), units("b")] });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn any_name_is_read(name in proptest::collection::vec(prop_oneof![0x20..0x7Fu16, any::<u16>()], 0..40)) {
        prop_assert!(parse(&name) != Parsed::Computer || name.is_empty() || name.len() == parse::COMPUTER.len());
    }

    #[test]
    fn a_built_path_parses_back(parts in proptest::collection::vec("[a-zA-Z0-9_]{1,8}", 1..6)) {
        let text = format!("C:\\{}", parts.join("\\"));
        prop_assert_eq!(parse(&units(&text)), Parsed::Below(parts.iter().map(|part| units(part)).collect()));
    }

    #[test]
    fn parents_climb_to_the_desktop(item in node()) {
        let mut current = item.clone();
        let mut steps = 0usize;
        while let Some(parent) = current.parent() {
            current = parent;
            steps = steps.saturating_add(1);
        }
        let Item::Node(parts) = item else { return Ok(()) };
        prop_assert_eq!(current, Item::Desktop);
        prop_assert_eq!(steps, parts.len().saturating_add(2));
    }

    #[test]
    fn a_name_keeps_its_stem(item in node(), folder in any::<bool>(), value in 0usize..12) {
        let forms = [0, 0x8001_8001, 0x8002_8000, 0x8003_1001, 0x8004_C000, 0x8005_8000, 0x8006_8000, 0x8007_C001, 0x8008_0001, 0x8009_4001, 1, 2];
        let Some(form) = forms.get(value).copied().and_then(Form::of) else { return Ok(()) };
        let shown = display_name(&item, folder, &[], form);
        let Item::Node(parts) = &item else { return Ok(()) };
        let Some(last) = parts.last() else { return Ok(()) };
        match shown {
            Ok(shown) if matches!(form, Form::AbsoluteParsing | Form::AbsoluteEditing | Form::FileSystem) => prop_assert!(shown.ends_with(last.as_slice())),
            Ok(shown) if form != Form::Url => prop_assert!(last.starts_with(&shown)),
            _ => {}
        }
    }

    #[test]
    fn marks_only_add_bits(item in node(), folder in any::<bool>(), subfolders in any::<bool>(), readonly in any::<bool>(), hidden in any::<bool>(), system in any::<bool>()) {
        let facts = Facts { folder, subfolders, readonly, hidden, system };
        let plain = attributes(&item, Kind::Node(Facts { folder, subfolders, ..Facts::default() }));
        let marked = attributes(&item, Kind::Node(facts));
        if let (Some(plain), Some(marked)) = (plain, marked) {
            prop_assert_eq!(marked & plain, plain);
        }
    }

    #[test]
    fn the_answer_stays_inside_the_mask(full in any::<u32>(), mask in any::<u32>()) {
        let (result, found) = answer(full, Mask(mask));
        prop_assert_eq!(found & !mask, 0);
        prop_assert_eq!(result == S_OK, full & mask == mask);
    }

    #[test]
    fn the_path_order_reverses(left in node(), right in node()) {
        let forward = order(&left, &right, Hint::Path, upper);
        let back = order(&right, &left, Hint::Path, upper).map(|(order, result)| (order.saturating_neg(), result));
        prop_assert_eq!(forward, back);
        prop_assert_eq!(order(&left, &left, Hint::Display, upper), Some((0, S_OK)));
    }
}

proptest! {
    #[test]
    fn a_node_lists_as_its_path(parts in prop::collection::vec("[A-Za-z ]{1,12}", 1..6)) {
        let item = Item::Node(parts.iter().map(|part| part.encode_utf16().collect()).collect());
        let listed = item.id_list();
        let names: Vec<&str> = parts.iter().map(String::as_str).collect();
        prop_assert_eq!(listed, crate::itemlist::encode(&crate::itemlist::items(crate::itemlist::Shown::Under(&names))));
        prop_assert_eq!(Item::Desktop.id_list(), None);
        prop_assert_eq!(Item::Node(vec![vec![0x3042]]).id_list(), None);
    }

    #[test]
    fn a_missing_item_keeps_its_error(nested in any::<bool>(), com in any::<bool>()) {
        let missing = if nested { WinError::PATH_NOT_FOUND } else { WinError::FILE_NOT_FOUND };
        for call in [Call::Parse, Call::Create] {
            prop_assert_eq!(last_error(call, Read::Missing { nested }, com), Some(missing));
            prop_assert_eq!(last_error(call, Read::Malformed(missing), false), Some(WinError::NO_TOKEN));
        }
        prop_assert_eq!(last_error(Call::Parse, Read::Malformed(missing), true), Some(missing));
    }
}
