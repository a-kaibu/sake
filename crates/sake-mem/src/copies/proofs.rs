//! イメージを置くときの書き換えたページの印 (`touch`) の性質。Windows 実機との照合は guest/imgiat.c・guest/vprotimg.c の
//! 縦断試験 (import の表のページは私有の PAGE_READWRITE、再配置で書き換えた書き込める節のページだけを VirtualQuery が断る)。

use super::{Loaded, Patch, touch};
use kome::Prot;
use sake_guestmem::PAGE;

/// 2 ページのイメージの任意の位置の 4 バイトか 8 バイトについて、かかるページは写しから外れ、写しだった書き込める節のページ
/// だけが `patched` に一度だけ入る (書き込めない節・置かないページは入らない)。
#[kani::proof]
#[kani::unwind(3)]
fn load_touch_marks_writable_pages() {
    let present: [bool; 2] = kani::any();
    let writable: [bool; 2] = kani::any();
    let pages: [Option<Prot>; 2] = [0, 1].map(|index| present[index].then_some(if writable[index] { Prot::READ_WRITE } else { Prot::READ }));
    let before: u64 = kani::any::<u64>() & 0b11;
    let mut copies = [before];
    let base: u32 = kani::any();
    kani::assume(base % PAGE == 0 && base <= u32::MAX - 2 * PAGE);
    let at: u32 = kani::any();
    let bytes: u32 = if kani::any() { 4 } else { 8 };
    kani::assume(at <= 2 * PAGE - bytes);
    let mut patched = Vec::new();
    touch(&mut copies, &mut patched, Loaded { base, pages: &pages }, Patch { at, bytes });
    let hit = |index: u32| index == at / PAGE || index == (at + bytes - 1) / PAGE;
    for (i, index) in [(0usize, 0u32), (1, 1)] {
        let bit = 1u64 << index;
        let was = before & bit != 0;
        assert_eq!(copies[0] & bit != 0, was && !hit(index));
        let expected = was && hit(index) && present[i] && writable[i];
        let page = base + index * PAGE;
        assert_eq!(patched.iter().filter(|&&found| found == page).count(), usize::from(expected));
    }
    assert!(patched.len() <= 2);
}
