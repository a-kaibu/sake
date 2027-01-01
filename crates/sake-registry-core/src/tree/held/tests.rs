use sake_ordered::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::class::Class;
use crate::tree::units;

proptest! {
    /// 値の最大の長さは、空でなかった間に持った最大。一つも無くなると 0。
    #[test]
    fn the_longest_value_stays_until_none_is_left(steps in prop::collection::vec(("[a-c]{1,4}", prop::option::of(0..20_usize)), 0..12)) {
        let mut values = Values::default();
        let mut names = BTreeSet::new();
        let (mut name_mark, mut data_mark) = (0, 0);
        for (name, size) in steps {
            if let Some(size) = size {
                values.store(units(&name), Data::Bytes(3, vec![0; size]));
                names.insert(name.clone());
                name_mark = name_mark.max(name.len());
                data_mark = data_mark.max(size);
            } else {
                values.forget(&units(&name));
                names.remove(&name);
                if names.is_empty() {
                    (name_mark, data_mark) = (0, 0);
                }
            }
            prop_assert_eq!((values.len(), values.longest_name(), values.longest_data()), (names.len(), name_mark, data_mark));
        }
    }

    /// 子の名前とクラスの最大の長さも同じ。
    #[test]
    fn the_longest_child_name_stays_until_none_is_left(steps in prop::collection::vec(("[a-c]{1,4}", prop::option::of(0..20_usize)), 0..12)) {
        let mut children = Children::default();
        let mut names = BTreeSet::new();
        let (mut mark, mut class_mark) = (0, 0);
        for (name, class) in steps {
            if let Some(class) = class {
                children.insert(&units(&name), KeyId(1), &Class::new(vec![1; class]).unwrap());
                class_mark = class_mark.max(class);
                names.insert(name.clone());
                mark = mark.max(name.len());
            } else {
                children.forget(&units(&name));
                names.remove(&name);
                if names.is_empty() {
                    (mark, class_mark) = (0, 0);
                }
            }
            prop_assert_eq!((children.len(), children.longest_name(), children.longest_class()), (names.len(), mark, class_mark));
        }
    }
}
