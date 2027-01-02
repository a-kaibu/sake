//! 資源の書き換え ([`sake_pe::update`]) の性質: どんな操作の列でも、書き直したファイルを読めば同じ表になり、
//! 壊れた入力では止まらない。

use proptest::prelude::*;
use sake_pe::update::{self, ResourceId, Tree};
use kome::{Access, Prot};
use sake_pe::{Key, PageRights, Slot, add_at, has_shared_section, parse_mapped, rebased, u32_at};

/// 資源の節の無い、小さな PE32 (`.text` と `.reloc`)。
fn image() -> Vec<u8> {
    let mut file = vec![0u8; 0x800];
    let mut put = |at: usize, bytes: &[u8]| {
        if let Some(out) = file.get_mut(at..).and_then(|rest| rest.get_mut(..bytes.len())) {
            out.copy_from_slice(bytes);
        }
    };
    put(0, b"MZ");
    put(0x3C, &0x80u32.to_le_bytes());
    put(0x80, b"PE\0\0");
    put(0x84, &0x14Cu16.to_le_bytes());
    put(0x86, &2u16.to_le_bytes());
    put(0x94, &0xE0u16.to_le_bytes());
    put(0x98, &0x10Bu16.to_le_bytes());
    for (at, value) in [(0xA0, 0x200u32), (0xB8, 0x1000), (0xBC, 0x200), (0xD0, 0x3000), (0xD4, 0x400), (0xF4, 16)] {
        put(at, &value.to_le_bytes());
    }
    put(0x98 + 96 + 40, &0x2000u32.to_le_bytes());
    // .text と .reloc の節の見出し: 名前、大きさと番地と生の大きさと生の位置。
    for (at, name, fields) in [(0x178, b".text\0\0\0", [0x10u32, 0x1000, 0x200, 0x400]), (0x1A0, b".reloc\0\0", [0x0C, 0x2000, 0x200, 0x600])] {
        put(at, name);
        for (index, value) in fields.iter().enumerate() {
            put(at.wrapping_add(8).wrapping_add(index.wrapping_mul(4)), &value.to_le_bytes());
        }
    }
    file
}

/// [`image`] の `.text` の先頭に番地 `value` を置いて再配置の場所にし、節の印を `flags` にしたもの。
fn relocated(flags: u32, value: u32) -> Vec<u8> {
    let mut file = image();
    for (at, word) in [(0x98 + 96 + 44, 12), (0x178 + 36, flags), (0x400, value), (0x600, 0x1000), (0x604, 12), (0x608, 0x3000)] {
        if let Some(out) = file.get_mut(at..).and_then(|rest| rest.get_mut(..4)) {
            out.copy_from_slice(&u32::to_le_bytes(word));
        }
    }
    file
}

fn key() -> impl Strategy<Value = Key> {
    prop_oneof![(1u16..6).prop_map(Key::Id), prop::collection::vec(0x41u16..0x45, 0..3).prop_map(Key::Name)]
}

fn id() -> impl Strategy<Value = ResourceId> {
    (key(), key(), 0x409u16..0x40C).prop_map(|(kind, name, language)| ResourceId { kind, name, language })
}

#[derive(Clone, Debug)]
enum Step {
    Set(ResourceId, Vec<u8>),
    Delete(ResourceId),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![(id(), prop::collection::vec(any::<u8>(), 0..0x900)).prop_map(|(id, data)| Step::Set(id, data)), id().prop_map(Step::Delete)]
}

proptest! {
    /// 四つのバイトが全て中に在る時だけ、低い桁から並ぶ数を読む。
    #[test]
    fn a_word_is_read_only_when_it_is_whole(bytes in prop::collection::vec(any::<u8>(), 0..9), at in prop_oneof![0..12usize, (usize::MAX - 5)..=usize::MAX]) {
        let four: Vec<u32> = bytes.iter().skip(at).take(4).map(|byte| u32::from(*byte)).collect();
        prop_assert_eq!(u32_at(&bytes, at), if let [a, b, c, d] = four[..] { Some(a | b << 8 | c << 16 | d << 24) } else { None });
    }

    #[test]
    fn a_rewritten_file_reads_back_as_the_same_tree(rounds in prop::collection::vec(prop::collection::vec(step(), 0..6), 1..4)) {
        let mut file = image();
        let mut tree = Tree::default();
        for steps in rounds {
            for step in steps {
                match step {
                    Step::Set(id, data) => tree.set(id, data),
                    Step::Delete(id) => {
                        let had = tree.all().iter().any(|(each, _)| *each == id);
                        prop_assert_eq!(tree.delete(&id), had);
                    }
                }
            }
            file = update::rewrite(&file, &tree).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
            let read = update::read(&file).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
            prop_assert_eq!(&read, &tree);
            let again = update::rewrite(&file, &tree).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
            prop_assert_eq!(again, file.clone());
        }
    }

    /// データとして読む資源の在りかは、ファイルのその位置に書いた内容を指す。
    #[test]
    fn datafile_resources_point_at_the_written_bytes(sets in prop::collection::vec((id(), prop::collection::vec(any::<u8>(), 0..0x900)), 1..6)) {
        let mut tree = Tree::default();
        for (id, data) in sets {
            tree.set(id, data);
        }
        let file = update::rewrite(&image(), &tree).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let resources = sake_pe::datafile_resources(&file).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let resources = resources.ok_or_else(|| TestCaseError::fail("資源が無い"))?;
        for (id, data) in tree.all() {
            let found = resources.languages(&id.kind, &id.name).iter().find(|found| found.language == id.language);
            let bytes = found.and_then(|found| file.get(usize::try_from(found.rva).ok()?..)?.get(..usize::try_from(found.size).ok()?));
            prop_assert_eq!(bytes, Some(data));
        }
    }

    #[test]
    fn a_damaged_file_never_stops_the_rewriting(at in 0usize..0x800, byte in any::<u8>(), len in 0usize..0x800) {
        let mut file = image();
        if let Some(slot) = file.get_mut(at) {
            *slot = byte;
        }
        file.truncate(len.max(at.min(0x800)));
        let mut tree = Tree::default();
        tree.set(ResourceId { kind: Key::Id(10), name: Key::Id(1), language: 0x409 }, vec![1, 2, 3]);
        let _ignored = update::rewrite(&file, &tree);
        let _ignored = update::read(&file);
    }
}

proptest! {
    /// 置き直した内容は、再配置の番地と見出しの ImageBase が基底の差だけ動く。
    #[test]
    fn a_rebased_image_moves_its_addresses_and_base(value in any::<u32>(), granule in 1u32..0x7000) {
        let base = granule << 16;
        let parsed = parse_mapped::<u32>(&relocated(0x6000_0020, value)).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let (contents, _) = rebased(parsed, base).ok_or_else(|| TestCaseError::fail("置き直せない"))?;
        prop_assert_eq!(u32_at(&contents, 0x1000), Some(value.wrapping_add(base)));
        prop_assert_eq!(u32_at(&contents, 0xB4), Some(base));
    }

    /// 共有の印のある節があれば真。
    #[test]
    fn shared_sections_are_seen(flags in any::<u32>()) {
        prop_assert_eq!(has_shared_section(&relocated(flags, 0)), Some(flags & 0x1000_0000 != 0));
    }

    /// 足すのは指した幅だけで、内容の外なら何も変えない。
    #[test]
    fn adding_changes_only_the_named_bytes(mut contents in prop::collection::vec(any::<u8>(), 0..32), at in 0u32..40, bytes in prop::sample::select(vec![4u32, 8]), delta in any::<u64>()) {
        let before = contents.clone();
        let done = add_at(&mut contents, Slot { at, bytes }, delta);
        let (start, end) = (usize::try_from(at).unwrap_or(usize::MAX), usize::try_from(at.saturating_add(bytes)).unwrap_or(usize::MAX));
        prop_assert_eq!(done.is_some(), end <= before.len());
        for (index, (old, new)) in before.iter().zip(&contents).enumerate() {
            if done.is_none() || index < start || index >= end {
                prop_assert_eq!(old, new);
            }
        }
    }

    /// 節の権限は、読み・書き・実行の組として保てる。
    #[test]
    fn page_rights_keep_the_protection(read: bool, write: bool, execute: bool) {
        let prot = PageRights { read, write, execute }.prot();
        prop_assert_eq!([prot.allows(Access::Read), prot.allows(Access::Write), prot.allows(Access::Execute)], [read, write, execute]);
        prop_assert_eq!(PageRights::of(prot).prot(), prot);
        let none = PageRights { read: false, write: false, execute: false };
        prop_assert_eq!(PageRights::of(Prot::NONE), none);
    }
}
