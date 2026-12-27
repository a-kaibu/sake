use proptest::prelude::*;
use sake_kernel32_core::word::Word;

use super::{data, data_size, file_info, file_size, state_at};
use crate::layout::{Field, array};

fn word() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    /// 欄を並べた構造体は、決まった大きさで、読むと同じ値になる。
    #[test]
    fn the_fields_are_read_back(word in word(), dwords in any::<[u32; 7]>(), pointers in any::<[u32; 5]>()) {
        let [size, ui, revocation, choice, action, flags, context] = dwords;
        let [policy, sip, file, state, url] = pointers;
        let written = array(word, &[Field::Record(vec![
            Field::Word(size), Field::Pointer(policy), Field::Pointer(sip), Field::Word(ui), Field::Word(revocation), Field::Word(choice),
            Field::Pointer(file), Field::Word(action), Field::Pointer(state), Field::Pointer(url), Field::Word(flags), Field::Word(context),
        ])]);
        prop_assert_eq!(written.len(), usize::try_from(data_size(word)).unwrap());
        let read = data(word, &written).unwrap();
        prop_assert_eq!([read.size, read.ui, read.revocation, read.choice, read.action, read.flags, read.context], dwords);
        prop_assert_eq!([read.policy, read.sip, read.file, read.state, read.url], pointers.map(u64::from));
        let at = usize::try_from(state_at(word, 0).unwrap()).unwrap();
        prop_assert_eq!(state_at(word, u32::MAX), None);
        prop_assert_eq!(&written[at..][..4], &state.to_le_bytes()[..]);
        prop_assert_eq!(data(word, &written[..written.len().saturating_sub(1)]), None);
    }

    #[test]
    fn the_file_fields_are_read_back(word in word(), values in any::<[u32; 4]>()) {
        let [size, path, handle, subject] = values;
        let written = array(word, &[Field::Record(vec![Field::Word(size), Field::Pointer(path), Field::Pointer(handle), Field::Pointer(subject)])]);
        prop_assert_eq!(written.len(), usize::try_from(file_size(word)).unwrap());
        let read = file_info(word, &written).unwrap();
        prop_assert_eq!((read.size, [read.path, read.handle, read.subject]), (size, [path, handle, subject].map(u64::from)));
    }
}
