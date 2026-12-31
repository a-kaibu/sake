//! `DnsRecordCopyEx` が作るレコード。

use sake_kernel32_core::codepage::{self, CodePage, utf8};

use super::record::{Data, Placement, assemble};
use super::shape::{Shape, Slot};
use super::view::{Strings, Text, View, decode};

/// 写し先に残す旗 (節、削除、「電文のまま」)。
const KEPT: u32 = 0x1_0007;
/// 番地の欄を持つレコードの旗。
const OWNS_DATA: u32 = 0x1000;

/// 文字列を写し先の版にする道具。
#[derive(Debug, Clone, Copy)]
pub struct Converting {
    /// ANSI のコードページ。
    pub ansi: CodePage,
}

impl Converting {
    /// 版 `from` の文字列を版 `to` の、終わりの 0 を持つバイトにする。直せなければ `None`。
    ///
    /// # 契約
    /// - 拒む: `from` で読めないバイトは `None`
    /// - 後: UTF-8 の相手の無いサロゲートは U+FFFD @test(converting_keeps_ascii_and_ends_with_zero)
    #[must_use]
    pub fn convert(self, text: &[u8], from: Strings, to: Strings) -> Option<Vec<u8>> {
        let Text::Units(units) = decode(text, from, self.ansi) else { return None };
        Some(match to {
            Strings::Wide => units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect(),
            Strings::Utf8 => {
                let mut bytes = utf8::encode(&units, None).bytes;
                bytes.push(0);
                bytes
            }
            Strings::Ansi => {
                let mut bytes = codepage::encode_into(&units, self.ansi, true, b'?', None).bytes.into_vec();
                bytes.push(0);
                bytes
            }
        })
    }

    /// 文字列の欄の指す先。`None` は NULL。
    fn pointed(self, source: Option<&Option<Vec<u8>>>, required: bool, from: Strings, to: Strings) -> Result<Option<Vec<u8>>, Refused> {
        if let Some(Some(text)) = source {
            let Some(converted) = self.convert(text, from, to) else { return Err(Refused) };
            return Ok(Some(converted));
        }
        if required { Err(Refused) } else { Ok(None) }
    }

    /// `view` を版 `from` から版 `to` へ写したレコード。文字列が直せないか、要る文字列が NULL なら `None`。
    ///
    /// # 契約
    /// - 拒む: 直せない文字列と、要る NULL の文字列は `None`
    /// - 後: 旗は節・削除・「電文のまま」を残し、版と持ち主の印を付ける。長さ 0 の指す先は NULL @test(copies_keep_the_header_and_convert_strings) @test(sake::guests dnsrecords::the_default_host_matches_windows)
    #[must_use]
    pub fn copy(self, view: &View, shape: &Shape, from: Strings, to: Strings) -> Option<Copied> {
        let name = match &view.name {
            Some(name) => Some(self.convert(name, from, to)?),
            None => None,
        };
        let mut data = view.data.clone();
        data.resize(usize::from(shape.length).max(shape.used()), 0);
        let mut pointers = Vec::new();
        let mut text = 0;
        let mut buffer = 0;
        for slot in &shape.slots {
            match *slot {
                Slot::Bytes { .. } => {}
                Slot::Text { at, required, .. } => {
                    let source = view.texts.get(text);
                    text = text.saturating_add(1);
                    let Ok(pointee) = self.pointed(source, required, from, to) else { return None };
                    pointers.push((at, pointee));
                }
                Slot::Buffer { at, length } => {
                    let source = view.buffers.get(buffer);
                    buffer = buffer.saturating_add(1);
                    pointers.push((at, taken(source, length)));
                }
            }
        }
        // TLSA の詰め物 (3 バイト目と 6 から 8 バイト目) は 0。
        if view.kind == 52 {
            for (position, byte) in data.iter_mut().enumerate() {
                if position == 3 || (6..9).contains(&position) {
                    *byte = 0;
                }
            }
        }
        // TKEY と TSIG の bPacketPointers は 0。
        if matches!(view.kind, 249 | 250) {
            // 四つの番地と 20 バイトの数の欄の後
            for byte in data.iter_mut().skip(sake_num::host_len(shape.width.size()).saturating_mul(4).saturating_add(20)) {
                *byte = 0;
            }
        }
        let owns = if shape.pointers { OWNS_DATA } else { 0 };
        let flags = view.flags & KEPT | to.number() << 3 | owns;
        Some(Copied { kind: view.kind, length: shape.length, flags, ttl: view.ttl, reserved: view.reserved, name, data: Data { bytes: data, pointers, width: shape.width } })
    }
}

/// 要る文字列が無いか直せないので、レコードを写せない。
struct Refused;

/// バイトの欄の指す先。長さ 0 は NULL。
fn taken(source: Option<&Option<Vec<u8>>>, length: usize) -> Option<Vec<u8>> {
    if length == 0 {
        return None;
    }
    match source {
        Some(bytes) => bytes.clone(),
        None => None,
    }
}

/// 写し先のレコード。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// 型。
    pub kind: u16,
    /// wDataLength。
    pub length: u16,
    /// 旗 (持ち主の名前の印を除く)。
    pub flags: u32,
    /// 寿命。
    pub ttl: u32,
    /// dwReserved。
    pub reserved: u32,
    /// 写した持ち主の名前 (終わりの 0 を含む)。
    pub name: Option<Vec<u8>>,
    /// データ。
    pub data: Data,
}

impl Copied {
    /// ブロックの大きさ。`shared` は持ち主の名前を前のレコードと共にするとき真。
    ///
    /// # 契約
    /// - 後: [`Copied::block`] の長さ @test(copies_keep_the_header_and_convert_strings)
    #[must_use]
    pub fn block_length(&self, shared: bool) -> usize {
        self.data.block_length(self.owned(shared))
    }

    fn owned(&self, shared: bool) -> Option<&[u8]> {
        if shared { None } else { self.name.as_deref() }
    }

    /// ブロックの中の持ち主の名前の位置。
    ///
    /// # 契約
    /// - 後: データと指す先の後ろ @test(copies_keep_the_header_and_convert_strings)
    #[must_use]
    pub fn name_offset(&self) -> usize {
        self.data.name_offset()
    }

    /// ブロックを番地 `at` に置いたときの持ち主の名前の番地 (名前が無ければ 0)。
    ///
    /// # 契約
    /// - 後: `at` から [`Copied::name_offset`] 先 @test(copies_keep_the_header_and_convert_strings)
    #[must_use]
    pub fn name_address(&self, at: u32) -> u32 {
        match self.name {
            Some(_) => at.wrapping_add(sake_num::Clamped::clamped(self.name_offset())),
            None => 0,
        }
    }

    /// 番地 `at` に置くバイト。`shared` は前のレコードの持ち主の名前の番地。
    ///
    /// # 契約
    /// - 後: 共にする名前は `shared` を指し、持ち主の印 (0x2000) が無い @test(copies_keep_the_header_and_convert_strings)
    #[must_use]
    pub fn block(&self, placement: Placement, shared: Option<u32>) -> Vec<u8> {
        let head = super::record::Head { kind: self.kind, length: self.length, flags: self.flags, ttl: self.ttl, reserved: self.reserved };
        assemble(head, &self.data, self.owned(shared.is_some()), shared, placement)
    }
}
