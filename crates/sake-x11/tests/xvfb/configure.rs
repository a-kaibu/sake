//! 形と積み順を変える要求の比較。

use super::*;

/// 旗と値を指定して形を変える。
pub(super) fn configure(talk: &mut Talk<'_>, number: u32, chosen: u16, values: &[u32]) {
    let request = talk.request(12, 0).u32(talk.id(number)).u16(chosen).u16(0);
    let request = values.iter().fold(request, |request, &value| request.u32(value));
    talk.send(request);
}

/// 重なる兄弟と gravity の違う子を持つウィンドウを、動かし、広げ、積み直す。
pub(super) fn configured(talk: &mut Talk<'_>) {
    let watch = EXPOSURE | STRUCTURE | SUBSTRUCTURE;
    create(talk, (1, 0, 50, 50, 200, 150, 2, watch));
    create(talk, (2, 1, 10, 10, 80, 60, 1, watch));
    create(talk, (3, 1, 50, 40, 80, 60, 0, watch));
    create(talk, (4, 1, 150, 100, 30, 30, 0, watch));
    create(talk, (5, 0, 300, 50, 100, 100, 0, watch));
    // win-gravity: 2 は SouthEast、3 は Static、4 は Unmap。
    for (number, gravity) in [(2, 9), (3, 10), (4, 0)] {
        let request = talk.request(2, 0).u32(talk.id(number)).u32(0x20).u32(gravity);
        talk.send(request);
    }
    for number in [1, 2, 3, 4, 5] {
        on(talk, 8, number);
    }
    talk.sync();
    let minus = u32::from(u16::MAX);
    // 動かす、同じ値、広げる、縮める、縁。
    configure(talk, 1, 0x3, &[80, 70]);
    configure(talk, 1, 0x3, &[80, 70]);
    configure(talk, 1, 0xC, &[260, 190]);
    configure(talk, 1, 0xC, &[170, 120]);
    configure(talk, 1, 0x10, &[5]);
    configure(talk, 1, 0x1F, &[minus, minus, 220, 160, 1]);
    talk.sync();
    // 積み方: 上、下、兄弟の上と下、TopIf・BottomIf・Opposite。
    let [second, third] = [2, 3].map(|number| talk.id(number));
    for (number, chosen, values) in [
        (2, 0x40, vec![0]),
        (2, 0x40, vec![0]),
        (2, 0x40, vec![1]),
        (2, 0x60, vec![third, 0]),
        (2, 0x60, vec![third, 1]),
        (2, 0x40, vec![2]),
        (2, 0x40, vec![3]),
        (2, 0x40, vec![4]),
        (2, 0x40, vec![4]),
        (3, 0x60, vec![second, 2]),
        (3, 0x60, vec![second, 3]),
        (3, 0x60, vec![second, 4]),
    ] {
        configure(talk, number, chosen, &values);
    }
    talk.sync();
    // bit-gravity を SouthEast・Center・Static にして大きさを変える。
    for gravity in [9, 5, 10, 1] {
        let request = talk.request(2, 0).u32(talk.id(5)).u32(0x10).u32(gravity);
        talk.send(request);
        configure(talk, 5, 0xF, &[310, 60, 140, 130]);
        configure(talk, 5, 0xF, &[300, 50, 100, 100]);
    }
    // 誤り: 兄弟だけ、知らない積み方、大きさ 0、子でない兄弟、無い窓。
    let fifth = talk.id(5);
    configure(talk, 2, 0x20, &[third]);
    configure(talk, 2, 0x40, &[5]);
    configure(talk, 2, 0x4, &[0]);
    configure(talk, 2, 0x60, &[fifth, 0]);
    configure(talk, 9, 0x1, &[0]);
    configure(talk, 2, 0x80, &[0]);
}

#[test]
fn configured_windows_match_xvfb() {
    compare(Order::Little, configured);
    compare(Order::Big, configured);
}
