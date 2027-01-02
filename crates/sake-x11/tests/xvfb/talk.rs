//! 一つの相手との会話: 要求を組み立て、受けたものを比べる形にする。

use std::collections::BTreeSet;


use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Little,
    Big,
}

impl Order {
    pub(super) fn u16(self, bytes: &[u8]) -> u16 {
        let bytes = [bytes[0], bytes[1]];
        match self {
            Order::Little => u16::from_le_bytes(bytes),
            Order::Big => u16::from_be_bytes(bytes),
        }
    }

    pub(super) fn u32(self, bytes: &[u8]) -> u32 {
        let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
        match self {
            Order::Little => u32::from_le_bytes(bytes),
            Order::Big => u32::from_be_bytes(bytes),
        }
    }
}

pub(super) fn greeting(order: Order) -> Vec<u8> {
    let mut bytes = match order {
        Order::Little => vec![b'l', 0, 11, 0, 0, 0],
        Order::Big => vec![b'B', 0, 0, 11, 0, 0],
    };
    bytes.resize(12, 0);
    bytes
}

/// 組み立て中の要求。
pub(super) struct Request {
    pub(super) order: Order,
    pub(super) bytes: Vec<u8>,
}

impl Request {
    pub(super) fn new(order: Order, opcode: u8, data: u8) -> Request {
        Request { order, bytes: vec![opcode, data, 0, 0] }
    }

    pub(super) fn u8(mut self, value: u8) -> Request {
        self.bytes.push(value);
        self
    }

    pub(super) fn u16(mut self, value: u16) -> Request {
        self.bytes.extend(match self.order {
            Order::Little => value.to_le_bytes(),
            Order::Big => value.to_be_bytes(),
        });
        self
    }

    pub(super) fn i16(self, value: i16) -> Request {
        self.u16(u16::from_ne_bytes(value.to_ne_bytes()))
    }

    pub(super) fn u32(mut self, value: u32) -> Request {
        self.bytes.extend(match self.order {
            Order::Little => value.to_le_bytes(),
            Order::Big => value.to_be_bytes(),
        });
        self
    }

    pub(super) fn padded(mut self, value: &[u8]) -> Request {
        self.bytes.extend_from_slice(value);
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        // 長い形で送る要求は、この欄を後で 0 にする。
        let units = u16::try_from(self.bytes.len() / 4).unwrap_or(0);
        let units = match self.order {
            Order::Little => units.to_le_bytes(),
            Order::Big => units.to_be_bytes(),
        };
        self.bytes[2..4].copy_from_slice(&units);
        self.bytes
    }
}

/// 一つの相手との会話。
pub(super) struct Talk<'a> {
    pub(super) target: &'a mut dyn Target,
    pub(super) order: Order,
    pub(super) base: u32,
    pub(super) mask: u32,
    pub(super) root: u32,
    /// 画面の始めの色の表。
    pub(super) colormap: u32,
    pub(super) sent: u16,
    pub(super) heard: Vec<Vec<u8>>,
    /// `InternAtom` の要求の番号。返事の名前の番号は、前から決まった 68 の後ではサーバーが選ぶ。
    pub(super) interned: BTreeSet<u16>,
    /// `QueryFont` の要求の番号。返事の性質の名前の番号はサーバーが選ぶ。
    pub(super) fonts: BTreeSet<u16>,
    /// `ListInstalledColormaps` の要求の番号。返事の使わない欄に Xorg は残りの値を送る。
    pub(super) installed: BTreeSet<u16>,
}

impl<'a> Talk<'a> {
    pub(super) fn new(target: &'a mut dyn Target, order: Order, setup: &[u8]) -> Talk<'a> {
        let base = order.u32(&setup[12..16]);
        let mask = order.u32(&setup[16..20]);
        let vendor = usize::from(order.u16(&setup[24..26]));
        let formats = usize::from(setup[29]);
        let screen = vendor.next_multiple_of(4).saturating_add(formats.saturating_mul(8)).saturating_add(40);
        let root = order.u32(&setup[screen..]);
        let colormap = order.u32(&setup[screen.saturating_add(4)..]);
        Talk { target, order, base, mask, root, colormap, sent: 0, heard: Vec::new(), interned: BTreeSet::new(), fonts: BTreeSet::new(), installed: BTreeSet::new() }
    }

    pub(super) fn id(&self, number: u32) -> u32 {
        self.base.wrapping_add(number)
    }

    pub(super) fn request(&self, opcode: u8, data: u8) -> Request {
        Request::new(self.order, opcode, data)
    }

    pub(super) fn send(&mut self, request: Request) {
        self.sent = self.sent.wrapping_add(1);
        match request.bytes.first() {
            Some(16) => {
                self.interned.insert(self.sent);
            }
            Some(47) => {
                self.fonts.insert(self.sent);
            }
            Some(83) => {
                self.installed.insert(self.sent);
            }
            _ => {}
        }
        self.target.send(&request.finish());
    }

    /// BIG-REQUESTS の形 (長さの欄が 0 で、次の 4 バイトが長さ) で送る。`units` は名乗る長さ (4 バイト単位)。
    pub(super) fn send_long(&mut self, request: Request, units: Option<u32>) {
        self.sent = self.sent.wrapping_add(1);
        let mut bytes = request.finish();
        let units = units.unwrap_or_else(|| u32::try_from(bytes.len() / 4).unwrap().wrapping_add(1));
        bytes[2..4].fill(0);
        let units = match self.order {
            Order::Little => units.to_le_bytes(),
            Order::Big => units.to_be_bytes(),
        };
        bytes.splice(4..4, units);
        self.target.send(&bytes);
    }

    /// 返事の来る要求 (GetInputFocus) を送り、その返事までを受ける。
    pub(super) fn sync(&mut self) {
        let request = self.request(43, 0);
        self.send(request);
        loop {
            let target = &mut *self.target;
            let packet = packet(|length| target.receive(length), self.order);
            let last = packet[0] == 1 && self.order.u16(&packet[2..4]) == self.sent;
            if packet[0] != MAPPING_NOTIFY {
                self.heard.push(packet);
            }
            if last {
                return;
            }
        }
    }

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
                for &at in ids {
                    rename(&mut packet, at);
                }
                // 値の欄に意味の無い誤り (Request・Match・Access・Name・Length) は、Xorg が前の値を残す。
                if packet[0] == 0 && [1, 8, 10, 15, 16].contains(&packet[1]) {
                    packet[4..8].fill(0);
                }
                // `XISelectEvents` と `XIGetProperty` の `BadDevice` は、Xorg が値の欄を書かない。
                if packet[0] == 0 && packet[1] == 129 && packet[10] == 131 && [46, 59].contains(&self.order.u16(&packet[8..10])) {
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

/// `script` を両方に送り、受けたものを比べる。
pub(super) fn compare(order: Order, script: impl Fn(&mut Talk<'_>)) {
    let (mut real, setup) = Xvfb::start(order);
    let mut wanted = Talk::new(&mut real, order, &setup);
    script(&mut wanted);
    wanted.sync();
    let wanted = wanted.normalized();
    let (mut sake, setup) = Sake::start(order);
    let mut seen = Talk::new(&mut sake, order, &setup);
    script(&mut seen);
    seen.sync();
    let seen = seen.normalized();
    for (index, (wanted, seen)) in wanted.iter().zip(&seen).enumerate() {
        assert_eq!(seen, wanted, "{order:?} の {index} 番目");
    }
    assert_eq!(seen.len(), wanted.len(), "{order:?}");
}
