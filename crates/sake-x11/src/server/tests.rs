use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_scene::Selector;

use super::{Client, Server, Unsupported};

const SCREEN: Size<u16> = Size { width: 640, height: 480 };

/// 下位が先の要求。`body` は 4 の倍数の長さ。
fn request(opcode: u8, data: u8, body: &[u8]) -> Vec<u8> {
    let units = u16::try_from(body.len().div_ceil(4).saturating_add(1)).unwrap().to_le_bytes();
    let mut bytes = vec![opcode, data, units[0], units[1]];
    bytes.extend_from_slice(body);
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn pair(low: u16, high: u16) -> u32 {
    u32::from(low) | (u32::from(high) << 16)
}

const BASE: u32 = 1 << 21;
const WINDOW: u32 = BASE + 1;
const BUTTON: u32 = BASE + 2;
const GC: u32 = BASE + 3;

/// 題名の付いたウィンドウと、押下を選んで文字を書いた子のウィンドウを出す要求の列。
fn application() -> Vec<Vec<u8>> {
    let create = |id: u32, parent: u32, (x, y): (u16, u16), (width, height): (u16, u16), events: u32| {
        request(1, 0, &words(&[id, parent, pair(x, y), pair(width, height), pair(0, 0), 0, 0x800, events]))
    };
    let mut name = words(&[WINDOW, 39, 31, 8, 4]);
    name.extend_from_slice(b"Demo");
    let text = |window: u32, at: (u16, u16), letters: &[u8]| {
        let mut body = words(&[window, GC, pair(at.0, at.1)]);
        body.extend_from_slice(letters);
        request(76, u8::try_from(letters.len()).unwrap(), &body)
    };
    vec![
        create(WINDOW, super::ROOT.0, (10, 10), (200, 100), 1 << 15),
        create(BUTTON, WINDOW, (20, 40), (60, 24), 4 | (1 << 15)),
        request(18, 0, &name),
        request(55, 0, &words(&[GC, WINDOW, 0])),
        request(8, 0, &words(&[WINDOW])),
        request(8, 0, &words(&[BUTTON])),
        text(WINDOW, (10, 20), b"Hello"),
        text(BUTTON, (18, 16), b"OK"),
    ]
}

fn greeted() -> (Server, Client) {
    let mut server = Server::new(SCREEN);
    let client = server.connect().unwrap();
    server.receive(client, &[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap().unwrap();
    server.take(client);
    (server, client)
}

fn running() -> (Server, Client) {
    let (mut server, client) = greeted();
    for bytes in application() {
        server.receive(client, &bytes).unwrap().unwrap();
    }
    (server, client)
}

#[test]
fn the_screen_is_a_tree_of_windows_and_their_text() {
    let (server, _) = running();
    let tree = server.scene().to_string();
    for part in ["window", "\"Demo\"", "drawn", "\"Hello\"", "button", "\"OK\""] {
        assert!(tree.contains(part), "{part} が無い:\n{tree}");
    }
}

#[test]
fn a_titled_window_with_the_same_text_is_a_button() {
    for (title, role) in [(&b"OK"[..], "button \"OK\""), (b"Panel", "pane \"Panel\"")] {
        let (mut server, client) = running();
        let mut name = words(&[BUTTON, 39, 31, 8, u32::try_from(title.len()).unwrap()]);
        name.extend_from_slice(title);
        name.resize(name.len().next_multiple_of(4), 0);
        server.receive(client, &request(18, 0, &name)).unwrap().unwrap();
        let tree = server.scene().to_string();
        assert!(tree.contains(role), "{role} が無い:\n{tree}");
    }
}

#[test]
fn a_named_button_is_pressed_at_a_point_that_reaches_it() {
    let (mut server, client) = running();
    server.take(client);
    let scene = server.scene();
    let found = scene.find(&"button \"OK\"".parse::<Selector>().unwrap()).unwrap();
    let sake_scene::Reach::At(at) = found.reach else { panic!("押せない: {found:?}") };
    server.click(Point { x: at.x, y: at.y }, 5).unwrap();
    let events = server.take(client);
    assert_eq!((events.len(), events[0]), (32, 4), "押下の出来事だけが届く");
    assert_eq!(events[12..16], BUTTON.to_le_bytes());
}

#[test]
fn text_goes_away_with_what_shows_it() {
    let (mut server, client) = running();
    // ClearArea でボタン全体を消すと、文字の無い子になる。
    let mut body = words(&[BUTTON]);
    body.extend(words(&[0, 0]));
    server.receive(client, &request(61, 0, &body)).unwrap().unwrap();
    assert!(!server.scene().to_string().contains("\"OK\""));
    // 親を隠すと何も見えず、もう一度出しても、描き直すまで文字は無い。
    server.receive(client, &request(10, 0, &words(&[WINDOW]))).unwrap().unwrap();
    assert!(server.scene().windows.is_empty());
    server.receive(client, &request(8, 0, &words(&[WINDOW]))).unwrap().unwrap();
    assert!(!server.scene().to_string().contains("\"Hello\""));
}

#[test]
fn a_closed_connection_takes_its_windows() {
    let (mut server, client) = running();
    server.disconnect(client).unwrap();
    assert!(server.scene().windows.is_empty());
    let other = server.connect().unwrap();
    assert_eq!(other, client, "空いた番号を使う");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn requests_may_arrive_in_any_pieces(cuts in proptest::collection::vec(1_usize..40, 1..40)) {
        let (whole, _) = running();
        let (mut server, client) = greeted();
        let bytes: Vec<u8> = application().concat();
        let mut rest = bytes.as_slice();
        let mut cuts = cuts.into_iter().cycle();
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(cuts.next().unwrap().min(rest.len()));
            server.receive(client, piece).unwrap().unwrap();
            rest = after;
        }
        prop_assert_eq!(server.scene(), whole.scene());
    }

    #[test]
    fn any_bytes_are_answered_or_refused(opcode in any::<u8>(), data in any::<u8>(), body in proptest::collection::vec(any::<u8>(), 0..64), ids in proptest::collection::vec(prop_oneof![Just(super::ROOT.0), Just(WINDOW), Just(BUTTON), Just(GC), any::<u32>()], 0..4)) {
        let (mut server, client) = running();
        let mut fields = words(&ids);
        fields.extend(body);
        // 扱わない要求は止め、他は返事か誤りになる。どちらでも画面の木は作れる。
        let refused = server.receive(client, &request(opcode, data, &fields)).unwrap().is_err();
        prop_assert!(!refused || opcode < 120);
        prop_assert!(server.scene().windows.len() <= 8);
        prop_assert_eq!(server.take(client).len() % 4, 0);
    }
}

/// 切り抜きの外に書いた文字は画面の木に出ず、切り抜きを外せば出る。
#[test]
fn text_outside_the_clip_is_not_drawn() {
    let (mut server, client) = running();
    let halves = |low: i16, high: i16| pair(u16::from_ne_bytes(low.to_ne_bytes()), u16::from_ne_bytes(high.to_ne_bytes()));
    // 原点 (100, 0) からの 20x20 の長方形だけに切り抜く。
    let clip = request(59, 0, &words(&[GC, halves(100, 0), halves(0, 0), pair(20, 20)]));
    let text = |x: u16, letters: &[u8]| {
        let mut body = words(&[WINDOW, GC, pair(x, 12)]);
        body.extend_from_slice(letters);
        request(76, u8::try_from(letters.len()).unwrap(), &body)
    };
    for bytes in [clip, text(10, b"Out"), text(105, b"In")] {
        server.receive(client, &bytes).unwrap().unwrap();
    }
    let tree = server.scene().to_string();
    assert!(tree.contains("\"In\"") && !tree.contains("\"Out\""), "{tree}");
    for bytes in [request(56, 0, &words(&[GC, 1 << 19, 0])), text(10, b"Out")] {
        server.receive(client, &bytes).unwrap().unwrap();
    }
    assert!(server.scene().to_string().contains("\"Out\""));
}

/// GXxor の塗りは下の文字を残し、GXcopy の塗りは覆った文字を消す。
#[test]
fn an_inverting_fill_keeps_the_text_under_it() {
    let (mut server, client) = running();
    let fill = request(70, 0, &words(&[WINDOW, GC, pair(0, 0), pair(200, 30)]));
    for (function, stays) in [(6, true), (10, true), (3, false)] {
        for bytes in [request(56, 0, &words(&[GC, 1, function])), fill.clone()] {
            server.receive(client, &bytes).unwrap().unwrap();
        }
        assert_eq!(server.scene().to_string().contains("\"Hello\""), stays, "function {function}");
    }
}

/// pixmap (番号 `BASE + 4`、200x100) を作る。
fn with_pixmap(server: &mut Server, client: Client) -> u32 {
    let pixmap = BASE + 4;
    server.receive(client, &request(53, 24, &words(&[pixmap, WINDOW, pair(200, 100)]))).unwrap().unwrap();
    pixmap
}

#[test]
fn a_picture_copied_over_text_hides_it() {
    let (mut server, client) = running();
    let pixmap = with_pixmap(&mut server, client);
    let copy = request(62, 0, &words(&[pixmap, WINDOW, GC, 0, 0, pair(200, 30)]));
    server.receive(client, &copy).unwrap().unwrap();
    let tree = server.scene().to_string();
    assert!(!tree.contains("\"Hello\"") && tree.contains("\"OK\""), "{tree}");
}

#[test]
fn pixels_that_cannot_be_computed_are_not_read() {
    let (mut server, client) = running();
    let pixmap = with_pixmap(&mut server, client);
    let read = request(73, 2, &words(&[pixmap, 0, pair(1, 1), u32::MAX]));
    server.receive(client, &read).unwrap().unwrap();
    // 一つの面ずつの画像 (XYPixmap) は画素にしないので、置いた所は読めない。
    let mut planes = words(&[pixmap, GC, pair(1, 1), 0, pair(24 << 8, 0)]);
    planes.extend([0; 24 * 4]);
    server.receive(client, &request(72, 1, &planes)).unwrap().unwrap();
    assert_eq!(server.receive(client, &read).unwrap(), Err(Unsupported::Argument(73)));
}

const GRAB: u8 = 36;
const UNGRAB: u8 = 37;
const FOCUS: u8 = 43;

fn greeting() -> [u8; 12] {
    [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// 掴んでいる間、他の接続は接続の始めも要求も待ち、放すと順に実行される。掴んだ接続が閉じても放される。
#[test]
fn a_grab_holds_the_other_connections() {
    for leave in [false, true] {
        let (mut server, grabber) = greeted();
        let other = server.connect().unwrap();
        server.receive(other, &greeting()).unwrap().unwrap();
        server.take(other);
        server.receive(grabber, &request(GRAB, 0, &[])).unwrap().unwrap();
        let late = server.connect().unwrap();
        server.receive(late, &greeting()).unwrap().unwrap();
        server.receive(other, &request(FOCUS, 0, &[])).unwrap().unwrap();
        assert!(server.take(other).is_empty() && server.take(late).is_empty());
        if leave {
            server.disconnect(grabber).unwrap();
        } else {
            server.receive(grabber, &request(UNGRAB, 0, &[])).unwrap().unwrap();
        }
        assert_eq!(server.take(other).len(), 32);
        assert!(!server.take(late).is_empty());
    }
}

/// 掴まれている間に閉じた接続の窓は、放されてから消える。閉じる前に届いた要求は実行する。
#[test]
fn a_connection_closed_during_a_grab_is_cleared_after_it() {
    let (mut server, client) = running();
    let grabber = server.connect().unwrap();
    server.receive(grabber, &greeting()).unwrap().unwrap();
    server.receive(grabber, &request(GRAB, 0, &[])).unwrap().unwrap();
    server.disconnect(client).unwrap();
    assert!(server.scene().to_string().contains("\"Demo\""));
    server.receive(grabber, &request(UNGRAB, 0, &[])).unwrap().unwrap();
    assert!(!server.scene().to_string().contains("\"Demo\""));
}

/// 大きい順の要求。`values` は 4 バイトの欄。
fn big_request(opcode: u8, values: &[u32]) -> Vec<u8> {
    let units = u16::try_from(values.len().saturating_add(1)).unwrap().to_be_bytes();
    let mut bytes = vec![opcode, 0, units[0], units[1]];
    bytes.extend(values.iter().flat_map(|value| value.to_be_bytes()));
    bytes
}

/// 下位が先の接続と上位が先の接続に、それぞれウィンドウを一つ持たせる。
fn two_orders() -> (Server, [(Client, u32); 2]) {
    let (mut server, little) = greeted();
    let big = server.connect().unwrap();
    server.receive(big, &[b'B', 0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap().unwrap();
    server.take(big);
    let windows = [WINDOW, BASE * 2 + 1];
    server.receive(little, &request(1, 0, &words(&[windows[0], super::ROOT.0, 0, pair(10, 10), pair(0, 0), 0, 0]))).unwrap().unwrap();
    // 上位が先の欄は、幅と高さが上の 16 ビット。
    server.receive(big, &big_request(1, &[windows[1], super::ROOT.0, 0, 0x000A_000A, 0, 0, 0])).unwrap().unwrap();
    (server, [(little, windows[0]), (big, windows[1])])
}

/// `to` の窓の持ち主に `event` を送る `SendEvent` の欄。
fn sending(to: u32, event: &[u8; 32], word: fn(u32) -> [u8; 4]) -> Vec<u8> {
    let mut body = [word(to), word(0)].concat();
    body.extend_from_slice(event);
    body
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// バイトの順の違う接続に送った出来事は欄ごとに並びを変え、同じ出来事を送り返すと元に戻る。
    #[test]
    fn an_event_survives_a_round_trip_between_byte_orders(
        code in 2_u8..=34,
        format in prop_oneof![Just(8_u8), Just(16), Just(32)],
        body in any::<[u8; 28]>(),
    ) {
        let (mut server, [(little, near), (big, far)]) = two_orders();
        let mut event = [0; 32];
        event[0] = code;
        event[1] = format;
        event[4..].copy_from_slice(&body);
        server.receive(little, &request(25, 0, &sending(far, &event, u32::to_le_bytes))).unwrap().unwrap();
        let there: [u8; 32] = server.take(big).try_into().unwrap();
        prop_assert_eq!(&there[..2], &[code | 0x80, format]);
        let mut back = big_request(25, &[]);
        back[3] = 11;
        back.extend(sending(near, &there, u32::to_be_bytes));
        server.receive(big, &back).unwrap().unwrap();
        let here: [u8; 32] = server.take(little).try_into().unwrap();
        prop_assert_eq!(&here[4..], &event[4..]);
    }
}

/// 順の違う接続には、欄の幅ごとにバイトを逆にして、受ける側の要求の番号を付ける。
#[test]
fn a_client_message_is_reordered_by_its_format() {
    let (mut server, [(little, _), (big, far)]) = two_orders();
    let mut event = [0; 32];
    event[..16].copy_from_slice(&[33, 16, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    server.receive(little, &request(25, 0, &sending(far, &event, u32::to_le_bytes))).unwrap().unwrap();
    // 受ける接続はウィンドウを一つ作っただけなので、要求の番号は 1。
    assert_eq!(server.take(big)[..16], [0xA1, 16, 0, 1, 4, 3, 2, 1, 8, 7, 6, 5, 10, 9, 12, 11]);
}
