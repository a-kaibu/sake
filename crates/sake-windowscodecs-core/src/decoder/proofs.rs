//! デコーダーの答え方と、絵の写しの順の性質。Windows 実機との照合は guest/wicdecoder.c と guest/wicframe.c。

use sake_image::{Container, Reading, Shrink};

use super::state::{IID_BLOCKS, IID_FRAME, IID_TRANSFORM, Progress, Turn, denied, turn_of};

/// すべての入れ物。
const ALL: [Container; 6] = [Container::Bmp, Container::Gif, Container::Ico, Container::Jpeg, Container::Png, Container::Tiff];

/// どれか一つの入れ物。
fn any_container() -> Container {
    let number: usize = kani::any();
    kani::assume(number < ALL.len());
    ALL[number]
}

/// 全ての入れ物で: 塊と変換の IID は、測ったものだけが答えず、ほかは止まる。ほかの IID は普段の答え方に任せる。
#[kani::proof]
#[kani::unwind(17)]
fn wic_blocks_are_refused() {
    let (container, frame) = (any_container(), kani::any::<bool>());
    let blocks = if kani::any() { IID_BLOCKS } else { IID_TRANSFORM };
    let measured = if frame { container == Container::Bmp } else { !matches!(container, Container::Gif | Container::Ico | Container::Tiff) };
    assert_eq!(denied(container, frame, blocks).ok(), measured.then_some(true));
    assert_eq!(denied(container, frame, IID_FRAME).ok(), (frame || measured).then_some(false));
    let iid: [u8; 16] = kani::any();
    kani::assume(iid != IID_BLOCKS && iid != IID_TRANSFORM && iid != IID_FRAME);
    assert_eq!(denied(container, frame, iid).ok(), Some(false));
}

/// 全ての行で: 初めの写しは `First` で、写し終えた行へ戻るか割合を変えるときだけ `Back`。
#[kani::proof]
#[kani::unwind(2)]
fn wic_copies_go_on_or_back() {
    let (last, first): (u32, u32) = (kani::any(), kani::any());
    kani::assume(last < u32::MAX);
    assert_eq!(turn_of(None, Shrink::Whole, first), Turn::First);
    let progress = Progress { shrink: Shrink::Whole, reading: Reading::after(last) };
    let turn = turn_of(Some(progress), Shrink::Whole, first);
    assert_eq!(turn, if first <= last { Turn::Back } else { Turn::On });
    assert_eq!(turn_of(Some(progress), Shrink::Half, first), Turn::Back);
}
