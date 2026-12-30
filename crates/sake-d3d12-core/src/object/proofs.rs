//! Direct3D 12 のオブジェクトの Kani の証明。

use super::kind::{UNKNOWN, class_kind, debug_kind};
use super::{Described, Edition, Kind, Plain};
use crate::root::Version;

/// 全ての種類。
const KINDS: [Kind; 8] = [Kind::Plain(Plain::Debug), Kind::Plain(Plain::Tools), Kind::Plain(Plain::Removed), Kind::Plain(Plain::Sdk), Kind::Plain(Plain::Factory), Kind::Device, Kind::Reader(Edition::Plain), Kind::Reader(Edition::Versioned)];

/// 全ての種類と IID: 答えるポインタは種類の持つものの一つ。IUnknown は読み手だけが拒み、工場と装置では二つ目のポインタが答える。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_interfaces_answer_with_a_face() {
    let iid: [u8; 16] = kani::any();
    for kind in KINDS {
        let answer = kind.answering(&iid);
        assert!(answer.is_none_or(|face| face < kind.faces().len()));
        let unknown = match kind {
            Kind::Reader(_) => None,
            Kind::Plain(Plain::Factory) | Kind::Device => Some(1),
            Kind::Plain(Plain::Debug | Plain::Tools | Plain::Removed | Plain::Sdk) => Some(0),
        };
        assert!(iid != UNKNOWN.to_le_bytes() || answer == unknown);
    }
}

/// 全ての IID: 検査の層・道具・記録の設定の順で始めに答える種類を選び、IUnknown には検査の層を選ぶ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_debug_kinds_answer() {
    let iid: [u8; 16] = kani::any();
    let chosen = debug_kind(&iid);
    let answers = |plain: Plain| Kind::Plain(plain).answering(&iid).is_some();
    let (debug, tools, removed) = (answers(Plain::Debug), answers(Plain::Tools), answers(Plain::Removed));
    assert!((chosen == Plain::Tools) == (tools && !debug));
    assert!((chosen == Plain::Removed) == (removed && !debug && !tools));
    assert!(matches!(chosen, Plain::Debug | Plain::Tools | Plain::Removed));
    assert!(iid != UNKNOWN.to_le_bytes() || chosen == Plain::Debug);
}

/// 全てのクラスの組: 同じ種類を作る二つのクラスは同じ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_classes_make_their_kinds() {
    let (one, other): ([u8; 16], [u8; 16]) = (kani::any(), kani::any());
    if let Some(kind) = class_kind(&one) {
        assert!((class_kind(&other) == Some(kind)) == (one == other));
    }
}

/// 全ての種類: ID3D12Device の方法に答えるのは、水準の IID を持つ装置だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_only_the_device_answers_as_one() {
    let device = [0xF1, 0x19, 0x98, 0x18, 0xB6, 0x1D, 0x57, 0x4B, 0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7];
    for kind in KINDS {
        assert!((kind == Kind::Device) == (kind.answering(&device) == Some(0)));
    }
}

/// 全ての番地と版: 読み手が渡す番地は、頼んだ版の番号の所のもの。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_places_follow_the_version() {
    let (at, number): ([u32; 3], u32) = (kani::any(), kani::any());
    if let (Some(own), Some(version)) = (Version::of(kani::any()), Version::of(number)) {
        let described = Described { own, block: kani::any(), at };
        assert!(described.place(version) == match number {
            1 => at[0],
            2 => at[1],
            _ => at[2],
        });
    }
}
