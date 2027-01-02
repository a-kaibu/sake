//! `GdipAddPathString` の引数の確かめの性質。点は guest/gdipaps.golden が確かめる。

use proptest::prelude::*;

use super::*;
use crate::testing::{Mapped, PLACES};

proptest! {
    #[test]
    fn a_null_argument_changes_nothing(handles in any::<[u32; 5]>(), missing in 0usize..4) {
        let [path, text, family, rect, format] = handles.map(|handle| handle.max(1));
        let mut given = [path, text, family, rect];
        given[missing] = 0;
        let [path, text, family, rect] = given;
        let mut memory = Mapped::new(&[7; PLACES]);
        let (mut paths, mut families, mut outlined) = (BTreeMap::new(), BTreeMap::new(), Vec::new());
        let formats = BTreeMap::new();
        let state = State { guest: memory.guest(), paths: &mut paths, formats: &formats, families: &mut families, outlined: &mut outlined, files: &[] };
        let args = (GpPath(path), Va::new(text), DataLength(1), GpFamily(family), EnumNumber(0), Real::ONE, Va::new(rect), GpFormat(format));
        prop_assert_eq!(add_path_string(state, args), Ok(answer(Status::InvalidParameter)));
        prop_assert!(paths.is_empty() && outlined.is_empty());
        prop_assert_eq!(memory, Mapped::new(&[7; PLACES]));
    }
}
