//! WMF のバイト列を受ける条件の性質。

use proptest::prelude::*;

use super::*;
use crate::dc::Hgdi;
use crate::metafile::making::Files;
use crate::state::Surface;
use crate::metafile::Recording;
use sake_ordered::BTreeMap;
use sake_kernel32_core::handles::FileKey;

/// 足されたメタファイルを覚える表。
#[derive(Default)]
pub(crate) struct Added(pub(crate) Vec<Metafile>);

impl Files for Added {
    fn is_object(&self, _: Hgdi) -> bool {
        false
    }

    fn surface(&self, _: Hgdi) -> Option<Surface> {
        None
    }

    fn add_dc(&mut self, _: Recording) -> Option<Hgdi> {
        None
    }

    fn take_dc(&mut self, _: Hgdi, _: Format) -> Option<Vec<u8>> {
        None
    }

    fn add_metafile(&mut self, metafile: Metafile) -> Option<Hgdi> {
        self.0.push(metafile);
        Some(Hgdi(1))
    }

    fn remove_metafile(&mut self, _: Hgdi, _: Format) -> bool {
        false
    }

    fn hold(&mut self, _: Hgdi, _: FileKey) {}

    fn release(&mut self, _: Hgdi) -> Option<FileKey> {
        None
    }
}

/// 見出しと、引数の語を持つレコードの列と、終わり。
fn file(records: &[Vec<u16>]) -> Vec<u8> {
    let mut words = vec![1, 9, 0x0300, 0, 0, 2, 0, 0, 0];
    for args in records.iter().chain([&Vec::new()]) {
        let size = u16::try_from(args.len()).unwrap_or(0).saturating_add(3);
        words.extend([size, 0, u16::from(!args.is_empty())]);
        words.extend(args);
    }
    words.into_iter().flat_map(u16::to_le_bytes).collect()
}

proptest! {
    #[test]
    fn a_whole_file_says_its_size(records in proptest::collection::vec(proptest::collection::vec(1..100_u16, 1..4), 0..4), tail in 0..6_usize) {
        let whole = file(&records);
        let mut bytes = whole.clone();
        bytes.extend(std::iter::repeat_n(7, tail));
        let Shape::Whole(held) = shape(&bytes) else { return Err(TestCaseError::fail("読めない")) };
        prop_assert_eq!(held.len(), whole.len());
        let half = u32::try_from(whole.len() / 2).map_err(|error| TestCaseError::fail(error.to_string()))?;
        let held_size = held.get(6..10).map(<[u8]>::to_vec);
        prop_assert_eq!(held_size, Some(half.to_le_bytes().to_vec()));
    }

    #[test]
    fn a_cut_file_is_not_whole(records in proptest::collection::vec(proptest::collection::vec(1..100_u16, 1..4), 0..4), cut in 1..8_usize) {
        let whole = file(&records);
        let kept = whole.len().saturating_sub(cut);
        let read = shape(whole.get(..kept).unwrap_or(&[]));
        prop_assert!(!matches!(read, Shape::Whole(_)));
    }

    #[test]
    fn a_handle_is_given_only_for_a_kept_file(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        let mut added = Added::default();
        let mut memory: BTreeMap<u32, u8> = (0x1000..).zip(bytes.iter().copied()).collect();
        let lent = Holding { files: &mut added, guest: Guest::sole(&mut memory) };
        let size = u32::try_from(bytes.len()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        if let Ok(answer) = set_meta_file_bits_ex(lent, (DataLength(size), Va::new(0x1000))) {
            prop_assert_eq!(answer.value == 0, added.0.is_empty());
        }
    }

    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        let first = shape(&bytes);
        prop_assert_eq!(shape(&bytes), first);
    }
}
