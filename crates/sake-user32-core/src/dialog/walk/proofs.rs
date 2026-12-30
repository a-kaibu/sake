//! キーの扱いと並びの巡りの証明。

/// キーの扱いは五つのキーだけが決まり、受ける印は DLGC_WANTALLKEYS (4) と、Tab の 2、矢印の 1 だけ。任意のキーと符号。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_keys() {
    use super::{Key, Way, key, wanted};
    let (vk, code): (u32, u32) = kani::any();
    let key = key(vk);
    assert_eq!(key == Key::Tab, vk == 9);
    assert_eq!(key == Key::Enter, vk == 13);
    assert_eq!(key == Key::Escape, vk == 27);
    assert_eq!(key == Key::Arrow(Way::Previous), vk == 37 || vk == 38);
    assert_eq!(key == Key::Arrow(Way::Next), vk == 39 || vk == 40);
    let own = match key {
        Key::Tab => 2,
        Key::Arrow(_) => 1,
        Key::Enter | Key::Escape | Key::Other => 0,
    };
    assert_eq!(wanted(code, key), code & 4 != 0 || code & own != 0);
}

/// 四つまでの任意の並びで: Tab の行き先は、間に見えて使える WS_TABSTOP の無い、初めの見えて使える WS_TABSTOP。矢印の行き先は、
/// 同じ組の見えて使えるもので、元の位置に留まるのは組に他に無いときだけ。
#[kani::proof]
#[kani::unwind(6)]
fn user_dialog_walks() {
    use super::{Stop, Way, next_in_group, next_tab};
    let one = || Stop { style: kani::any::<u32>() & 0x0003_0000, open: kani::any() };
    let all = [one(), one(), one(), one()];
    let len: usize = kani::any();
    let at: usize = kani::any();
    kani::assume(0 < len && len <= 4 && at < len);
    let stops = &all[..len];
    let way = if kani::any() { Way::Next } else { Way::Previous };
    let turn = |from: usize, by: usize| match way {
        Way::Next => (from + by) % len,
        Way::Previous => (from + len - by) % len,
    };
    let distance = |to: usize| match way {
        Way::Next => (to + len - at) % len,
        Way::Previous => (at + len - to) % len,
    };
    let target = |place: usize| stops[place].open && stops[place].style & 0x0001_0000 != 0;
    let tab = next_tab(stops, at, way);
    assert!(tab == at || target(tab));
    let between: usize = kani::any();
    kani::assume(0 < between && between < len);
    assert!(!(target(turn(at, between)) && (tab == at || between < distance(tab))));

    // 組の頭: 自分から前へ巡って初めの WS_GROUP (並びに無ければ全てが一つの組)。
    let head = |place: usize| (0..len).map(|back| (place + len - back) % len).find(|found| stops[*found].style & 0x0002_0000 != 0);
    let arrow = next_in_group(stops, at, way);
    assert!(arrow == at || stops[arrow].open && head(arrow) == head(at));
    let other = turn(at, between);
    assert!(!(arrow == at && stops[other].open && head(other) == head(at)));
}


/// IsDialogMessageA の扱いは、左の押下・押したキー・文字だけが自分の扱いで、離したキーと左のボタンとダブルクリックは配り、他のキー・
/// ボタン・ホイールは断り、入力でないものは配る。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_message_input() {
    use super::Route;
    let message: u32 = kani::any();
    let key = (0x0100..=0x0109).contains(&message);
    let button = (0x0201..=0x020E).contains(&message) || (0x00A4..=0x00AD).contains(&message);
    let measured = matches!(message, 0x0101 | 0x0202 | 0x0203);
    let expected = match message {
        0x0201 => Route::Click,
        0x0100 => Route::Key,
        0x0102 => Route::Char,
        _ if (key || button) && !measured => Route::Unmeasured,
        _ => Route::Dispatch,
    };
    assert_eq!(super::route(message), expected);
}
