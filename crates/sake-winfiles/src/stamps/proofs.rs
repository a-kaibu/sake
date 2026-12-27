//! 名前の時刻の検査。表の動きは tests/files.rs の模型、Windows 実機との照合は guest/filetimes.c の縦断試験。

use super::{Left, Pinned, Stamp, TUNNEL, Wish, Wishes};

fn any_wish() -> Wish {
    match kani::any::<u8>() {
        0 => Wish::Leave,
        1 => Wish::Pin,
        _ => Wish::Set(kani::any()),
    }
}

fn any_stamp() -> Stamp {
    Stamp { created: kani::any(), accessed: kani::any(), written: kani::any(), number: kani::any() }
}

/// 書いた後の触れた時刻と書いた時刻は、動かさないものは前のまま、他は書いた時刻。作った時刻と番号は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn stamp_access_time() {
    let (stamp, now) = (any_stamp(), kani::any());
    let pinned = Pinned { accessed: kani::any(), written: kani::any() };
    let after = stamp.at_write(now, pinned);
    assert_eq!((after.created, after.number), (stamp.created, stamp.number));
    assert_eq!(after.accessed, if pinned.accessed { stamp.accessed } else { now });
    assert_eq!(after.written, if pinned.written { stamp.written } else { now });
}

/// 決めた時刻だけが変わり、求めた触れた時刻と書いた時刻は、後の求めが何でも、そのハンドルで書いても動かない。
#[kani::proof]
#[kani::unwind(1)]
fn stamp_set_times() {
    let stamp = any_stamp();
    let wishes = Wishes { created: any_wish(), accessed: any_wish(), written: any_wish() };
    let set = stamp.set(wishes);
    let expected = |wish, old| if let Wish::Set(time) = wish { time } else { old };
    assert_eq!(set, Stamp {
        created: expected(wishes.created, stamp.created),
        accessed: expected(wishes.accessed, stamp.accessed),
        written: expected(wishes.written, stamp.written),
        number: stamp.number,
    });
    let before = Pinned { accessed: kani::any(), written: kani::any() };
    let pinned = before.after(wishes);
    assert_eq!(pinned.accessed, before.accessed || wishes.accessed != Wish::Leave);
    assert_eq!(pinned.written, before.written || wishes.written != Wish::Leave);
    let later = pinned.after(Wishes { created: any_wish(), accessed: any_wish(), written: any_wish() });
    let wrote = set.at_write(kani::any(), later);
    assert!(wishes.accessed == Wish::Leave || wrote.accessed == set.accessed);
    assert!(wishes.written == Wish::Leave || wrote.written == set.written);
}

/// 空いた名前の作った時刻は、空いてから 15 秒ちょうどまで継ぎ、それを過ぎたら継がない。
#[kani::proof]
#[kani::unwind(1)]
fn stamp_tunnel() {
    let left = Left { created: kani::any(), at: kani::any() };
    let now: u64 = kani::any();
    let expected = if now > left.at && now - left.at > TUNNEL { None } else { Some(left.created) };
    assert_eq!(left.heir(now), expected);
}
