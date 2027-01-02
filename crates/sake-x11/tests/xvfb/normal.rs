//! 受けたものを、サーバーごとに違う値を除いた形にする。

use super::*;

impl Talk<'_> {
    /// サーバーの選ぶ番号を置き換え、使わない欄と時刻を 0 にした形。
    pub(super) fn normalized(&self) -> Vec<Vec<u8>> {
        let rename = |packet: &mut Vec<u8>, at: usize| {
            let Some(field) = packet.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) else { return };
            let id = self.order.u32(&*field);
            let renamed = if id == self.root {
                0xFFFF_0000
            } else if id & !self.mask == self.base {
                0xEE00_0000 | (id & self.mask)
            } else {
                return;
            };
            *field = renamed.to_be_bytes();
        };
        let mut atoms = Vec::new();
        self.heard
            .iter()
            .map(|packet| {
                let mut packet = packet.clone();
                if packet[0] == 35 {
                    // 拡張の出来事: 時刻を 0 にし、出入り・焦点・ボタン・キー・動きはウィンドウの番号を付け直す。
                    packet[12..16].fill(0);
                    // 出入りと焦点の出来事を別のバイトの順で送るとき、Xorg は決まった欄だけを写すので、
                    // 後ろのボタンの mask は送る領域に残っていた値になる。
                    if matches!(self.order, Order::Big) && (7..=10).contains(&self.order.u16(&packet[8..10])) {
                        packet[72..].fill(0);
                    }
                    if self.order.u16(&packet[8..10]) != 1 {
                        for at in [20, 24, 28] {
                            rename(&mut packet, at);
                        }
                    }
                    return packet;
                }
                // XKB の出来事: 時刻を 0 にする。
                if packet[0] & 0x7F == 85 {
                    packet[4..8].fill(0);
                    return packet;
                }
                // (欄の位置, 使う長さ)
                let (ids, used): (&[usize], usize) = match packet[0] {
                    0 | 14 => (&[4], 11),
                    1 => (&[8, 12, 32, 36, 40], packet.len()),
                    2..=6 => (&[8, 12, 16], 31),
                7 | 8 => (&[8, 12, 16], 32),
                    12 => (&[4], 18),
                    13 => (&[4], 21),
                    16 => (&[4, 8], 23),
                    9 | 10 | 15 => (&[4], 9),
                    21 => (&[4, 8, 12], 21),
                    22 => (&[4, 8, 12], 27),
                    26 => (&[4, 8, 12], 17),
                    24 => (&[4, 8], 16),
                    17 => (&[4, 8], 12),
                    18 | 19 => (&[4, 8], 13),
                    28 => (&[4], 17),
                    29 => (&[8], 16),
                    30 => (&[8, 12], 28),
                    31 => (&[8], 24),
                    32 => (&[4, 8], 14),
                    // `SendEvent` で送った出来事。番号があれば付け直し、中身は全部比べる。
                    0x80.. => (&[4, 8, 12], 32),
                    other => panic!("知らない出来事 {other}: {packet:?}"),
                };
                let keymap = packet[0] == 1 && self.keymapped.contains(&self.order.u16(&packet[2..4]));
                for &at in ids.iter().filter(|_| !keymap) {
                    rename(&mut packet, at);
                }
                // 値の欄に意味の無い誤り (Request・Match・Access・Name・Length) は、Xorg が前の値を残す。
                if packet[0] == 0 && [1, 8, 10, 15, 16].contains(&packet[1]) {
                    packet[4..8].fill(0);
                }
                // `OpenDevice`・`CloseDevice`・`XIGrabDevice`・`XIUngrabDevice`・`XIChangeCursor`・`XISelectEvents`・`XIGetProperty` の `BadDevice` は、Xorg が値の欄を書かない。
                if packet[0] == 0 && packet[1] == 129 && packet[10] == 131 && [3, 4, 42, 46, 51, 52, 59].contains(&self.order.u16(&packet[8..10])) {
                    packet[4..8].fill(0);
                }
                // 出来事の 2 バイト目を使わないもの。
                if [12, 13, 14, 15, 16, 17, 18, 19, 21, 22, 24, 26, 28, 29, 30, 31, 32].contains(&packet[0]) {
                    packet[1] = 0;
                }
                if packet[0] == 1 && self.fonts.contains(&self.order.u16(&packet[2..4])) {
                    // 性質の名前は番号でなく中身を [`font_names`] で比べる。名前の値の番号も同じ。
                    let count = usize::from(self.order.u16(&packet[46..48]));
                    for property in packet[60..].chunks_mut(8).take(count) {
                        property[..4].fill(0);
                        if self.order.u32(&property[4..]) > 68 {
                            property[4..].fill(0);
                        }
                    }
                }
                if packet[0] == 1 && self.installed.contains(&self.order.u16(&packet[2..4])) {
                    packet[1] = 0;
                    packet[10..32].fill(0);
                }
                if packet[0] == 1 && self.interned.contains(&self.order.u16(&packet[2..4])) {
                    let atom = self.order.u32(&packet[8..12]);
                    if atom > 68 {
                        if !atoms.contains(&atom) {
                            atoms.push(atom);
                        }
                        let nth = atoms.iter().position(|known| *known == atom).unwrap();
                        packet[8..12].copy_from_slice(&(0xAA00_0000 | u32::try_from(nth).unwrap()).to_be_bytes());
                    }
                }
                packet[used..].fill(0);
                match packet[0] {
                    2..=8 | 29 => packet[4..8].fill(0),
                    28 => packet[12..16].fill(0),
                    _ => {}
                }
                packet
            })
            .collect()
    }
}
