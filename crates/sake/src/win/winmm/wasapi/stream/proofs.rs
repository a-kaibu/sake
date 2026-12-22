//! 出力の流れの証明。Windows 実機との照合は guest/wasapiclient.c・guest/wasapirender.c の縦断試験。

use super::{LEAST_FRAMES, LONGEST, Lent, PERIOD_FRAMES, Returned, frames_for, give_back, lend, taken};

/// 任意の長さで: 測った範囲だけに答え、フレームの数は長さの間の数との差が半分までか、最も少ない数。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_buffer_frames() {
    let length: u64 = kani::any();
    match frames_for(length) {
        None => assert!(length > LONGEST),
        Some(frames) => {
            assert!(length <= LONGEST && frames >= LEAST_FRAMES);
            let (scaled, exact) = (u64::from(frames) * 10_000, length * 48);
            assert!(frames == LEAST_FRAMES || (scaled <= exact + 5_000 && exact < scaled + 5_000));
        }
    }
}

/// 任意の溜まりと境の数で: 溜まりより多く取らず、溜まりが残るなら境ごとに 480 フレームを取っている。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_taken() {
    let (queued, passed): (u32, u64) = (kani::any(), kani::any());
    let count = taken(queued, passed);
    assert!(count <= queued);
    if count < queued {
        assert_eq!(u64::from(count), passed * u64::from(PERIOD_FRAMES));
    }
}

/// 任意の区画・溜まり・貸した数で: 貸すのは空きの中の 1 フレーム以上で、貸していないときだけ。返すのは、貸していなければ 0 だけ、貸していれば知っている旗で貸した数まで。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_lending() {
    let (frames, queued, wanted): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let lent: Option<u32> = kani::any();
    kani::assume(queued <= frames);
    let answer = lend(frames, queued, lent, wanted);
    assert_eq!(answer == Lent::Whole, lent.is_none() && wanted != 0 && wanted <= frames - queued);
    assert_eq!(answer == Lent::Already, lent.is_some());
    let known: bool = kani::any();
    match give_back(lent, wanted, known) {
        Returned::Taken(count) => assert!(count == wanted && lent.map_or(wanted == 0, |lent| known && wanted <= lent)),
        Returned::BadFlags => assert!(lent.is_some() && !known),
        Returned::NotLent => assert!(lent.is_none() && wanted != 0),
        Returned::TooMany => assert!(known && lent.is_some_and(|lent| wanted > lent)),
    }
}
