//! user32 の座標計算、メッセージの選択と文字変換。ゲストの読み書きとウィンドウの検索は範囲外。

/// # 契約
/// - 後: a と b の正確な差の下位 32 ビットを非負の値で返す
fn displacement(a: i32, b: i32) -> i64 {
    (i64::from(a) - i64::from(b)) & 0xffff_ffff
}

/// 任意の原点と点。32 ビットの両端でも相互に逆で、各軸の変位が原点に等しい。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_coordinates() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let client = Rect { left, top, right, bottom };
    let pt = Point { x, y };
    let screen = client.to_screen(pt);
    assert_eq!(client.to_client(screen), pt);
    assert_eq!(client.to_screen(client.to_client(pt)), pt);
    assert_eq!(displacement(screen.x, x), i64::from(left.cast_unsigned()));
    assert_eq!(displacement(screen.y, y), i64::from(top.cast_unsigned()));
}

/// 各軸の非負の長さと左上からの距離。逆転した軸の長さは 0 で、点を含まない。
#[kani::proof]
#[kani::unwind(1)]
fn user_rect_geometry() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let width = i64::from(left.abs_diff(left.max(right)));
    let height = i64::from(top.abs_diff(top.max(bottom)));
    let (w, h) = rect.size();
    assert_eq!((i64::from(w), i64::from(h)), (width, height));
    let dx = i64::from(x) - i64::from(left);
    let dy = i64::from(y) - i64::from(top);
    assert_eq!(rect.contains(x, y), (0..width).contains(&dx) && (0..height).contains(&dy));
}

/// 枠を付けた四辺の変位。様式から幅を選ぶ処理は別の全数試験で確かめる。
#[kani::proof]
#[kani::unwind(1)]
fn user_window_edges() {
    let [left, top, right, bottom, border, upper]: [i32; 6] = kani::any();
    let window = Insets { border, top: upper }.window(Rect { left, top, right, bottom });
    let edge = i64::from(border.cast_unsigned());
    assert_eq!(displacement(left, window.left), edge);
    assert_eq!(displacement(top, window.top), i64::from(upper.cast_unsigned()));
    assert_eq!(displacement(window.right, right), edge);
    assert_eq!(displacement(window.bottom, bottom), edge);
}

/// ビット位置を固定した一つの 128 ビット値と照合する。読み書き双方の同じ誤りも検出する。
#[kani::proof]
#[kani::unwind(6)]
fn user_rect_byte_order() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let word = |x: i32| u128::from(x.cast_unsigned());
    let packed = word(left) | (word(top) << 32) | (word(right) << 64) | (word(bottom) << 96);
    assert_eq!(u128::from_le_bytes(rect.bytes()), packed);
    assert_eq!(Rect::from_bytes(packed.to_le_bytes()), rect);
}

/// 32 ビットで回る各軸の変位。右・下は共通、左・上だけが反対方向。
#[kani::proof]
#[kani::unwind(1)]
fn user_rect_displacements() {
    let rect: [i32; 4] = kani::any();
    let [dx, dy]: [i32; 2] = kani::any();
    let [l, t, r, b] = rect;
    let [x0, y0, x1, y1] = rects::offset(rect, dx, dy);
    let [a0, b0, a1, b1] = rects::inflate(rect, dx, dy);
    let (x, y) = (i64::from(dx.cast_unsigned()), i64::from(dy.cast_unsigned()));
    assert_eq!((displacement(x0, l), displacement(y0, t)), (x, y));
    assert_eq!((displacement(x1, r), displacement(y1, b)), (x, y));
    assert_eq!((displacement(l, a0), displacement(t, b0)), (x, y));
    assert_eq!((x1, y1), (a1, b1));
}

/// 窓を縮めてから逆転を取り除く。逆に枠を広げた窓なら元の矩形を左上に揃えたものに戻る。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_edges() {
    let [left, top, right, bottom, border, upper]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let insets = Insets { border, top: upper };
    let client = insets.client(insets.window(rect));
    assert_eq!(client.left, left);
    assert_eq!(client.top, top);
    assert_eq!(client.right, right.max(left));
    assert_eq!(client.bottom, bottom.max(top));
}

/// 四辺を独立に画面の端に丸める。空を左上の点に読み替えるのは検索だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_monitor_overlap() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let inside = left.cast_unsigned() < 1024 && top.cast_unsigned() < 768;
    assert_eq!(SCREEN.contains(left, top), inside);
    let (l, r) = (left.clamp(0, 1024), right.clamp(0, 1024));
    let (t, b) = (top.clamp(0, 768), bottom.clamp(0, 768));
    let overlap = l < r && t < b;
    assert_eq!(monitors::clipped(SCREEN, rect), overlap.then_some(Rect { left: l, top: t, right: r, bottom: b }));
    assert_eq!(monitors::on_screen(SCREEN, rect), if left < right && top < bottom { overlap } else { inside });
}

/// 実機の PeekMessageA で確認した番号の規則。閉区間への射影が元の番号と一致するかを
/// 調べ、両端の順で内側と外側を選ぶ。上限なしなら最大番号までとする。
#[kani::proof]
#[kani::unwind(1)]
fn user_message_filter() {
    let [first, last, number, hwnd, window]: [u32; 5] = kani::any();
    let upper = if last == 0 { u32::MAX } else { last };
    let inside = number.clamp(first.min(upper), first.max(upper)) == number;
    let selected = inside == (first <= upper);
    let accepts = |target| Filter::new(target, first, last).accepts(hwnd, number);
    assert_eq!(accepts(Target::Any), selected);
    assert_eq!(accepts(Target::Thread), selected && hwnd == 0);
    assert_eq!(accepts(Target::Window(Hwnd(window))), selected && hwnd == window);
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

/// ポップアップの CW_USEDEFAULT は四つの全てなら原点と大きさ 0、どれでもなければ渡した値、他は測っていない (`None`)。
#[kani::proof]
#[kani::unwind(5)]
fn user_popup_default_placement() {
    let given: [u32; 4] = kani::any();
    let defaults = given.iter().filter(|value| **value == 0x8000_0000).count();
    let [x, y, cx, cy] = given;
    match super::frame::popup_default(given) {
        Some(((left, top), size)) => {
            if defaults == 4 {
                assert_eq!(((left, top), size), ((0, 0), (0, 0)));
            } else {
                assert_eq!(defaults, 0);
                assert_eq!(((left, top), size), ((x.cast_signed(), y.cast_signed()), (cx, cy)));
            }
        }
        None => assert!(defaults != 0 && defaults != 4),
    }
}

/// システムメニューを測った様式は、題名の欄のあるポップアップ (WS_CLIPCHILDREN・WS_VISIBLE はあってもなくても) と、WS_OVERLAPPEDWINDOW に
/// WS_CLIPSIBLINGS の重なるウィンドウ (WS_CLIPCHILDREN はあってもなくても) だけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_measured_system_menu_style() {
    let style: u32 = kani::any();
    let rest = style & !0x0200_0000;
    let popup = rest & !0x1000_0000 == 0x8000_0000 | 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0400_0000;
    let overlapped = rest == 0x00C0_0000 | 0x0008_0000 | 0x0004_0000 | 0x0002_0000 | 0x0001_0000 | 0x0400_0000;
    let form = matches!(rest, 0x04C8_0000 | 0x04CA_0000 | 0x04CB_0000);
    assert_eq!(crate::win::user32::menu::system::has_measured_system_menu(style), popup || overlapped || form);
}

/// システムメニューの項目: 0 は灰色で選べない区切り、SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE だけが Windows の絵の
/// ついた項目、他は印の無い番号の項目。任意の番号。
#[kani::proof]
#[kani::unwind(5)]
fn user_system_menu_items() {
    use crate::win::user32::menu::Target;
    let id: u16 = kani::any();
    let item = crate::win::user32::menu::system::system_item(id);
    assert!(!item.checked && !item.measured && item.text.is_empty());
    assert_eq!((item.grayed, item.disabled), (id == 0, id == 0));
    assert_eq!(item.target, if id == 0 { Target::Separator(0) } else { Target::Command(id) });
    assert_eq!(item.picture, matches!(id, 0xF120 | 0xF020 | 0xF030 | 0xF060));
}

/// InsertMenuItemA の MENUITEMINFOA は、MIIM_ID | MIIM_TYPE (と MIIM_DATA) の MFT_STRING を名前の項目 (データは MIIM_DATA
/// のときだけ)、MIIM_TYPE の MFT_SEPARATOR を区切りにし、他の欄・種類は拒む。任意の欄・種類・データ。
#[kani::proof]
#[kani::unwind(1)]
fn user_insert_menu_item_shape() {
    use crate::win::user32::menu::insert::{Shape, info_shape};
    let (mask, kind, data): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let text = kind == 0 && (mask == 0x12 || mask == 0x32);
    let separator = mask == 0x10 && kind == 0x800;
    match info_shape(mask, kind, data) {
        Ok(Shape::Text { data: kept }) => {
            assert!(text);
            assert_eq!(kept, if mask == 0x32 { data } else { 0 });
        }
        Ok(Shape::Separator) => assert!(separator),
        Err(_) => assert!(!text && !separator),
    }
}

/// 戻る文字のバイトの数: 任意の二つの先頭のバイトの範囲と長さ 1 から 5 のバイトで、今の 2 つ前から続く先頭のバイトの数の
/// 偶奇で決めた頭は、初めから文字ごとに進んで次の頭が今以上になる文字の頭と同じ。
#[kani::proof]
#[kani::unwind(7)]
fn user_char_prev_width() {
    use crate::win::user32::charstep::{is_lead, prev_width};
    let leads: [(u8, u8); 2] = kani::any();
    let bytes: [u8; 5] = kani::any();
    let len: usize = kani::any();
    kani::assume((1..=5).contains(&len));
    let mut head = 0usize;
    loop {
        let next = head + if is_lead(&leads, bytes[head]) { 2 } else { 1 };
        if next >= len {
            break;
        }
        head = next;
    }
    let mut run = 0usize;
    while run + 1 < len && is_lead(&leads, bytes[len - 2 - run]) {
        run += 1;
    }
    assert_eq!(head, len - prev_width(run as u32) as usize);
}

/// CharPrevW の戻る単位の数: 任意の印の並びで、戻った先は初めより前にならず、初めまで全て印でなければ印でない字の上で、
/// 間は全て印。
#[kani::proof]
#[kani::unwind(8)]
fn user_char_prev_units() {
    use crate::win::user32::charstep::prev_units;
    let marks: [bool; 6] = kani::any();
    let len: usize = kani::any();
    kani::assume((1..=6).contains(&len));
    let mut run = 0usize;
    while run < len && marks[len - 1 - run] {
        run += 1;
    }
    let back = prev_units(len as u32, run as u32) as usize;
    assert!((1..=len).contains(&back));
    let landed = len - back;
    let all_marks = marks[..len].iter().all(|mark| *mark);
    assert_eq!(marks[landed], all_marks);
    assert_eq!(back == 1, all_marks || !marks[len - 1]);
    let mut at = landed + 1;
    while at < len {
        assert!(marks[at]);
        at += 1;
    }
}

/// 前置きの無い走査コード: 任意の走査コードで、前置き E1 だけが 0 になり、他は下位のバイト。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_scan_prefixes() {
    let scan: u16 = kani::any();
    let wanted = if scan / 256 == 0xE1 { 0 } else { u32::from(scan % 256) };
    assert_eq!(super::layout::unprefixed(scan), wanted);
}

/// GetKeyNameText のキー: 任意の lParam で、走査コード・拡張キー・左右の印の他のビットは答えを変えず、左右を区別しない印は
/// 右の三つのキーだけを左のものにする。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_name_index() {
    use super::layout::name_index;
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
    let got = super::input::keynames::fitting(&name[..len], room);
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
    let got = super::input::keyboard::typed(vk, scan, &keys);
    let wanted = if scan & 0x8000 != 0 {
        None
    } else if vk % 0x1_0000 == 0xE7 {
        (scan % 256 == 0).then_some(0)
    } else {
        keys::us_char(Vk((vk % 256) as u8), &keys)
    };
    assert_eq!(got, wanted);
}

/// 枠を変える SetWindowPos の形: HWND_NOTOPMOST と 0x233、HWND_TOP と 0x33、特別な四つの値と 0x37 だけが列になる。0x37 の
/// 後ろの窓は渡した値、他は他のアプリのウィンドウ。WM_NCCALCSIZE の旗は WM_WINDOWPOSCHANGED の旗に 0x1800 を足したもので、
/// HWND_TOP と 0x33 だけが最後のエラーを 0 にする。任意の後ろの窓と旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_request() {
    let (after, flags): (u32, u32) = (kani::any(), kani::any());
    let special = after <= 1 || after >= (-2i32).cast_unsigned();
    match crate::win::user32::place::frame_request(after, flags) {
        Some(request) if flags == 0x37 => {
            assert!(special);
            assert_eq!((request.requested, request.after, request.calc, request.placed, request.cleared), (0x37, after, 0x183F, 0x3F, false));
        }
        Some(request) => {
            assert_eq!(request.requested, flags);
            assert_eq!(request.after, crate::win::user32::input::api::OTHER_APP_WINDOW);
            assert_eq!(request.calc, request.placed | 0x1800);
            if flags == 0x233 {
                assert!(after == (-2i32).cast_unsigned() || after == 0);
                assert_eq!((request.placed, request.cleared), (0x23F, false));
            } else {
                assert_eq!((after, flags), (0, 0x33));
                assert_eq!((request.placed, request.cleared), (0x3B, true));
            }
        }
        None => assert!(!(((after == (-2i32).cast_unsigned() || after == 0) && flags == 0x233) || (after == 0 && flags == 0x33) || (special && flags == 0x37))),
    }
}

/// 題名の欄のある様式: WS_BORDER と WS_DLGFRAME が共に立つ。
#[kani::proof]
#[kani::unwind(1)]
fn user_captioned_style() {
    let style: u32 = kani::any();
    assert_eq!(super::frame::captioned(style), style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0);
}

/// IsIconic: 様式の WS_MINIMIZE だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_iconic_style() {
    let style: u32 = kani::any();
    assert_eq!(super::place::iconic_answer(style), (style >> 29) & 1);
}

/// SetKeyboardState: 任意の番号の任意のバイトは、押した印と切り替えの印だけが残る。
#[kani::proof]
#[kani::unwind(258)]
fn user_set_keyboard_state_bits() {
    let mut bytes = [0u8; 256];
    let (at, byte): (u8, u8) = (kani::any(), kani::any());
    bytes[usize::from(at)] = byte;
    let kept = super::input::keys::Keys::set_from(bytes).bytes();
    let seen: u8 = kani::any();
    let expected = if seen == at { byte & 0x81 } else { 0 };
    assert_eq!(kept[usize::from(seen)], expected);
    assert_eq!(super::input::keys::set_byte(byte), byte & 0x81);
}

/// 日本語の設定の一バイトの写し (OEM と ANSI・CharLowerA の一つの文字) は、日本語版 Windows 実機の規則と同じ。任意の写し方と
/// バイト。
#[kani::proof]
#[kani::unwind(16)]
fn user_japanese_byte_maps() {
    use super::bytemap::{Letter, Mapping};
    let mapping = match kani::any::<u8>() {
        0 => Mapping::ToChar,
        1 => Mapping::ToOem,
        2 => Mapping::Letter(Letter::Lower),
        _ => Mapping::Letter(Letter::Upper),
    };
    super::bytemap::japanese_byte_maps_hold(mapping, kani::any());
}

/// LoadStringA の 932 の ANSI: 任意の UTF-16 の単位が一バイトか二バイトになり (変換できなければ既定の文字)、ASCII は
/// そのまま。
#[kani::proof]
#[kani::unwind(16)]
fn user_load_string_japanese_bytes() {
    crate::win::kernel32::codepage::japanese_ansi_holds(kani::any());
}

/// GetWindowLongA・SetWindowLongA: 名前のある番号は決して追加のバイトとして断らず、コントロールの他の番号だけを断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_extra_bytes() {
    let index: u32 = kani::any();
    let control: bool = kani::any();
    let named = [-4i32, -6, -8, -12, -16, -20, -21];
    let is_named = index == named[0].cast_unsigned() || index == named[1].cast_unsigned() || index == named[2].cast_unsigned()
        || index == named[3].cast_unsigned() || index == named[4].cast_unsigned() || index == named[5].cast_unsigned() || index == named[6].cast_unsigned();
    assert_eq!(super::api::control_extra_bytes(index, control), control && !is_named);
}

/// CharLowerW・CharUpperW の一つの単位の写し (`Letter::apply`) は LCMAP_LOWERCASE・LCMAP_UPPERCASE の写しで、ASCII の
/// 単位は ASCII の小文字・大文字になる。任意の ASCII の単位。
#[kani::proof]
#[kani::unwind(16)]
fn user_letter_units() {
    let byte: u8 = kani::any();
    kani::assume(byte.is_ascii());
    let unit = u16::from(byte);
    assert_eq!(super::bytemap::Letter::Upper.apply(unit), u16::from(byte.to_ascii_uppercase()));
    assert_eq!(super::bytemap::Letter::Lower.apply(unit), u16::from(byte.to_ascii_lowercase()));
}

/// SetMenu の子のウィンドウ: 任意の様式とメニューの正しさで、WS_POPUP の無い WS_CHILD だけが最後のエラーを持ち、
/// 正しいメニューは ERROR_CHILD_WINDOW_MENU、他は ERROR_INVALID_MENU_HANDLE であること。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_window_menu() {
    let style: u32 = kani::any();
    let valid: bool = kani::any();
    let got = super::menu::set::child_menu_error(style, valid);
    if style & 0xC000_0000 == 0x4000_0000 {
        assert_eq!(got, Some(if valid { crate::win::error::WinError::CHILD_WINDOW_MENU } else { crate::win::error::WinError::INVALID_MENU_HANDLE }));
    } else {
        assert_eq!(got, None);
    }
}

/// GetMenu: 任意の子の番号と付けたメニューで、子のウィンドウは子の番号、上のウィンドウは付けたメニュー (無ければ 0) であること。
#[kani::proof]
#[kani::unwind(1)]
fn user_get_menu_field() {
    let id: u32 = kani::any();
    let menu: Option<u32> = if kani::any() { Some(kani::any()) } else { None };
    let child = super::family::Family::Child { parent: super::Hwnd(kani::any()), id };
    assert_eq!(super::family::menu_field(child, menu), id);
    assert_eq!(super::family::menu_field(super::family::Family::Top, menu), menu.unwrap_or(0));
    let owned = super::family::Family::Owned { owner: super::Hwnd(kani::any()) };
    assert_eq!(super::family::menu_field(owned, menu), menu.unwrap_or(0));
}

/// WM_STYLECHANGED の既定の処理が送るもの: 様式と拡張様式では、題名の欄とメニューがあるウィンドウはアイコンを尋ねた後ならいつもメニューの行の
/// 知らせ (尋ねる前は拒む)、題名の欄だけのウィンドウはまだ尋ねていなければアイコンを尋ね、題名の欄の無いウィンドウと他の番号は値が変わらなければ
/// 何も送らない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    use crate::win::cases::User32Case;
    use crate::win::user32::caption::{GWL_EXSTYLE, GWL_STYLE, StyleAnswer, style_change_answer};
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let measured = index == GWL_EXSTYLE || index == GWL_STYLE;
    match style_change_answer(index, [old, new], captioned, menu, asked) {
        Ok(StyleAnswer::InitMenu) => assert!(measured && captioned && menu && asked),
        Ok(StyleAnswer::AskIcons) => assert!(measured && captioned && !menu && !asked),
        Ok(StyleAnswer::Nothing) => assert!((measured && captioned && !menu && asked) || (old == new && !(measured && captioned))),
        Err(User32Case::StyleChangedOtherIndex) => assert!(!measured && old != new),
        Err(User32Case::StyleChangedOtherWindow) => assert!(measured && ((captioned && menu && !asked) || (!captioned && old != new))),
        Err(_) => panic!("他の拒む形は無い"),
    }
}

/// DragAcceptFiles の拡張様式は、WS_EX_ACCEPTFILES だけを求めた値にし、他のビットを変えない。任意の様式と指定。
#[kani::proof]
#[kani::unwind(1)]
fn user_accept_files_style() {
    let (old, accept): (u32, bool) = (kani::any(), kani::any());
    let new = crate::win::user32::caption::accept_files_style(old, accept);
    let bit = crate::win::user32::caption::WS_EX_ACCEPTFILES;
    assert_eq!(new & !bit, old & !bit);
    assert_eq!(new & bit != 0, accept);
}

/// GetDC・ReleaseDC で画面の DC を指すのは NULL とデスクトップのウィンドウだけ。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_screen_window() {
    let hwnd: u32 = kani::any();
    assert_eq!(crate::win::user32::paint::screen_window(hwnd), hwnd == 0 || hwnd == 0x0001_000C);
}

/// ShowCursor の表示の数は見せれば 1 増え、隠せば 1 減る (32 ビットで回る)。任意の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_shown_after() {
    let count: i32 = kani::any();
    let show: bool = kani::any();
    let after = crate::win::user32::cursor::shown_after(count, show);
    assert_eq!(after, if show { count.wrapping_add(1) } else { count.wrapping_sub(1) });
    assert_eq!(crate::win::user32::cursor::shown_after(after, !show), count);
}

/// WM_WINDOWPOSCHANGING の既定の処理: SWP_NOSIZE なら送らず、無ければ重なるウィンドウにだけ送り、他は拒む。任意の旗と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_changing_sizes() {
    let flags: u32 = kani::any();
    let style: u32 = kani::any();
    let expected = if flags & 1 != 0 {
        Ok(false)
    } else if style & 0xC000_0000 == 0 {
        Ok(true)
    } else if style & 0xC000_0000 == 0x8000_0000 {
        Ok(false)
    } else {
        Err(crate::win::cases::User32Case::WindowPosSizeOtherStyle)
    };
    assert_eq!(crate::win::user32::defproc::changing_sizes(flags, style), expected);
}

/// MoveWindow の測った形: 隠れた、題名の欄があり WS_POPUP も WS_CHILD も無い、描き直しを求める形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_move_window_case() {
    let style: u32 = kani::any();
    let repaint: bool = kani::any();
    let result = crate::win::user32::place::move_window_case(style, repaint);
    let measured = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0 && repaint;
    assert_eq!(result.is_ok(), measured);
}

/// CallWindowProcA は NULL と W のクラスの手続きを受けず、他は渡した番地を呼ぶ。任意の番地と文字種。
#[kani::proof]
#[kani::unwind(1)]
fn user_window_proc_target() {
    let proc: u32 = kani::any();
    let wide: bool = kani::any();
    match crate::win::user32::msg::window_proc_target(proc, wide) {
        Ok(target) => {
            assert_eq!(target, proc);
            assert!(proc != 0 && !wide);
        }
        Err(crate::win::cases::User32Case::NullWindowProc) => assert_eq!(proc, 0),
        Err(crate::win::cases::User32Case::WideClass) => assert!(proc != 0 && wide),
        Err(_) => panic!("測っていない理由"),
    }
}

/// DestroyWindow の WM_NCDESTROY は、子孫があれば子を持たない最初の子孫へ最後のエラーをそのままに、無ければ壊すウィンドウへ
/// 最後のエラーを 0 にして送る。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_nc_destroy_target() {
    let hwnd = crate::win::user32::Hwnd(kani::any());
    let leaf: Option<crate::win::user32::Hwnd> = if kani::any() { Some(crate::win::user32::Hwnd(kani::any())) } else { None };
    let (target, step, clears) = crate::win::user32::destroy::nc_destroy_target(hwnd, leaf);
    match leaf {
        Some(leaf) => assert!(target == leaf && step == crate::win::callback::DestroyStep::ChildNcDestroy && !clears),
        None => assert!(target == hwnd && step == crate::win::callback::DestroyStep::NcDestroy && clears),
    }
}

/// SetWindowPos の SWP_NOZORDER の測った形: 見えて活性の、題名の欄がありメニューの無いポップアップで、長方形を変えるなら
/// クライアントの大きさが 0、同じ長方形ならクライアントの大きさが 0 でない形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shown_move_case() {
    use crate::win::cases::User32Case;
    let style: u32 = kani::any();
    let visible: bool = kani::any();
    let menu: bool = kani::any();
    let empty: bool = kani::any();
    let active: bool = kani::any();
    let unchanged: bool = kani::any();
    let presence = match (visible, active) {
        (false, _) => crate::win::user32::place::Presence::Hidden,
        (true, false) => crate::win::user32::place::Presence::Inactive,
        (true, true) => crate::win::user32::place::Presence::Active,
    };
    let got = crate::win::user32::place::shown_move_case(presence, style, menu, empty, unchanged);
    let popup = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000 && !menu;
    let expected = if !visible {
        Err(User32Case::PosMoveHidden)
    } else if !popup {
        Err(User32Case::PosMoveOtherStyle)
    } else if !unchanged && !empty {
        Err(User32Case::PosMoveDrawnClient)
    } else if unchanged && empty {
        Err(User32Case::PosSameEmptyClient)
    } else if !active {
        Err(User32Case::PosMoveInactive)
    } else if unchanged {
        Ok(crate::win::user32::place::ShownMove::Same)
    } else {
        Ok(crate::win::user32::place::ShownMove::Placed)
    };
    assert_eq!(got, expected);
}

/// SetTimer の答え: ウィンドウのタイマの番号 0 だけが 1 で、他は番号そのまま。答えは 0 にならない (番号 0 のスレッドのタイマは
/// 作った番号で呼ばれる)。任意のハンドルと番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_reply() {
    let hwnd: u32 = kani::any();
    let id: u32 = kani::any();
    let got = crate::win::user32::msg::timer_reply(hwnd, id);
    if hwnd != 0 && id == 0 {
        assert!(got == 1);
    } else {
        assert!(got == id);
    }
    assert!(hwnd == 0 || got != 0);
}

/// 道具のウィンドウと認めるのは、題名の欄とシステムメニューがあり、最小化・最大化のボタンも大きさを変える枠も無い重なる様式で、
/// 拡張の様式が WS_EX_TOOLWINDOW (と WS_EX_WINDOWEDGE) だけのとき。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_tool_window() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let form = style | 0x1600_0000 == 0x16C8_0000;
    let tool = ex_style == 0x80 || ex_style == 0x180;
    assert_eq!(crate::win::user32::frame::tool_window(style, ex_style), form && tool);
}

/// クラスの欄は GCL_HICON (-14) と GCL_STYLE (-26) だけ、様式は CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS の 8 通りだけ。任意の番号と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_fields() {
    use crate::win::user32::menu::system::{ClassField, class_field, measured_style};
    let index: i32 = kani::any();
    let field = class_field(index.cast_unsigned());
    assert_eq!(field == Some(ClassField::Icon), index == -14);
    assert_eq!(field == Some(ClassField::Style), index == -26);
    let style: u32 = kani::any();
    assert_eq!(measured_style(style), matches!(style, 0..=3 | 8..=11));
}

use super::{Filter, Hwnd, Point, Rect, Target, desktop, frame::Insets, input::keys, monitors, rects};
use crate::host::Vk;
use crate::run::Screen;

/// 既定の画面の長方形。
const SCREEN: Rect = desktop::desktop_rect(Screen::Xga);
