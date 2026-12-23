//! 入力の宛先の規則、前面と活性の変え方、走査コードごとのキーの出来事、キーの文字・名前・状態。ウィンドウの検索とメッセージの配りは範囲外。

use super::activation::Activation;
use super::keys;
use super::scans::{Scans, dik};
use crate::host::{Scan, Vk};
use crate::win::cases::User32Case;
use crate::win::user32::threadinfo::Popups;
use crate::win::user32::{Hwnd, Point};

/// 前面と活性の変え方のどの三つの並びでも、前面は活性のウィンドウか無く、前面でない印は活性のウィンドウがあるときだけ立つ。
/// 任意のハンドルと、七つの変え方から任意の三つ。
#[kani::proof]
#[kani::unwind(4)]
fn user_activation_changes() {
    let mut activation = Activation::default();
    assert_eq!((activation.focused(), activation.active(), activation.behind()), (true, None, false));
    for _ in 0..3 {
        let before = activation.clone();
        let hwnd = Hwnd(kani::any());
        let noted = Popups::default().activated(hwnd, hwnd);
        match kani::any::<u8>() {
            0 => {
                let focused: bool = kani::any();
                activation.set_focused(focused);
                assert_eq!((activation.focused(), activation.active(), activation.behind()), (focused, before.active(), before.behind()));
            }
            1 => {
                activation.activate(noted);
                assert_eq!((activation.active(), activation.behind()), (Some(hwnd), false));
            }
            2 => {
                activation.activate_behind(noted);
                assert_eq!((activation.active(), activation.behind()), (Some(hwnd), true));
            }
            3 => {
                activation.bring_front();
                assert_eq!((activation.active(), activation.behind()), (before.active(), false));
            }
            4 => {
                activation.announce(hwnd);
                assert_eq!((activation.active(), activation.behind()), (before.active(), before.behind()));
                assert_eq!(activation.coming(), if before.active().is_none() { Some(hwnd) } else { None });
            }
            5 => {
                activation.withdraw(hwnd);
                assert_eq!((activation.active(), activation.behind()), (before.active(), before.behind()));
                assert_eq!(activation.coming(), before.coming().filter(|coming| *coming != hwnd));
            }
            _ => {
                activation.deactivate();
                assert_eq!((activation.active(), activation.behind()), (None, false));
            }
        }
        let foreground = activation.foreground();
        assert_eq!(foreground, if activation.focused() && !activation.behind() { activation.active() } else { None });
        assert!(!activation.behind() || activation.active().is_some());
        assert!(activation.coming().is_none() || activation.active().is_none());
        assert_eq!(activation.other_app_front(), activation.focused() && activation.active().is_none() && activation.coming().is_none());
    }
}

/// 走査コードの全ての値: 右の Shift の四つの形は 0x36、偽の Shift だけが番号を持たず、他は拡張キーかどうかを最上位のビットに足す。
#[kani::proof]
#[kani::unwind(1)]
fn user_scan_numbers() {
    let scan = Scan { code: kani::any(), extended: kani::any() };
    let expected = match scan.code {
        0x36 | 0xB6 => Some(0x36),
        0x2A if scan.extended => None,
        code => Some(if scan.extended { code | 0x80 } else { code }),
    };
    assert_eq!(dik(scan), expected);
}

/// 任意の二つの出来事と任意の境: 境の後の最後の出来事が押したものである番号だけが 0x80。任意の一つの番号で比べる。
#[kani::proof]
#[kani::unwind(257)]
fn user_scan_events() {
    let mut scans = Scans::default();
    let index: u8 = kani::any();
    let since: u64 = kani::any();
    let mut expected = 0;
    for at in 1..=2 {
        let scan = Scan { code: kani::any(), extended: kani::any() };
        let down: bool = kani::any();
        scans.press(scan, down);
        assert_eq!(scans.events(), at);
        if dik(scan) == Some(index) {
            expected = if down && at > since { 0x80 } else { 0 };
        }
    }
    assert_eq!(scans.since(since).get(usize::from(index)), Some(&expected));
}

/// 任意の捕まえたウィンドウと点の下のウィンドウで、宛先が Windows 実機の規則 (guest/capture.golden) の通りで、受け方を測っていない子の上は拒むこと。
#[kani::proof]
#[kani::unwind(1)]
fn user_mouse_aim() {
    let (captured, inside, held, child): (bool, bool, bool, bool) = kani::any();
    let (owner, front) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let owned = captured && (inside || held);
    match super::target::aim(captured.then_some(owner), inside.then_some(front), held, child) {
        Err(case) => assert!(case == User32Case::MouseOverChild && !captured && inside && child),
        Ok(target) => {
            assert_eq!(target.is_some(), owned || !captured && inside);
            assert!(target.is_none_or(|(hwnd, mark)| mark == owned && if owned { hwnd == owner } else { hwnd == front && !child }));
        }
    }
}

/// 任意の二つの動き: ホストの位置の差 (dinput.dll の読む動き) と相対の動きは同じ合計に足され、読んだ合計からの差は、読んだ後の動きだけになる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_travel() {
    use super::pointer::{Pointer, Travel, unaccelerated};
    let start = Point { x: kani::any(), y: kani::any() };
    let mut pointer = Pointer::new(start);
    let to = Point { x: kani::any(), y: kani::any() };
    let more = Travel { x: kani::any(), y: kani::any(), wheel: kani::any() };
    pointer.host_moved(to);
    let read = pointer.travel();
    assert_eq!(read, Travel { x: unaccelerated(to.x.wrapping_sub(start.x)), y: unaccelerated(to.y.wrapping_sub(start.y)), wheel: 0 });
    pointer.moved(more);
    assert_eq!(pointer.travel().since(read), more);
    let next = Point { x: kani::any(), y: kani::any() };
    pointer.host_moved(next);
    let left = pointer.travel().since(read.and(more));
    let expected = Travel { x: unaccelerated(next.x.wrapping_sub(to.x)), y: unaccelerated(next.y.wrapping_sub(to.y)), wheel: 0 };
    assert_eq!(left, expected);
}

/// 全ての動き: 6 画素までは変わらず、越えれば向きを保って大きさが半分 (切り捨て) になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_unaccelerated() {
    let moved: i32 = kani::any();
    let read = super::pointer::unaccelerated(moved);
    if moved >= -6 && moved <= 6 {
        assert_eq!(read, moved);
    } else {
        assert_eq!(read.unsigned_abs(), moved.unsigned_abs() >> 1);
        assert_eq!(read < 0, moved < 0);
    }
}

/// 任意の二つのボタンの出来事: 最後の出来事が押したものであるボタンだけが 0x80。
#[kani::proof]
#[kani::unwind(4)]
fn user_pointer_buttons() {
    use super::pointer::{Pointer, slot};
    use crate::host::Button;
    let any = || match kani::any::<u8>() {
        0 => Button::Left,
        1 => Button::Right,
        _ => Button::Middle,
    };
    let mut pointer = Pointer::new(Point { x: 0, y: 0 });
    let mut expected = [0u8; 3];
    for _ in 0..2 {
        let button = any();
        let down: bool = kani::any();
        pointer.press(button, down);
        let state = if down { 0x80 } else { 0 };
        match button {
            Button::Left => expected[0] = state,
            Button::Right => expected[1] = state,
            Button::Middle => expected[2] = state,
        }
        assert!(slot(button) < 3);
    }
    assert_eq!(pointer.buttons(), expected);
}

/// 全ての座標と画面の長さ: 画素は、65536 に分けた画面でその座標の入る一つで、画面の内にある。
#[kani::proof]
#[kani::unwind(1)]
fn user_absolute_pixel() {
    use super::pointer::absolute_pixel;
    let at: i32 = kani::any();
    let extent: i32 = kani::any();
    let answer = absolute_pixel(at, extent);
    assert_eq!(answer.is_some(), at >= 0 && at <= 65535);
    if let Some(pixel) = answer {
        let product = i64::from(at) * i64::from(extent);
        assert!(i64::from(pixel) * 65536 <= product && product < (i64::from(pixel) + 1) * 65536);
    }
}

/// guest/keyboard.golden の A と空白の例を英字全体へ広げた ASCII の規則。
/// Ctrl は下位 5 ビット、大小文字は 0x20 の差。Ctrl と Shift の空白は文字にならない。各修飾の無関係なビットも任意。
#[kani::proof]
#[kani::unwind(14)]
fn user_us_letters_and_space() {
    let code: u8 = kani::any();
    kani::assume(code == b' ' || code.is_ascii_uppercase());
    let [shift, ctrl, alt, caps]: [u8; 4] = kani::any();
    let mut bytes = [0u8; 256];
    bytes[0x10] = shift;
    bytes[0x11] = ctrl;
    bytes[0x12] = alt;
    bytes[0x14] = caps;
    let expected = if ctrl >= 128 && (alt >= 128 || code == b' ' && shift >= 128) {
        None
    } else if code == b' ' {
        Some(b' ')
    } else if ctrl >= 128 {
        Some(code & 0x1f)
    } else {
        let lower = matches!((shift >= 128, caps % 2), (false, 0) | (true, 1));
        Some(if lower { code | 0x20 } else { code })
    };
    assert_eq!(keys::us_char(Vk(code), &keys::Keys::from_bytes(bytes)), expected);
}

/// 前置きの無い走査コード: 任意の走査コードで、前置き E1 だけが 0 になり、他は下位のバイト。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_scan_prefixes() {
    let scan: u16 = kani::any();
    let wanted = if scan / 256 == 0xE1 { 0 } else { u32::from(scan % 256) };
    assert_eq!(crate::win::user32::layout::unprefixed(scan), wanted);
}

/// GetKeyNameText のキー: 任意の lParam で、走査コード・拡張キー・左右の印の他のビットは答えを変えず、左右を区別しない印は
/// 右の三つのキーだけを左のものにする。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_name_index() {
    use crate::win::user32::layout::name_index;
    let key: u32 = kani::any();
    let plain = (key >> 16) & 0x1FF;
    let either = key & 0x0200_0000 != 0;
    let wanted = match plain {
        0x036 if either => 0x02A,
        0x11D if either => 0x01D,
        0x138 if either => 0x038,
        other => other,
    };
    assert_eq!(u32::from(name_index(key)), wanted);
}

/// GetKeyNameText の切り方: 任意の大きさと 4 文字までの名前で、切った名前は初めの部分で、終わりの 0 と合わせて大きさに入り、
/// 全体が入るときは切らない。
#[kani::proof]
#[kani::unwind(6)]
fn user_key_name_fits() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let room: u32 = kani::any();
    let got = super::keynames::fitting(&name[..len], room);
    assert_eq!(got, &name[..got.len()]);
    assert!(room == 0 || got.len() < room as usize);
    assert_eq!(got.len() == len, len == 0 || len < room as usize);
}

/// ToUnicode の引数の見ないビット: 任意の仮想キーと走査コードで、離した印があれば文字にならず、下位の語が VK_PACKET なら
/// 走査コードの下位のバイトが 0 のときだけ文字 0、他は仮想キーの下位のバイトだけで決まる。
#[kani::proof]
#[kani::unwind(14)]
fn user_typed_ignored_bits() {
    let [vk, scan]: [u32; 2] = kani::any();
    let keys = keys::Keys::default();
    let got = super::keyboard::typed(vk, scan, &keys);
    let wanted = if scan & 0x8000 != 0 {
        None
    } else if vk % 0x1_0000 == 0xE7 {
        (scan % 256 == 0).then_some(0)
    } else {
        keys::us_char(Vk((vk % 256) as u8), &keys)
    };
    assert_eq!(got, wanted);
}

/// SetKeyboardState: 任意の番号の任意のバイトは、押した印と切り替えの印だけが残る。
#[kani::proof]
#[kani::unwind(258)]
fn user_set_keyboard_state_bits() {
    let mut bytes = [0u8; 256];
    let (at, byte): (u8, u8) = (kani::any(), kani::any());
    bytes[usize::from(at)] = byte;
    let kept = keys::Keys::set_from(bytes).bytes();
    let seen: u8 = kani::any();
    let expected = if seen == at { byte & 0x81 } else { 0 };
    assert_eq!(kept[usize::from(seen)], expected);
    assert_eq!(keys::set_byte(byte), byte & 0x81);
}

/// VkKeyScan: 任意の字で、答えのキーを答えの修飾 (Shift・Ctrl) で押せばその字に戻る (0xF000 と打てない字の他)。A の 0x80
/// 以上のバイトは打てず、他は W と同じ。
#[kani::proof]
#[kani::unwind(14)]
fn user_typed_chars_come_back() {
    use super::keynames::{scan_of, scan_of_byte};
    let unit: u16 = kani::any();
    let answer = scan_of(unit);
    if answer != u32::MAX && unit != 0xF000 {
        let [vk, state, high, top] = answer.to_le_bytes();
        assert_eq!([high, top], [0, 0]);
        let mut bytes = [0u8; 256];
        bytes[0x10] = (state & 1) << 7;
        bytes[0x11] = (state & 2) << 6;
        assert_eq!(keys::us_char(Vk(vk), &keys::Keys::from_bytes(bytes)).map(u16::from), Some(unit));
    }
    let [byte, high] = unit.to_le_bytes();
    if high == 0 {
        assert_eq!(scan_of_byte(byte), if byte < 0x80 { answer } else { u32::MAX });
    }
}

/// GetKeyboardLayoutList: 任意の数で、入れ物が無ければ数だけを返し、あれば正の数のときだけ書く。
#[kani::proof]
#[kani::unwind(1)]
fn user_layout_listing() {
    use super::keynames::{Listing, listing};
    let count: i32 = kani::any();
    let room: bool = kani::any();
    let got = listing(count.cast_unsigned(), room);
    assert_eq!(got == Listing::Counted, !room);
    assert_eq!(got == Listing::Written, room && count > 0);
    assert_eq!(got == Listing::Unmeasured, room && count < -1);
}

/// ActivateKeyboardLayout: 任意の相手で、米国の配列・0x0409・HKL_PREV (0)・HKL_NEXT (1) だけが米国の配列を返し、他は 0。
#[kani::proof]
#[kani::unwind(6)]
fn user_layout_switch() {
    let hkl: u32 = kani::any();
    let known = hkl < 2 || hkl == 0x0409 || hkl == 0x0409_0409;
    assert_eq!(super::keynames::switched(hkl), if known { 0x0409_0409 } else { 0 });
}

/// 画面の内へ収めた点は画面の内にあり、内の点は動かず、外の軸は近い端になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_on_screen() {
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let size = if kani::any() { crate::run::Screen::Xga } else { crate::run::Screen::Hd };
    let at = super::on_screen(size, x, y);
    let screen = crate::win::user32::desktop::desktop_rect(size);
    assert!(screen.contains(at.x, at.y));
    if screen.contains(x, y) {
        assert_eq!((at.x, at.y), (x, y));
    }
    assert!(x >= 0 || at.x == 0);
    assert!(y < screen.bottom || at.y == screen.bottom - 1);
}
