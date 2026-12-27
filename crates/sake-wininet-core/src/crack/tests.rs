//! 分解と戻し方の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_num::{Absent, OrAbsent as _};

use super::api::{Call, crack_url, scratch_size};
use super::{Mode, Parsed, crack, file_name, in_place, lenient, strict};

/// URL らしい並び: 区切りの字と `%` を多く含む。
fn url() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![
        Just("http"), Just("file"), Just("mailto"), Just("news"), Just("x"), Just("ftp"),
        Just(":"), Just("//"), Just("/"), Just("\\"), Just("@"), Just("?"), Just("#"), Just("["), Just("]"), Just("%"),
        Just("%41"), Just("%00"), Just("%2F"), Just("a"), Just("80"), Just("."), Just(" "), Just("C|"), Just("localhost"),
    ];
    proptest::collection::vec(prop_oneof![8 => word.prop_map(|w| w.as_bytes().to_vec()), 1 => proptest::collection::vec(any::<u8>(), 1..3)], 0..16)
        .prop_map(|parts| parts.concat())
}

fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![Just(Mode::Plain), Just(Mode::Decode), Just(Mode::Escape)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pieces_stay_inside_the_url(url in url(), mode in mode(), extra in any::<bool>()) {
        let Parsed { work, parts } = crack(&url, mode, extra);
        prop_assert_eq!(work.len(), url.len());
        if let Ok(cracked) = parts {
            let pieces = [Some(cracked.scheme), cracked.host, cracked.user, cracked.pass, Some(cracked.path), cracked.extra];
            for piece in pieces.into_iter().flatten() {
                prop_assert!(piece.len <= piece.raw);
                prop_assert!(piece.at.checked_add(piece.raw).is_some_and(|end| end <= url.len()));
            }
        }
    }

    #[test]
    fn a_url_without_extra_wanted_has_none(url in url(), mode in mode()) {
        if let Ok(cracked) = crack(&url, mode, false).parts {
            prop_assert_eq!(cracked.extra, None);
        }
    }

    #[test]
    fn an_unflagged_url_without_percent_is_not_rewritten(url in url()) {
        if !url.contains(&b'%') {
            prop_assert_eq!(crack(&url, Mode::Plain, true).work, url);
        }
    }

    #[test]
    fn escapes_shrink_and_keep_other_units(text in proptest::collection::vec(any::<u8>(), 0..24)) {
        let out = lenient(&text);
        prop_assert!(out.len() <= text.len());
        if !text.contains(&b'%') {
            prop_assert_eq!(out, text);
        }
    }

    #[test]
    fn a_strict_unescape_refuses_broken_escapes_and_zeros(byte in any::<u8>(), tail in "[g-z]{0,3}") {
        let spelled = format!("%{byte:02x}{tail}");
        let want = (byte != 0).then(|| [&[byte], tail.as_bytes()].concat());
        prop_assert_eq!(strict(spelled.as_bytes()), want);
        let broken = format!("%{tail}");
        prop_assert_eq!(strict(broken.as_bytes()), None);
    }

    #[test]
    fn an_in_place_decode_keeps_the_length_and_the_tail(text in proptest::collection::vec(prop_oneof![Just(b'%'), Just(b'4'), Just(b'1'), Just(b'0'), Just(b'z')], 0..16)) {
        let buffer = in_place(&text);
        prop_assert_eq!(buffer.len(), text.len());
        let decoded = lenient(&text);
        let written = decoded.iter().position(|&c| c == 0).absent(Absent::NotFound, decoded.len());
        prop_assert_eq!(buffer.get(..written), decoded.get(..written));
        if let Some(after) = written.checked_add(1) {
            prop_assert_eq!(buffer.get(after..), text.get(after..));
        }
    }

    #[test]
    fn file_names_have_no_forward_slashes_from_the_url(source in "[a-zC:|/.?#\\\\]{0,16}") {
        let units: Vec<u16> = source.encode_utf16().collect();
        if let Some(name) = file_name(&units) {
            prop_assert!(!name.is_empty());
            prop_assert!(!name.contains(&u16::from(b'/')));
            prop_assert!(!name.contains(&u16::from(b'?')));
        }
    }
}

#[test]
fn the_flags_name_a_mode() {
    let modes = [0, 0x1000_0000, 0x8000_0000, 0x9000_0000].map(Mode::of);
    assert_eq!(modes, [Some(Mode::Plain), Some(Mode::Decode), Some(Mode::Escape), Some(Mode::Escape)]);
    for flags in [1, 0x0200_0000, 0x0400_0000, 0x2000_0000, 0x1000_0001, 0x8000_0002] {
        assert_eq!(Mode::of(flags), None);
    }
}

/// URL の置き場所、URL_COMPONENTS の置き場所、部分ごとのバッファの置き場所。
const URL: u32 = 0x1000;
const PARTS: u32 = 0x2000;
const BUFFERS: u32 = 0x3000;

/// `index` 番目の部分のバッファの置き場所。
const fn buffer(index: u32) -> u32 {
    BUFFERS.saturating_add(index.saturating_mul(0x100))
}

/// URL とバッファを持つゲスト。`room` が 0 の部分は求めない、1 はポインタ、他はその文字の数のバッファ。
fn guest_with(url: &str, rooms: [u32; 6]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (URL..URL + 0x100).map(|at| (at, 0)).collect();
    memory.extend((URL..).zip(url.bytes()));
    memory.extend((PARTS..PARTS + 60).map(|at| (at, 0)));
    memory.extend((BUFFERS..BUFFERS + 6 * 0x100).map(|at| (at, 0xee)));
    let mut put = |at: u32, value: u32| memory.extend((at..).zip(value.to_le_bytes()));
    put(PARTS, 60);
    for ((offset, index), room) in [4, 16, 28, 36, 44, 52].into_iter().zip(0..).zip(rooms) {
        let (pointer, length) = match room {
            0 => (0, 0),
            1 => (0, 1),
            room => (buffer(index), room),
        };
        put(PARTS.saturating_add(offset), pointer);
        put(PARTS.saturating_add(offset).saturating_add(4), length);
    }
    memory
}

proptest! {
    /// 失敗しても成功しても、A の関数は URL と構造体とバッファの外を触らず、バッファは言った文字の数を超えて書かない。
    #[test]
    fn a_call_stays_inside_what_the_caller_gave(
        url in "(http|https|ftp|file|news|x|)(:|://|:///)[a-z0-9:@/%?#\\[\\] .]{0,24}",
        rooms in prop::array::uniform6(prop_oneof![Just(0_u32), Just(1), 2_u32..40]),
        flags in prop_oneof![Just(0_u32), Just(0x1000_0000), Just(0x8000_0000)],
    ) {
        let mut memory = guest_with(&url, rooms);
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let call = Call { url: Va::new(URL), length: 0, flags, parts: Va::new(PARTS) };
        let needed = scratch_size(&mut Guest::new(&mut memory, process), call, false);
        let pointed = rooms.contains(&1) && rooms.iter().any(|&room| room >= 2) && flags != 0;
        let size = u32::try_from(url.len()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(needed, Ok(pointed.then(|| size.saturating_add(1))));
        let scratch = pointed.then(|| Va::new(0x5000));
        memory.extend((0x5000..0x5100).map(|at| (at, 0)));
        let before: Vec<u32> = memory.keys().copied().collect();
        let answer = crack_url(Guest::new(&mut memory, process), call, false, scratch);
        prop_assert!(answer.is_ok());
        prop_assert_eq!(memory.keys().copied().collect::<Vec<_>>(), before);
        for (index, room) in (0..6).zip(rooms) {
            let past: Vec<u8> = (buffer(index).saturating_add(room.max(1))..buffer(index).saturating_add(0x100)).filter_map(|at| memory.get(&at).copied()).collect();
            prop_assert!(past.iter().all(|&byte| byte == 0xee));
        }
    }

    /// NULL と W の呼び出しは、呼んだ側の URL の外の入れ物を求めない。NULL は ERROR_INVALID_PARAMETER。
    #[test]
    fn null_and_wide_calls_need_no_scratch(flags in any::<u32>(), wide in any::<bool>()) {
        let mut memory = guest_with("http://h/", [1, 9, 9, 9, 9, 9]);
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let call = Call { url: Va::new(0), length: 0, flags, parts: Va::new(PARTS) };
        prop_assert_eq!(scratch_size(&mut Guest::new(&mut memory, process), call, wide), Ok(None));
        let answer = crack_url(Guest::new(&mut memory, process), call, wide, None);
        prop_assert_eq!(answer.map(|answer| answer.error), Ok(Some(WinError::INVALID_PARAMETER)));
    }
}
