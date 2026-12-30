//! 画像の情報の関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Capacity, Hinstance};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::calls::outside::{Ansi, Text, Unopened, Wide};

/// 画像を置く番地と、情報を書く番地。
const DATA: u32 = 0x2000;
const INFO: u32 = 0x3000;
/// D3DXIMAGE_INFO のバイト数。
const INFO_BYTES: u32 = 28;

/// 幅 `width`・高さ `height` の 32 ビットの DIB (見出しと画素)。
fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [40, width, height, 0x0020_0001, 0, 0, 0, 0, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let pixels = width.saturating_mul(height).saturating_mul(4);
    bytes.resize(bytes.len().saturating_add(host_len(pixels)), 0x7F);
    bytes
}

fn world(data: &[u8]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (INFO..INFO.saturating_add(INFO_BYTES)).map(|at| (at, 0xCC)).collect();
    memory.extend((DATA..).zip(data.iter().copied()));
    memory
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    let mut bytes = [0; 4];
    for (to, from) in bytes.iter_mut().zip(at..) {
        *to = memory.get(&from).copied().unwrap_or(0);
    }
    u32::from_le_bytes(bytes)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn the_information_is_written_only_for_a_readable_picture(width in 1u32..6, height in 1u32..6, junk in 1u8..) {
        let data = picture(width, height);
        let size = Capacity(u32::try_from(data.len()).unwrap_or(0));
        let mut memory = world(&data);
        let answered = image_info_in_memory(Guest::sole(&mut memory), (Va::new(DATA), size, Va::new(INFO)));
        prop_assert_eq!(answered, Ok(Answer::new(OK)));
        prop_assert_eq!((word(&memory, INFO), word(&memory, INFO.saturating_add(4))), (width, height));
        for (data, size) in [(0, size), (DATA, Capacity(0))] {
            let refused = image_info_in_memory(Guest::sole(&mut memory), (Va::new(data), size, Va::new(INFO)));
            prop_assert_eq!(refused, Ok(Answer::new(INVALIDCALL)));
        }
        let mut memory = world(&[junk, 0, 0, 0]);
        let broken = image_info_in_memory(Guest::sole(&mut memory), (Va::new(DATA), Capacity(4), Va::new(INFO)));
        prop_assert_eq!(broken, Ok(Answer::new(INVALIDDATA)));
        prop_assert_eq!(word(&memory, INFO), 0xCCCC_CCCC);
        let unasked = image_info_in_memory(Guest::sole(&mut memory), (Va::new(DATA), Capacity(4), Va::new(0)));
        prop_assert_eq!(unasked, Ok(Answer::new(OK)));
    }

    #[test]
    fn a_file_is_asked_for_and_answered(path in 1u32.., width in 1u32..6, height in 1u32..6) {
        let mut memory = world(&[]);
        let none = FileInfo::<Ansi>::start(Guest::sole(&mut memory), (Va::new(0), Va::new(INFO)));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDCALL)));
        let asked = FileInfo::<Wide>::start(Guest::sole(&mut memory), (Va::new(path), Va::new(INFO)));
        let Ok(Step::Ask(Need::Read(text), next)) = asked else { return Err(TestCaseError::fail("読み込みを頼まない")) };
        prop_assert_eq!(text, Text::Wide(Va::new(path)));
        let reply = Returned { value: 0, blocks: vec![picture(width, height)] };
        let read = FileInfo::<Wide>::resume(Guest::sole(&mut memory), next, reply);
        prop_assert!(matches!(read, Ok(Step::Done(answer)) if answer == Answer::new(OK)));
        prop_assert_eq!(word(&memory, INFO), width);
        let missing = Returned { value: Unopened::Missing.code(), blocks: Vec::new() };
        let failed = FileInfo::<Wide>::resume(Guest::sole(&mut memory), next, missing);
        prop_assert!(matches!(failed, Ok(Step::Done(answer)) if answer == Unopened::Missing.answer()));
    }

    #[test]
    fn a_resource_is_looked_up_and_read(module in any::<u32>(), name in any::<u32>(), width in 1u32..6) {
        let data = picture(width, 2);
        let size = u32::try_from(data.len()).unwrap_or(0);
        let mut memory = world(&data);
        let asked = ResourceInfo::<Ansi>::start(Guest::sole(&mut memory), (Hinstance(module), Va::new(name), Va::new(INFO)));
        let Ok(Step::Ask(need, next)) = asked else { return Err(TestCaseError::fail("資源を引かない")) };
        prop_assert_eq!(need, Need::Resource { module, name: Text::Ansi(Va::new(name)) });
        let none = ResourceInfo::<Ansi>::resume(Guest::sole(&mut memory), next, Returned { value: 0, blocks: Vec::new() });
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDDATA)));
        let reply = Returned { value: DATA, blocks: vec![size.to_le_bytes().to_vec()] };
        let read = ResourceInfo::<Ansi>::resume(Guest::sole(&mut memory), next, reply);
        prop_assert!(matches!(read, Ok(Step::Done(answer)) if answer == Answer::new(OK)));
        prop_assert_eq!(word(&memory, INFO), width);
    }
}
