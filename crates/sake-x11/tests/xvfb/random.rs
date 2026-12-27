//! 乱数で作る木と、SendEvent の比較。

use super::*;

/// 決まった種の乱数の列 (xorshift)。
pub(super) struct Dice(pub(super) u32);

impl Dice {
    pub(super) fn below(&mut self, limit: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0.checked_rem(limit).unwrap()
    }

    /// `least` から `least + spread - 1` の長さ。
    pub(super) fn length(&mut self, least: u32, spread: u32) -> u16 {
        u16::try_from(self.below(spread).wrapping_add(least)).unwrap()
    }

    pub(super) fn near(&mut self, limit: u32) -> i16 {
        i16::try_from(self.below(limit)).unwrap().wrapping_sub(10)
    }
}

/// 重なり合うウィンドウを作り、順不同に見せたり隠したり捨てたりする。
/// 乱数で作るウィンドウの位置の幅、大きさの最小と幅。
pub(super) struct Spread {
    pub(super) events: u32,
    pub(super) at: (u32, u32),
    pub(super) least: u32,
    pub(super) size: (u32, u32),
}

pub(super) fn scatter(talk: &mut Talk<'_>, dice: &mut Dice, (number, parent): (u32, u32), spread: Spread) {
    let border = u16::try_from(dice.below(3)).unwrap();
    let (width, height) = (dice.length(spread.least, spread.size.0), dice.length(spread.least, spread.size.1));
    create(talk, (number, parent, dice.near(spread.at.0), dice.near(spread.at.1), width, height, border, spread.events));
}

pub(super) fn shuffle(talk: &mut Talk<'_>, seed: u32) {
    let mut dice = Dice(seed);
    let mut alive: Vec<u32> = Vec::new();
    let mut next = 1;
    for _ in 0..60 {
        let chosen = dice.below(10);
        let picked = (!alive.is_empty()).then(|| alive[usize::try_from(dice.below(u32::try_from(alive.len()).unwrap())).unwrap()]);
        match (chosen, picked) {
            (0..=2, _) | (_, None) => {
                let parent = if dice.below(2) == 0 { 0 } else { picked.unwrap_or(0) };
                scatter(talk, &mut dice, (next, parent), Spread { events: EXPOSURE | STRUCTURE, at: (100, 80), least: 1, size: (80, 60) });
                alive.push(next);
                next = next.wrapping_add(1);
            }
            (3..=6, Some(number)) => on(talk, 8, number),
            (7 | 8, Some(number)) => on(talk, 10, number),
            (_, Some(number)) => {
                // 子孫も捨てられるので、残ったものは問い合わせで分かる。
                on(talk, 4, number);
                alive.retain(|alive| *alive != number);
            }
        }
    }
}

/// gravity の違うウィンドウを、親子と兄弟で重ねて開く。
pub(super) fn plant(talk: &mut Talk<'_>, dice: &mut Dice, count: u32) {
    for number in 1..=count {
        let parent = if number <= 2 { 0 } else { dice.below(number.wrapping_sub(1)).wrapping_add(1) };
        scatter(talk, dice, (number, parent), Spread { events: EXPOSURE | STRUCTURE | VISIBILITY, at: (60, 50), least: 10, size: (90, 70) });
        // bit-gravity と win-gravity。
        let request = talk.request(2, 0).u32(talk.id(number)).u32(0x30).u32(dice.below(11)).u32(dice.below(11));
        talk.send(request);
        on(talk, 8, number);
    }
}

/// 重なる木に、位置・大きさ・縁・積み順の配置換えと開け閉めを続けて送る。
pub(super) fn rearrange(talk: &mut Talk<'_>, seed: u32) {
    let mut dice = Dice(seed);
    let count = 7_u32;
    plant(talk, &mut dice, count);
    talk.sync();
    for _ in 0..40 {
        let number = dice.below(count).wrapping_add(1);
        let small = dice.below(120).wrapping_add(1);
        let place = dice.below(80);
        match dice.below(9) {
            0 => configure(talk, number, 0x3, &[place, small]),
            1 | 2 => configure(talk, number, 0xC, &[small, place.wrapping_add(1)]),
            3 => configure(talk, number, 0xF, &[place, small, small, place.wrapping_add(1)]),
            4 => configure(talk, number, 0x10, &[dice.below(6)]),
            5 => configure(talk, number, 0x40, &[dice.below(5)]),
            6 => {
                let sibling = talk.id(dice.below(count).wrapping_add(1));
                configure(talk, number, 0x60, &[sibling, dice.below(5)]);
            }
            7 => on(talk, 10, number),
            _ => on(talk, 8, number),
        }
    }
}

/// `SendEvent` の要求。`event` の 4 バイト目からを `fields` で書く。
pub(super) fn send(talk: &mut Talk<'_>, (propagate, destination, mask): (u8, u32, u32), (code, format): (u8, u8), fields: &[u32]) {
    let mut request = talk.request(25, propagate).u32(destination).u32(mask).u8(code).u8(format).u16(0);
    for at in 0..7 {
        request = request.u32(fields.get(at).copied().unwrap_or(0));
    }
    talk.send(request);
}

/// 重なる木のあちこちに出来事を送り、選ぶ接続・伝える先・誤りを比べる。
pub(super) fn sent(talk: &mut Talk<'_>) {
    // 2 と 3 は画面の中央にあるポインタの下。
    create(talk, (1, 0, 0, 0, 1000, 700, 0, PRESS));
    create(talk, (2, 1, 100, 100, 800, 500, 0, KEY));
    create(talk, (3, 2, 100, 100, 600, 300, 0, 0));
    create(talk, (4, 0, 0, 0, 10, 10, 0, PROPERTY));
    for number in [1, 2, 3] {
        on(talk, 8, number);
    }
    talk.sync();
    let [first, third, fourth] = [1, 3, 4].map(|number| talk.id(number));
    let client = [fourth, 40, 1, 2, 3, 4, 5];
    for format in [8, 16, 32] {
        send(talk, (0, fourth, 0), (33, format), &client);
    }
    // 選ぶ人の有無と、親へ伝えるかどうか。最上位の旗は付け直される。
    for (propagate, destination, mask) in [
        (0, third, KEY),
        (1, third, KEY),
        (1, third, PRESS),
        (1, third, KEY | PRESS),
        (1, third, PROPERTY),
        (1, third, 0),
        (0, fourth, PROPERTY),
        (0, fourth, KEY),
        (0, 0, 0),
        (1, 0, PRESS),
        (0, 1, 0),
        (1, 1, KEY),
    ] {
        send(talk, (propagate, destination, mask), (0xA1, 32), &client);
    }
    // 3 が押した出来事を親へ伝えないようにする (CWDontPropagate)。
    let request = talk.request(2, 0).u32(third).u32(0x1000).u32(KEY);
    talk.send(request);
    let key = [9, first, third, 0, 0x0003_0004, 0x0005_0006, 0x0107];
    for (mask, event) in [(KEY, (2, 7)), (KEY | PRESS, (4, 1))] {
        send(talk, (1, third, mask), event, &key);
    }
    // 中核の出来事の全部。
    for code in 2..=34 {
        send(talk, (0, fourth, 0), (code, 32), &[fourth, fourth, 3, 4, 5, 6, 7]);
    }
    // 誤り: 種類、幅、旗、届ける先、伝えるかの値、長さ。
    for (to, event) in [
        ((0, fourth, 0), (1, 0)),
        ((0, fourth, 0), (35, 0)),
        ((0, fourth, 0), (33, 24)),
        ((0, fourth, 0x0200_0000), (33, 32)),
        ((2, 12345, 0), (33, 32)),
        ((2, fourth, 0), (33, 32)),
    ] {
        send(talk, to, event, &[]);
    }
    let request = talk.request(25, 0).u32(fourth).u32(0);
    talk.send(request);
}

#[test]
fn sent_events_match_xvfb() {
    compare(Order::Little, sent);
}

/// 大きい順の接続は、Xorg が使わない欄を書き換えるので、中身の全部が決まる `ClientMessage` だけを比べる。
#[test]
fn sent_client_messages_match_xvfb_in_big_order() {
    compare(Order::Big, |talk| {
        create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
        let window = talk.id(1);
        for format in [8, 16, 32] {
            send(talk, (0, window, 0), (33, format), &[window, 40, 0x0102_0304, 2, 3, 4, 5]);
        }
    });
}

#[test]
fn rearranged_windows_match_xvfb() {
    for seed in 1..=250_u32 {
        let order = if seed % 2 == 0 { Order::Big } else { Order::Little };
        compare(order, |talk| rearrange(talk, seed.wrapping_mul(2_654_435)));
    }
}

#[test]
fn shuffled_windows_match_xvfb() {
    for seed in 1..=40_u32 {
        compare(Order::Little, |talk| shuffle(talk, seed.wrapping_mul(2_654_435)));
    }
}
