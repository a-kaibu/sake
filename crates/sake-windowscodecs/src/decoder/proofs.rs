//! デコーダーの作り方と答え方の性質。Windows 実機との照合は guest/wicdecoder.c と guest/wicrooms.c。


use sake_image::Container;

use super::{Rooms, container_guid};

/// すべての入れ物。
const ALL: [Container; 6] = [Container::Bmp, Container::Gif, Container::Ico, Container::Jpeg, Container::Png, Container::Tiff];

/// どれか一つの入れ物。
fn any_container() -> Container {
    let number: usize = kani::any();
    kani::assume(number < ALL.len());
    ALL[number]
}

/// どの数からでも: 置き場が伸びるのは今までで一番多くなったときだけで、返せば元の数へ戻る。
#[kani::proof]
#[kani::unwind(2)]
fn wic_rooms_grow_only_past_the_most() {
    let mut rooms = Rooms { live: kani::any(), most: kani::any() };
    kani::assume(rooms.live <= rooms.most && rooms.live < u32::MAX);
    let before = rooms;
    assert_eq!(rooms.take(), before.live == before.most);
    assert!(rooms.live == before.live + 1 && rooms.live <= rooms.most && rooms.most >= before.most);
    let most = rooms.most;
    rooms.give();
    assert_eq!(rooms, Rooms { live: before.live, most });
    // 返した後にもう一度取っても伸びない。
    assert!(!rooms.take());
}

/// 違う入れ物は違う GUID を答える。
#[kani::proof]
#[kani::unwind(17)]
fn wic_containers_have_their_guids() {
    let (a, b) = (any_container(), any_container());
    assert_eq!(container_guid(a) == container_guid(b), a == b);
    assert_eq!(container_guid(Container::Png)[..4], [0xf4, 0xfa, 0x7c, 0x1b]);
}
