use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::Psid;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Naming, convert_sid_to_string_sid_a, convert_sid_to_string_sid_w, convert_string_sid_to_sid_a, convert_string_sid_to_sid_w};

const SID: u32 = 0x100;
const TEXT: u32 = 0x400;
const OUT: u32 = 0x80;

fn naming(machine: &mut SoleHeap) -> Naming<'_> {
    Naming { machine, code_page: CodePage::default() }
}

fn out() -> WordOut {
    WordOut::narrow(Va::new(OUT))
}

fn given(heap: &mut SoleHeap) -> u32 {
    let [block] = heap.guest().words(Va::new(OUT)).unwrap();
    block
}

/// 文字を A 版か W 版の形で [`TEXT`] に置いて読ませる。
fn read_text(heap: &mut SoleHeap, text: &str, wide: bool) -> Result<Answer, Halt> {
    let bytes: Vec<u8> = if wide { text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() } else { [text.as_bytes(), &[0]].concat() };
    heap.guest().write(Va::new(TEXT), &bytes).unwrap();
    let call = if wide { convert_string_sid_to_sid_w } else { convert_string_sid_to_sid_a };
    call(naming(heap), (Va::new(TEXT), out()))
}

proptest! {
    /// 文字にした SID を読み直すと同じ SID になる。A 版と W 版は同じ文字を渡す。
    #[test]
    fn a_sid_goes_through_its_text(authority: [u8; 6], parts in prop::collection::vec(any::<u32>(), 1..16), wide: bool) {
        let mut heap = SoleHeap::new();
        let mut sid = vec![1, u8::try_from(parts.len()).unwrap()];
        sid.extend(authority);
        sid.extend(parts.iter().flat_map(|part| part.to_le_bytes()));
        heap.guest().write(Va::new(SID), &sid).unwrap();
        let done = Ok(Answer::fail(WinError::SUCCESS, 1));
        prop_assert_eq!(convert_sid_to_string_sid_a(naming(&mut heap), (Psid(SID), out())), done);
        let narrow = given(&mut heap);
        let narrow = heap.guest().c_string(Va::new(narrow), 512).unwrap().unwrap();
        prop_assert_eq!(convert_sid_to_string_sid_w(naming(&mut heap), (Psid(SID), out())), done);
        let units = given(&mut heap);
        let units = heap.guest().wide_string(Va::new(units), 512).unwrap().unwrap();
        prop_assert!(narrow.iter().copied().map(u16::from).eq(units));
        prop_assert_eq!(read_text(&mut heap, &String::from_utf8(narrow).unwrap(), wide), done);
        let back = given(&mut heap);
        prop_assert_eq!(heap.blocks.get(&back).copied(), u32::try_from(sid.len()).ok());
        prop_assert_eq!(heap.read(Va::new(back), u32::try_from(sid.len()).unwrap()), sid);
    }

    /// 版が 1 でないか部分の多い SID は、どちらの版でも ERROR_INVALID_SID で、出力先に触れない。
    #[test]
    fn bad_sids_have_no_text(revision: u8, count: u8) {
        prop_assume!(revision != 1 || count > 15);
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(SID), &[revision, count]).unwrap();
        for call in [convert_sid_to_string_sid_a, convert_sid_to_string_sid_w] {
            prop_assert_eq!(call(naming(&mut heap), (Psid(SID), out())), Ok(Answer::fail(WinError::INVALID_SID, 0)));
            prop_assert_eq!(call(naming(&mut heap), (Psid(0), out())), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        prop_assert_eq!(given(&mut heap), 0xCCCC_CCCC);
    }

    /// 読めない文字は触れずに、部分の後に `)` のある文字は NULL を書いて失敗する。512 文字に終わりの無い文字は断る。
    #[test]
    fn bad_texts_have_no_sid(part: u32, wide: bool) {
        let mut heap = SoleHeap::new();
        let failed = Ok(Answer::fail(WinError::INVALID_SID, 0));
        prop_assert_eq!(read_text(&mut heap, "", wide), failed);
        prop_assert_eq!(given(&mut heap), 0xCCCC_CCCC);
        prop_assert_eq!(read_text(&mut heap, &format!("S-1-5-{part})"), wide), failed);
        prop_assert_eq!(given(&mut heap), 0);
        prop_assert!(matches!(read_text(&mut heap, &"1".repeat(512), wide), Err(Halt::Refused(_))));
        prop_assert!(heap.blocks.is_empty());
    }
}
