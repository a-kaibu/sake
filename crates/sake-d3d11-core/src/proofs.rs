//! 形式の番号と標本の数の証明。

use super::formats::{NoLevels, Samples, quality};
use super::unit::{Unit, family, typeless, unit};

/// 任意の数で: 形があれば 1 から 32 の数に答え、段は受ける数で 1、他で 0。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_sample_counts() {
    let (samples, count): (Samples, u32) = kani::any();
    let answer = quality(samples, count);
    assert_eq!(answer == Err(NoLevels::Format), samples == Samples::Unknown);
    if samples != Samples::Unknown {
        assert_eq!(answer.is_ok(), count >= 1 && count <= 32);
        let taken = count == 1 || (samples == Samples::All && count.is_power_of_two() && count <= 16);
        assert_eq!(answer == Ok(1), taken);
        assert!(answer.is_err() || taken || answer == Ok(0));
    }
}

/// 覆う単位の画素は、要る画素を含み、余りは単位一つより少ない。
#[kani::proof]
#[kani::unwind(3)]
fn d3d11_units_cover() {
    let (unit, texels): (Unit, u32) = kani::any();
    let [wide, high] = unit.block.edges();
    for (count, edge) in [(unit.across(texels), wide), (unit.down(texels), high)] {
        let covered = u64::from(count) * u64::from(edge);
        assert!(edge != 0 && covered >= u64::from(texels) && covered - u64::from(texels) < u64::from(edge));
    }
}

/// 仲間の形は単位が同じで、仲間の番号は型の無い形か自分自身。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_family_units() {
    let format: u32 = kani::any();
    let head = family(format);
    assert_eq!(family(head), head);
    assert!(head == format || typeless(head));
    // 深さの形 (R32G8X24 と R24G8) も、型の無い仲間と同じ大きさ。
    assert_eq!(unit(format), unit(head));
}
