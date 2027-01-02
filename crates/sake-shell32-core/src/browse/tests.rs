use super::template::{STATUS_ID, TITLE_ID, template};
use super::{Classic, Entry, Refused, Request, children, classic, controls, request};
use proptest::prelude::*;

fn upper(unit: u16) -> u16 {
    u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_uppercase()))
}

fn entry() -> impl Strategy<Value = Entry> {
    ("[a-zA-Z_]{1,6}", any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(name, folder, hidden, system, subfolders)| Entry {
        name: name.encode_utf16().collect(),
        folder,
        hidden,
        system,
        subfolders,
    })
}

#[test]
fn the_probed_folder_is_listed_as_windows_listed_it() {
    let make = |name: &str, folder: bool, hidden: bool| Entry { name: name.encode_utf16().collect(), folder, hidden, system: false, subfolders: false };
    let entries = [make("z.txt", false, false), make("b", true, false), make("_x", true, false), make("a10", true, false), make("A", true, false), make("dot.dir", true, false), make("h.txt", false, true), make("a2", true, false), make("c.zip", false, false)];
    let listed = children(&entries, true, upper).unwrap();
    let texts: Vec<Vec<u16>> = listed.iter().map(|child| child.text.clone()).collect();
    let measured: Vec<Vec<u16>> = ["A", "a10", "a2", "b", "dot.dir", "_x", "c", "z"].iter().map(|name| name.encode_utf16().collect()).collect();
    assert_eq!(texts, measured);
}

#[test]
fn the_template_holds_four_children() {
    let bytes = template(Classic { files: false, status: true }, &[u16::from(b'a')]);
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    assert_eq!(word(8), 4);
    for id in [TITLE_ID, STATUS_ID, 1, 2] {
        assert!(bytes.windows(2).any(|pair| pair == id.to_le_bytes()));
    }
}

proptest! {
    #[test]
    fn the_template_keeps_the_title(title in proptest::collection::vec(1_u16..0x80, 0..16), files: bool, status: bool) {
        let bytes = template(Classic { files, status }, &title);
        let mut wanted: Vec<u8> = title.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        wanted.extend([0, 0]);
        prop_assert!(bytes.windows(wanted.len()).any(|found| found == wanted));
    }

    #[test]
    fn folders_lead_and_names_rise(entries in prop::collection::vec(entry(), 0..12), files: bool) {
        let listed = children(&entries, files, upper).unwrap();
        let keys: Vec<(bool, Vec<u16>)> = listed.iter().map(|child| (!child.folder, child.name.iter().map(|&unit| upper(unit)).collect())).collect();
        let sorted = keys.is_sorted();
        prop_assert!(sorted);
        let shown = entries.iter().filter(|entry| !entry.hidden && !entry.system && (entry.folder || files)).count();
        prop_assert_eq!(listed.len(), shown);
    }

    #[test]
    fn the_flags_choose_the_parts(flags: u32) {
        match classic(flags) {
            Ok(found) => {
                prop_assert_eq!(found.files, flags & 0x4000 != 0);
                prop_assert_eq!(found.status, flags & 4 != 0);
                prop_assert_eq!(flags & !0x4005, 0);
            }
            Err(Refused(other)) => prop_assert_eq!(other, flags & !0x4005),
        }
    }

    #[test]
    fn the_controls_stay_inside(files: bool, status: bool) {
        let found = controls(Classic { files, status });
        for rect in [found.title, found.status, found.tree, found.ok, found.cancel] {
            prop_assert!(rect.x >= 0 && rect.y >= 0 && rect.x.saturating_add(rect.width) <= found.client.width && rect.y.saturating_add(rect.height) <= found.client.height);
        }
        prop_assert!(found.tree.y >= found.title.y.saturating_add(found.title.height));
        prop_assert!(found.tree.y.saturating_add(found.tree.height) <= found.ok.y);
    }

    #[test]
    fn the_two_widths_ask_the_same(message: u32) {
        let pair = match request(message) {
            Some(Request::StatusText { encoding }) => Some(encoding.pick(message.saturating_add(4), message.saturating_sub(4))),
            Some(Request::Select { encoding }) => Some(encoding.pick(message.saturating_add(1), message.saturating_sub(1))),
            _ => None,
        };
        if let Some(other) = pair {
            let same = std::mem::discriminant(&request(message).unwrap()) == std::mem::discriminant(&request(other).unwrap());
            prop_assert!(same);
        }
    }
}
