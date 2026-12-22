//! user32 の座標計算、メッセージの選択と文字変換。ゲストの読み書きとウィンドウの検索は範囲外。

use super::{Filter, Hwnd, Point, Rect, Target, frame::Insets, input::keys, monitors, rects};
use crate::host::Vk;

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
    let [left, top, right, bottom, border, upper, inner]: [i32; 7] = kani::any();
    let window = Insets { border, top: upper, edge: inner }.window(Rect { left, top, right, bottom });
    let edge = i64::from(border.wrapping_add(inner).cast_unsigned());
    assert_eq!(displacement(left, window.left), edge);
    assert_eq!(displacement(top, window.top), i64::from(upper.wrapping_add(inner).cast_unsigned()));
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
    let insets = Insets { border, top: upper, edge: 0 };
    let client = insets.client(insets.window(rect));
    assert_eq!(client.left, left);
    assert_eq!(client.top, top);
    assert_eq!(client.right, right.max(left));
    assert_eq!(client.bottom, bottom.max(top));
}

/// WS_EX_CLIENTEDGE の幅は、幅と高さがどちらもその二倍に足りるときだけ、四辺を同じだけ縮める。任意の左上と大きさ (端で回らないもの)。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_edge_room() {
    let [left, top, width, height]: [i32; 4] = kani::any();
    kani::assume(width >= 0 && height >= 0);
    let (Some(right), Some(bottom)) = (left.checked_add(width), top.checked_add(height)) else { return };
    let rect = Rect { left, top, right, bottom };
    let client = Insets { border: 0, top: 0, edge: 2 }.client(rect);
    if width >= 4 && height >= 4 {
        assert_eq!(client, Rect { left: left + 2, top: top + 2, right: right - 2, bottom: bottom - 2 });
    } else {
        assert_eq!(client, rect);
    }
}

/// 四辺を独立に画面の端に丸める。空を左上の点に読み替えるのは検索だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_monitor_overlap() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let inside = left.cast_unsigned() < 1024 && top.cast_unsigned() < 768;
    assert_eq!(monitors::screen().contains(left, top), inside);
    let (l, r) = (left.clamp(0, 1024), right.clamp(0, 1024));
    let (t, b) = (top.clamp(0, 768), bottom.clamp(0, 768));
    let overlap = l < r && t < b;
    assert_eq!(monitors::clipped(rect), overlap.then_some(Rect { left: l, top: t, right: r, bottom: b }));
    assert_eq!(monitors::on_screen(rect), if left < right && top < bottom { overlap } else { inside });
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
/// Ctrl は下位 5 ビット、大小文字は 0x20 の差。各修飾の無関係なビットも任意。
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
    let expected = if ctrl >= 128 && alt >= 128 {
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

/// ポップアップの様式は、枠の無いものと、題名の欄だけのものと、題名の欄・システムメニュー・最小化のボタンに最大化のボタンと大きさを変える枠を
/// 足したものだけを受け、題名の欄があれば WS_EX_WINDOWEDGE、大きさを変える枠があるときだけ WM_GETMINMAXINFO を送る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let style: u32 = kani::any();
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    match crate::win::user32::frame::popup_frame(style) {
        Some((0, false)) => assert_eq!(body, 0),
        Some((0x100, thick)) => {
            assert!(body & !0x0008_0000 == 0x00C0_0000 || body & !(0x0001_0000 | 0x0004_0000) == 0x00C0_0000 | 0x0008_0000 | 0x0002_0000);
            assert_eq!(thick, body & 0x0004_0000 != 0);
        }
        Some(_) => panic!("測っていない拡張の様式"),
        None => assert!(body != 0 && body & !0x0008_0000 != 0x00C0_0000 && body & !(0x0001_0000 | 0x0004_0000) != 0x00C0_0000 | 0x0008_0000 | 0x0002_0000),
    }
}

/// 重なるウィンドウの様式は、様式 0 なら題名の欄 (WS_CAPTION) を足し、題名の欄のある測った様式はそのまま、他は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_overlapped_style() {
    let style: u32 = kani::any();
    let measured = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0001_0000 | 0x0004_0000 | 0x0400_0000 | 0x0200_0000;
    match crate::win::user32::frame::overlapped_style(style) {
        Some(0x00C0_0000) if style == 0 => {}
        Some(kept) => {
            assert_eq!(kept, style);
            assert_eq!(style & !measured, 0);
            assert_eq!(style & 0x00C0_0000, 0x00C0_0000);
        }
        None => assert!(style != 0 && (style & !measured != 0 || style & 0x00C0_0000 != 0x00C0_0000)),
    }
}

/// システムメニューを測った様式は、題名の欄のあるポップアップ (WS_CLIPCHILDREN はあってもなくても) と、WS_OVERLAPPEDWINDOW に
/// WS_CLIPSIBLINGS の重なるウィンドウ (WS_CLIPCHILDREN はあってもなくても) だけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_measured_system_menu_style() {
    let style: u32 = kani::any();
    let rest = style & !0x0200_0000;
    let popup = rest == 0x8000_0000 | 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0400_0000;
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

/// CharPrevA の戻る位置: 長さ 4 までの任意のバイトと両方の設定で、返す位置は初めから文字ごとに進んだ頭で、今より前
/// (空なら 0) で、その文字の次の頭は今以上。
#[kani::proof]
#[kani::unwind(6)]
fn user_char_prev_offset() {
    use crate::win::user32::charprev::{char_width, prev_offset};
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let pages = if kani::any() { crate::run::CodePage::Japanese } else { crate::run::CodePage::Western };
    let span = bytes.get(..len).unwrap_or_default();
    let got = prev_offset(pages, span);
    if len == 0 {
        assert_eq!(got, 0);
        return;
    }
    assert!(got < len);
    let mut at = 0usize;
    while at < got {
        at += char_width(pages, span[at]);
    }
    assert_eq!(at, got);
    assert!(got + char_width(pages, span[got]) >= len);
}

/// 枠を変える SetWindowPos の形: HWND_NOTOPMOST と 0x233、HWND_TOP と 0x33 だけが列になり、どちらも後ろの窓は他のアプリの
/// ウィンドウ、WM_NCCALCSIZE の旗は WM_WINDOWPOSCHANGED の旗に 0x1800 を足したもの、HWND_TOP だけが最後のエラーを 0 に
/// する。任意の後ろの窓と旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_request() {
    let (after, flags): (u32, u32) = (kani::any(), kani::any());
    match crate::win::user32::place::frame_request(after, flags) {
        Some(request) => {
            assert_eq!(request.requested, flags);
            assert_eq!(request.after, if flags == 0x37 { 0 } else { crate::win::user32::input::api::OTHER_APP_WINDOW });
            assert_eq!(request.calc, request.placed | 0x1800);
            if flags == 0x233 {
                assert!(after == (-2i32).cast_unsigned() || after == 0);
                assert_eq!((request.placed, request.cleared), (0x23F, false));
            } else if flags == 0x37 {
                assert_eq!((after, request.placed, request.cleared), (0, 0x3F, false));
            } else {
                assert_eq!((after, flags), (0, 0x33));
                assert_eq!((request.placed, request.cleared), (0x3B, true));
            }
        }
        None => assert!(!(((after == (-2i32).cast_unsigned() || after == 0) && flags == 0x233) || (after == 0 && (flags == 0x33 || flags == 0x37)))),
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

/// 日本語の設定の一バイトの写し (OEM と ANSI・CharLowerA の一つの文字・CharNextA の進み) は、日本語版 Windows 実機の
/// 規則と同じ。任意の写し方と、先頭と次のバイト。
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
    super::bytemap::japanese_byte_maps_hold(mapping, kani::any(), kani::any());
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

/// WM_STYLECHANGED の既定の処理は、題名の欄があってメニューの無いウィンドウだけが、まだ尋ねていなければ尋ね、他のウィンドウは
/// 様式が変わらなければ尋ねない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let answer = crate::win::user32::caption::style_change_asks(index, [old, new], captioned, menu, asked);
    let known = index == crate::win::user32::caption::GWL_EXSTYLE || index == crate::win::user32::caption::GWL_STYLE;
    let extended = index == crate::win::user32::caption::GWL_EXSTYLE;
    match answer {
        Ok(true) => assert!(known && captioned && !menu && !asked),
        Ok(false) => assert!((old == new && (!known || !captioned || asked)) || (known && !menu && (asked || !captioned) && (captioned || extended))),
        Err(crate::win::cases::User32Case::StyleChangedOtherIndex) => assert!(old != new && !known),
        Err(crate::win::cases::User32Case::StyleChangedOtherWindow) => assert!(known && ((menu && (old != new || (captioned && !asked))) || (!menu && !captioned && !extended && old != new))),
        Err(_) => panic!("他の拒む形は無い"),
    }
}

/// SetWindowLongA で書いた拡張の様式: 受けるなら WS_EX_ACCEPTFILES の他は前のまま、WS_EX_ACCEPTFILES は渡した通り。前と同じ値は
/// いつでも受けて変えない。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_ex_style_written() {
    let (old, value): (u32, u32) = (kani::any(), kani::any());
    let bit = crate::win::user32::caption::WS_EX_ACCEPTFILES;
    match crate::win::user32::place::ex_style_written(old, value) {
        Some(stored) => assert!(stored & !bit == old & !bit && stored & bit == value & bit),
        None => assert!(old != value),
    }
    assert_eq!(crate::win::user32::place::ex_style_written(old, old), Some(old));
}

/// 題名の欄のアイコンの場所は、WS_CAPTION の二つのビットと WS_SYSMENU の全てがあるときだけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shows_icon() {
    let style: u32 = kani::any();
    assert_eq!(crate::win::user32::caption::shows_icon(style), style & 0x00C8_0000 == 0x00C8_0000);
}

/// 題名の欄のアイコンを二度任意に替えた後: ICON_SMALL は小さいアイコン、ICON_BIG は大きいアイコン、ICON_SMALL2 は小さいアイコンか、
/// 無ければ大きいアイコンから作ったもの (大きいものも無ければ 0)。同じ大きいアイコンに替えても作り直さない。
#[kani::proof]
#[kani::unwind(3)]
fn user_title_icons() {
    use crate::win::user32::title_icons::{Slot, TitleIcons};
    let mut icons = TitleIcons::default();
    let mut slots = [0, 0];
    for _ in 0..2 {
        let (big, icon, made): (bool, u32, u32) = (kani::any(), kani::any(), kani::any());
        kani::assume(made != 0);
        let index = usize::from(!big);
        let before = icons;
        let (old, next, anew) = icons.replaced(if big { Slot::Big } else { Slot::Small }, icon);
        assert_eq!(old, slots[index]);
        slots[index] = icon;
        icons = if anew { next.with_made(made) } else { next };
        assert_eq!(anew, slots[1] == 0 && slots[0] != 0 && (!big || old != icon));
        assert_eq!((icons.answer(1), icons.answer(0)), (Some(slots[0]), Some(slots[1])));
        let small = icons.answer(2);
        if slots[1] != 0 {
            assert_eq!(small, Some(slots[1]));
        } else if slots[0] == 0 {
            assert_eq!(small, Some(0));
        } else if anew {
            assert_eq!(small, Some(made));
        } else {
            assert!(small == before.answer(2) && small != Some(0));
        }
    }
    let kind: u32 = kani::any();
    assert_eq!(icons.answer(kind).is_some(), kind <= 2);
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

/// WM_WINDOWPOSCHANGING の既定の処理: SWP_NOSIZE なら送らず、無ければ重なるウィンドウにだけ送り、ポップアップと子には送らず、両方のものは拒む。任意の旗と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_changing_sizes() {
    let flags: u32 = kani::any();
    let style: u32 = kani::any();
    let expected = if flags & 1 != 0 {
        Ok(false)
    } else if style & 0xC000_0000 == 0 {
        Ok(true)
    } else if style & 0xC000_0000 != 0xC000_0000 {
        Ok(false)
    } else {
        Err(crate::win::cases::User32Case::WindowPosSizeOtherStyle)
    };
    assert_eq!(crate::win::user32::defproc::changing_sizes(flags, style), expected);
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

/// EndPaint: 返すのは自分のウィンドウの BeginPaint か GetDC の DC だけ、残すのは自分のウィンドウの持つ DC だけ。渡していない DC は
/// NULL なら ERROR_DC_NOT_FOUND、もう返したものなら何もせず、他は断る。任意の DC・出どころ・返した印。
#[kani::proof]
#[kani::unwind(1)]
fn user_end_paint() {
    use crate::win::user32::paint::{DcKind, Ended, ended};
    let dc: u32 = kani::any();
    let own: bool = kani::any();
    let released: bool = kani::any();
    let kind = match kani::any::<u8>() % 3 {
        0 => DcKind::Get,
        1 => DcKind::Paint,
        _ => DcKind::Own,
    };
    let given = if kani::any() { Some((own, kind)) } else { None };
    let got = ended(crate::win::gdi32::Hgdi(dc), given, released);
    let mine = given.is_some() && own;
    assert_eq!(got == Ended::Release, mine && kind != DcKind::Own);
    assert_eq!(got == Ended::Keep, mine && kind == DcKind::Own);
    assert_eq!(got == Ended::Missing, given.is_none() && dc == 0);
    assert_eq!(got == Ended::Again, given.is_none() && dc != 0 && released);
}

/// WM_PAINT の手続きの後の消去は、見えていて、消去を求められ、更新の領域の残るウィンドウだけへ送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_paint_erase_left() {
    let visible: bool = kani::any();
    let erase: bool = kani::any();
    let empty: bool = kani::any();
    let left = crate::win::user32::paint::erase_left(visible, erase, empty);
    assert_eq!(left, visible && erase && !empty);
    assert!(!left || !empty);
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
