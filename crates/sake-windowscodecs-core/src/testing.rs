//! 試験で共通の、偽のゲストのメモリの読み方。

use std::num::NonZeroU32;
use std::rc::Rc;

use kome::{InstanceId, ProcessId};
use sake_image::File;
use sake_ole32_core::flow::Spot;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use crate::decoder::state::{Decoding, Scanned, Tap};
use crate::guestly::Lent;
use crate::listed::Listed;
use crate::object::calls::State;
use crate::source::Objects;

/// ゲストの源。物の番地に表があり、表の番号ごとの呼び先は [`TARGETS`] から。
pub(crate) const SOURCE: u32 = 0x1000;
const TABLE: u32 = 0x2000;
pub(crate) const TARGETS: u32 = 0x9000;

/// [`SOURCE`] の物と表のあるメモリ。
pub(crate) fn source_memory() -> BTreeMap<u32, u8> {
    let object = (SOURCE..).zip(TABLE.to_le_bytes());
    let table = (0_u32..8).flat_map(|slot| (TABLE.saturating_add(slot.saturating_mul(4))..).zip(TARGETS.saturating_add(slot).to_le_bytes()));
    object.chain(table).collect()
}

/// 1x1 の GIF。
const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

/// `at` からの 1 語の書き先。まだ書いていないことが分かる値で埋める。
pub(crate) fn blank_word(at: u32) -> BTreeMap<u32, u8> {
    (at..at.wrapping_add(4)).map(|at| (at, 0xcc)).collect()
}

/// [`GIF`] を読み終えたデコーダー。
pub(crate) fn decoding() -> Decoding {
    Decoding {
        tap: Tap::Inner(0),
        base: 0,
        data: Rc::from(GIF),
        file: Rc::new(File::read(GIF).unwrap()),
        left: Spot::At(0),
        reader: 0,
        copied: BTreeMap::new(),
        roomy: false,
        shrunk: Vec::new(),
        profiled: false,
        asked: BTreeMap::new(),
        handled: false,
        scanned: Scanned::Upto(1),
        idat: None,
        scan: None,
        animation: None,
    }
}

/// 試験のプロセスから見た `memory`。
pub(crate) fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

/// 物の表と `memory` を貸す状態。
pub(crate) fn holding<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, guest: guest(memory), word: sake_winapi::word::Word::Narrow }
}

/// 初期化の方法に貸す状態。
pub(crate) fn lent<'a>(objects: &'a mut Objects, listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> Lent<'a> {
    Lent { objects, listed, guest: guest(memory), word: sake_winapi::word::Word::Narrow }
}

/// `at` からの `len` バイト。
pub(crate) fn bytes(memory: &BTreeMap<u32, u8>, at: u32, len: u32) -> Vec<u8> {
    (0..len).map(|i| *memory.get(&at.wrapping_add(i)).unwrap()).collect()
}

/// `at` の 32 ビット。
pub(crate) fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(bytes(memory, at, 4).try_into().unwrap())
}

/// 源の種類のどれか。
pub(crate) fn kinds() -> impl proptest::strategy::Strategy<Value = crate::holds::Kind> {
    use proptest::prelude::*;

    use crate::holds::Kind;
    prop_oneof![Just(Kind::Bitmap), Just(Kind::Clipper), Just(Kind::Filter)]
}

/// 源の方法の呼び出し `invoke` の戻り。呼び先の番号を `asked` に覚え、QueryInterface は E_NOINTERFACE、CopyPixels は
/// `copied`、他は 0 を返す。置き場の中身は、番号と置き場の順と長さから `filled` が作る。
pub(crate) fn source_answered(invoke: &sake_winapi::invoke::Invoke, asked: &mut Vec<u32>, copied: u32, filled: impl Fn(u32, usize, usize) -> Vec<u8>) -> sake_winapi::invoke::Returned {
    let slot = invoke.target.checked_sub(TARGETS).unwrap();
    asked.push(slot);
    let value = if slot == 0 { 0x8000_4002 } else if slot == 7 { copied } else { 0 };
    let lengths = invoke.args.iter().skip(1).filter_map(|argument| match argument {
        sake_winapi::invoke::Argument::Block(block) => Some(block.len()),
        sake_winapi::invoke::Argument::Value(_) | sake_winapi::invoke::Argument::LongPtr(_) | sake_winapi::invoke::Argument::Double(_) => None,
    });
    sake_winapi::invoke::Returned { value, blocks: lengths.enumerate().map(|(at, len)| filled(slot, at, len)).collect() }
}

/// GetSize に `size`、GetPixelFormat に bgr32 と答える源の、呼び先 `slot` の `at` 番目の置き場の中身。
pub(crate) fn sized_bgr(size: sake_image::Size, slot: u32, at: usize, len: usize) -> Vec<u8> {
    match slot {
        3 => (if at == 0 { size.width } else { size.height }).to_le_bytes().to_vec(),
        4 => crate::format::guid_of(sake_image::Format::Bgr32).to_vec(),
        _ => vec![0; len],
    }
}
