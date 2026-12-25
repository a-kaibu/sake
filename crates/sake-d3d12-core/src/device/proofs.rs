//! 装置の規則の Kani の証明。

use super::{Answer, Method, Next, Reach, Step, enableable, increment, reach};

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

/// 全ての IID: 入れられる機能は D3D12TiledResourceTier4 だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3d12_one_feature_is_enableable() {
    let feature: [u8; 16] = kani::any();
    let tier = [0x5F, 0x72, 0xC4, 0xC9, 0x1A, 0xA8, 0x56, 0x4F, 0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB];
    assert!(enableable(&feature) == (feature == tier));
}

/// アダプターの全ての答え方: 問い合わせは七度までに終わり、聞き終えるか断ったとき、照会が答えたポインタは答えた逆の順に一度ずつ返してある。
#[kani::proof]
#[kani::unwind(10)]
fn d3d12_adapter_references_are_given_back() {
    let adapter: u32 = kani::any();
    let (mut step, mut held, mut count) = (Step::Adapter, [0u32; 2], 0usize);
    for turn in 0..7 {
        let (object, method) = step.call(adapter);
        let answer: Answer<u8> = kani::any();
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
