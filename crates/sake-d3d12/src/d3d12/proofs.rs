//! Direct3D 12 の装置とオブジェクトの Kani の証明。

use sake::win::ole32::com::IID_IUNKNOWN;

use super::api::place;
use super::device::{class_kind, debug_kind, enableable, increment};
use super::object::{Described, Kind};
use super::opening::{Answer, Method, Next, Reach, Step, reach};
use sake_d3d12_core::root::Version;

/// 装置を作れる水準は六つで、届かない水準は 12_2 だけ。
#[kani::proof]
#[kani::unwind(7)]
fn d3d12_levels_are_the_six() {
    let level: u32 = kani::any();
    let reached = [0x100, 0x1000, 0xB000, 0xB100, 0xC000, 0xC100].contains(&level);
    assert!(reach(level) == if reached { Reach::Reached } else if level == 0xC200 { Reach::Beyond } else { Reach::Unknown });
}

/// 記述子の間隔が 0 でないのは四つの種類だけで、間隔は 2 のべき。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_increments_are_the_four() {
    let kind: u32 = kani::any();
    let size = increment(kind);
    assert!((size == 0) == (kind > 3) && (size == 0 || size.is_power_of_two()));
}

/// 全ての種類。
const KINDS: [Kind; 8] = [Kind::Debug, Kind::Tools, Kind::Removed, Kind::Sdk, Kind::Factory, Kind::Device, Kind::Reader, Kind::VersionedReader];

/// 全ての種類と IID: 答えるポインタは種類の持つものの一つ。IUnknown は読み手だけが拒み、工場と装置では二つ目のポインタが答える。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_interfaces_answer_with_a_face() {
    let iid: [u8; 16] = kani::any();
    for kind in KINDS {
        let answer = kind.answering(&iid);
        assert!(answer.is_none_or(|face| face < kind.faces().len()));
        let unknown = match kind {
            Kind::Reader | Kind::VersionedReader => None,
            Kind::Factory | Kind::Device => Some(1),
            Kind::Debug | Kind::Tools | Kind::Removed | Kind::Sdk => Some(0),
        };
        assert!(iid != IID_IUNKNOWN || answer == unknown);
    }
}

/// 全ての IID: 検査の層・道具・記録の設定の順で始めに答える種類を選び、IUnknown には検査の層を選ぶ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_debug_kinds_answer() {
    let iid: [u8; 16] = kani::any();
    let chosen = debug_kind(&iid);
    let answers = |kind: Kind| kind.answering(&iid).is_some();
    let (debug, tools, removed) = (answers(Kind::Debug), answers(Kind::Tools), answers(Kind::Removed));
    assert!((chosen == Kind::Tools) == (tools && !debug));
    assert!((chosen == Kind::Removed) == (removed && !debug && !tools));
    assert!(matches!(chosen, Kind::Debug | Kind::Tools | Kind::Removed));
    assert!(iid != IID_IUNKNOWN || chosen == Kind::Debug);
}

/// 全てのクラスの組: 同じ種類を作る二つのクラスは同じで、装置と読み手はどのクラスからも作らない。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_classes_make_their_kinds() {
    let (one, other): ([u8; 16], [u8; 16]) = (kani::any(), kani::any());
    if let Some(kind) = class_kind(&one) {
        assert!(!matches!(kind, Kind::Device | Kind::Reader | Kind::VersionedReader));
        assert!((class_kind(&other) == Some(kind)) == (one == other));
    }
}

/// 全ての IID: 入れられる機能は D3D12TiledResourceTier4 だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_one_feature_is_enableable() {
    let feature: [u8; 16] = kani::any();
    let tier = [0x5F, 0x72, 0xC4, 0xC9, 0x1A, 0xA8, 0x56, 0x4F, 0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB];
    assert!(enableable(&feature) == (feature == tier));
}

/// 全ての種類: ID3D12Device の方法に答えるのは、水準の IID を持つ装置だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_only_the_device_has_device_methods() {
    let device = [0xF1, 0x19, 0x98, 0x18, 0xB6, 0x1D, 0x57, 0x4B, 0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7];
    for kind in KINDS {
        assert!(kind.is_device() == (kind.answering(&device) == Some(0)));
    }
}

/// 全ての番地と版: 読み手が渡す番地は、頼んだ版の番号の所のもの。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_places_follow_the_version() {
    let (at, number): ([u32; 3], u32) = (kani::any(), kani::any());
    if let (Some(own), Some(version)) = (Version::of(kani::any()), Version::of(number)) {
        let described = Described { own, block: kani::any(), at };
        assert!(place(&described, version) == match number {
            1 => at[0],
            2 => at[1],
            _ => at[2],
        });
    }
}

/// アダプターの全ての答え方: 問い合わせは七度までに終わり、聞き終えるか断ったとき、照会が答えたポインタは答えた逆の順に一度ずつ返してある。
#[kani::proof]
#[kani::unwind(10)]
fn d3d12_adapter_references_are_given_back() {
    let adapter: u32 = kani::any();
    let (mut step, mut held, mut count) = (Step::Adapter, [0u32; 2], 0usize);
    for turn in 0..7 {
        let (object, method) = step.call(adapter);
        let answer: Answer = kani::any();
        match (method, answer) {
            (Method::Query(_), Answer::Pointer(pointer)) => {
                assert!(object == adapter);
                assert!(count < 2);
                held[count] = pointer;
                count += 1;
            }
            (Method::Query(_), Answer::Failed) => assert!(object == adapter),
            (Method::Describe, Answer::Described(_) | Answer::Failed) => assert!(count == 2 && object == held[1]),
            (Method::Release, Answer::Released) => {
                assert!(count > 0 && object == held[count - 1]);
                count -= 1;
            }
            (Method::Query(_) | Method::Describe | Method::Release, _) => return,
        }
        match step.next(answer) {
            Next::Call(next) => step = next,
            Next::NotAdapter | Next::Found(_) => {
                assert!(count == 0);
                return;
            }
            Next::Unmeasured => return,
        }
        assert!(turn < 6);
    }
}
