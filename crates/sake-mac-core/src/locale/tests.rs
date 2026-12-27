use proptest::prelude::*;

use super::{Category, Locale, Name, Part};

proptest! {
    /// 置いた名前は、その分類だけが返し、全部の分類は違うときに六つを繋いで返す。
    #[test]
    fn categories_keep_their_own_name(number in -2..10_i32, names in prop::array::uniform6(any::<bool>())) {
        prop_assert_eq!(Category::from_number(number).is_some(), (0..=6).contains(&number));
        let mut locale = Locale::default();
        for (part, posix) in Part::ALL.into_iter().zip(names) {
            locale.set(part, if posix { Name::Posix } else { Name::C });
            prop_assert_eq!(part.variables()[0], b"LC_ALL");
        }
        for (part, posix) in Part::ALL.into_iter().zip(names) {
            let name = locale.named(Category::One(part));
            prop_assert_eq!(Name::read(&name), Some(if posix { Name::Posix } else { Name::C }));
        }
        let all = locale.named(Category::All);
        let parts: Vec<Vec<u8>> = Part::ALL.into_iter().map(|part| locale.named(Category::One(part))).collect();
        let same = parts.iter().all(|part| *part == all);
        prop_assert!(same || all == parts.join(&b'/'));
    }
}
