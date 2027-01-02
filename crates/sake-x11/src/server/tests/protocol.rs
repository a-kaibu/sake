//! 複数の接続にまたがる要求 (GrabServer と SendEvent)。

use super::*;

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
    server.receive(little, &request(1, 0, &words(&[windows[0], crate::server::ROOT.0, 0, pair(10, 10), pair(0, 0), 0, 0]))).unwrap().unwrap();
    // 上位が先の欄は、幅と高さが上の 16 ビット。
    server.receive(big, &big_request(1, &[windows[1], crate::server::ROOT.0, 0, 0x000A_000A, 0, 0, 0])).unwrap().unwrap();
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

/// 長さのおかしい長い要求は長さの誤りにして、名乗る分だけを捨てる。届き切る前の要求は待つ。
#[test]
fn a_long_request_of_an_impossible_length_is_skipped() {
    const ENABLE: u8 = 133;
    let (mut server, client) = running();
    server.receive(client, &request(ENABLE, 0, &[])).unwrap().unwrap();
    server.take(client);
    // ヘッダより短い長さと、上限を超える長さ。後ろの要求は読める。
    for units in [1, super::super::extension::LONGEST + 1] {
        let mut bytes = vec![FOCUS, 0, 0, 0];
        bytes.extend(units.to_le_bytes());
        server.receive(client, &bytes).unwrap().unwrap();
        let answer = server.take(client);
        assert_eq!(answer[..2], [0, 16], "{units}");
        let rest = sake_num::host_len(units).saturating_mul(4).saturating_sub(8);
        let mut left = rest;
        while left > 0 {
            let part = left.min(1 << 20);
            server.receive(client, &vec![0; part]).unwrap().unwrap();
            left -= part;
        }
        assert!(server.take(client).is_empty());
        server.receive(client, &request(FOCUS, 0, &[])).unwrap().unwrap();
        assert_eq!(server.take(client).first(), Some(&1));
    }
}

/// 挨拶を済ませた二つ目の接続。
fn another(server: &mut Server) -> Client {
    let second = server.connect().unwrap();
    server.receive(second, &greeting()).unwrap().unwrap();
    server.take(second);
    second
}

/// 拡張の一覧は三つ。ポインタの割り当てを替えると、どの接続も MappingNotify を受ける。
#[test]
fn extensions_are_listed_and_a_new_pointer_mapping_is_announced() {
    let (mut server, first) = greeted();
    let second = another(&mut server);
    server.receive(first, &request(99, 0, &[])).unwrap().unwrap();
    let listed = server.take(first);
    assert_eq!((listed[1], &listed[32..70]), (3, &b"\x0cBIG-REQUESTS\x17Generic Event Extension\x0f"[..]));
    server.receive(first, &request(116, 10, &[3, 2, 1, 4, 5, 6, 7, 8, 9, 10, 0, 0])).unwrap().unwrap();
    for (client, length) in [(first, 64), (second, 32)] {
        let heard = server.take(client);
        assert_eq!((heard.len(), heard[0], heard[4]), (length, 34, 2));
    }
}

/// 選びが一つも無い `XISelectEvents` は `BadValue`。Xorg は誤りの値の欄に前の誤りの残りを書くので、比較の外で確かめる。
#[test]
fn selecting_nothing_is_a_value_error() {
    let (mut server, client) = greeted();
    server.receive(client, &request(crate::server::xinput::XINPUT, 46, &words(&[super::super::ROOT.0, 0]))).unwrap().unwrap();
    let error = server.take(client);
    assert_eq!((error[0], error[1], error[8], error[10]), (0, 2, 46, crate::server::xinput::XINPUT));
}

/// 触れる出来事は、一つのウィンドウで一つの接続だけが同じ装置で選べる。他の装置なら選べる。
#[test]
fn only_one_client_selects_touches_on_a_device() {
    let (mut server, first) = greeted();
    let second = another(&mut server);
    // 装置と旗の 1 語。触れる始め・動き・終わりは 18・19・20 番。
    let select = |device: u16| request(crate::server::xinput::XINPUT, 46, &words(&[super::super::ROOT.0, 1, pair(device, 1), 0x001C_0000]));
    server.receive(first, &select(2)).unwrap().unwrap();
    assert!(server.take(first).is_empty());
    server.receive(second, &select(2)).unwrap().unwrap();
    assert_eq!(server.take(second)[..2], [0, 10]);
    server.receive(second, &select(4)).unwrap().unwrap();
    assert!(server.take(second).is_empty());
}
