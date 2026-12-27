//! このモジュールの試験。

use super::*;
use sake_cpu::segment::Selectors;
use sake_harness::Code;

#[test]
fn a_resume_is_not_a_static_call_target() {
    let base = 0x1000;
    let bytes = [0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4, 0x83, 0xc0, 1, 0xc3];
    let empty = Selectors::WINDOWS.empty();
    let mut code = Code { base, bytes: &bytes };
    assert_eq!(starts(&mut code, base, None, empty, BlockLimit::MAX), vec![base, base.saturating_add(12)]);
    let selected = selection(&mut code, base, None, empty, BlockLimit::MAX);
    assert_eq!(selected.starts, vec![base, base.saturating_add(5), base.saturating_add(12)]);
    let resume = selected.continuation.unwrap();
    assert_eq!(resume.target, base.saturating_add(5));
    assert_eq!(resume.returns, vec![base.saturating_add(12)]);
    let gate = Gate { first: resume.target, last: resume.target };
    assert!(selection(&mut code, base, Some(gate), empty, BlockLimit::MAX).continuation.is_none());
    let mut jmp = bytes;
    jmp[0] = 0xe9;
    assert!(selection(&mut Code { base, bytes: &jmp }, base, None, empty, BlockLimit::MAX).continuation.is_none());
    let mut nonloop = bytes;
    nonloop[10] = 0;
    assert!(selection(&mut Code { base, bytes: &nonloop }, base, None, empty, BlockLimit::MAX).continuation.is_none());
    // 領域の入口より前へ出る場合でも、同じ頁なら復帰先だけを加える。前の番地は領域へ入れない。
    let mut earlier = vec![0xf4];
    earlier.extend(bytes);
    if let Some(disp) = earlier.get_mut(11) { *disp = 0xf4; }
    let start = base.saturating_add(1);
    let selected = selection(&mut Code { base, bytes: &earlier }, start, None, empty, BlockLimit::MAX);
    assert_eq!(selected.starts, vec![start, start.saturating_add(5), start.saturating_add(12)]);
    assert_eq!(selected.continuation.unwrap().target, start.saturating_add(5));
    let crossing = 0x1fff;
    assert!(selection(&mut Code { base: crossing, bytes: &earlier }, crossing.saturating_add(1), None, empty, BlockLimit::MAX).continuation.is_none());
}

#[test]
fn a_selected_inner_call_can_resume_without_selecting_its_predecessor_again() {
    let base = 0x1000u32;
    let prefix = [0x85, 0xc0, 0x74, 0x0c, 0x90, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4];
    let mut bytes = prefix.to_vec();
    bytes.extend([0x83, 0xc0, 1, 0xc3]);
    let empty = Selectors::WINDOWS.empty();
    let mut code = Code { base, bytes: &bytes };
    let old = starts(&mut code, base, None, empty, BlockLimit::MAX);
    let target = base.saturating_add(10);
    let caller = base.saturating_add(4);
    let callee = base.saturating_add(17);
    assert!(old.contains(&caller) && old.contains(&callee) && !old.contains(&target));
    let selected = selection(&mut code, base, None, empty, BlockLimit::MAX);
    let mut expected = old.clone();
    expected.push(target);
    expected.sort_unstable();
    assert_eq!(selected.starts, expected);
    assert_eq!(selected.continuation.unwrap().target, target);
    assert!(!expected.contains(&base.saturating_add(5))); // The branch into caller remains external.
    // No extra region discovery: a callee that exceeds the old forward limit is not selected.
    let mut long = prefix.to_vec();
    long.extend([0x90; 40]);
    long.push(0xc3);
    let mut code = Code { base, bytes: &long };
    assert!(!starts(&mut code, base, None, empty, BlockLimit::MAX).contains(&callee));
    assert!(selection(&mut code, base, None, empty, BlockLimit::MAX).continuation.is_none());
}
