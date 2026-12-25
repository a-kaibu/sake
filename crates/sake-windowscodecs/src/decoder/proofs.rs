//! デコーダーの作り方と答え方の性質。Windows 実機との照合は guest/wicdecoder.c と guest/wicrooms.c。


use crate::hresult::code;
use sake_image::{Container, Fault};

use super::{IID_BLOCKS, IID_FRAME, IID_TRANSFORM, Rooms, container_guid, denied, faulted};

/// 四つの入れ物。
const ALL: [Container; 4] = [Container::Bmp, Container::Gif, Container::Jpeg, Container::Png];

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

/// 全ての入れ物で: 塊と変換の IID は、測ったものだけが答えず、ほかは止まる。ほかの IID は普段の答え方に任せる。
#[kani::proof]
#[kani::unwind(17)]
fn wic_blocks_are_refused() {
    let (container, frame) = (any_container(), kani::any::<bool>());
    let blocks = if kani::any() { IID_BLOCKS } else { IID_TRANSFORM };
    let measured = if frame { container == Container::Bmp } else { container != Container::Gif };
    assert_eq!(denied(container, frame, blocks).ok(), measured.then_some(true));
    assert_eq!(denied(container, frame, IID_FRAME).ok(), (frame || measured).then_some(false));
    let iid: [u8; 16] = kani::any();
    kani::assume(iid != IID_BLOCKS && iid != IID_TRANSFORM && iid != IID_FRAME);
    assert_eq!(denied(container, frame, iid).ok(), Some(false));
}

/// 全ての読めない訳で: 答えは失敗の HRESULT で、違う訳は違う答え。
#[kani::proof]
#[kani::unwind(2)]
fn wic_faults_are_failures() {
    const FAULTS: [Fault; 10] = [Fault::Unknown, Fault::Header, Fault::Empty, Fault::Short, Fault::Pixels, Fault::Argument, Fault::Overflow, Fault::Memory, Fault::Nothing, Fault::Range];
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < FAULTS.len() && b < FAULTS.len());
    let (one, other) = (code(faulted(FAULTS[a])), code(faulted(FAULTS[b])));
    assert!(one >= 0x8000_0000);
    assert_eq!(one == other, a == b);
}

/// 違う入れ物は違う GUID を答える。
#[kani::proof]
#[kani::unwind(17)]
fn wic_containers_have_their_guids() {
    let (a, b) = (any_container(), any_container());
    assert_eq!(container_guid(a) == container_guid(b), a == b);
    assert_eq!(container_guid(Container::Png)[..4], [0xf4, 0xfa, 0x7c, 0x1b]);
}
