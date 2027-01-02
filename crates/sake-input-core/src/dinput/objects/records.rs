//! ゲストに渡す装置と部品の構造体を組み立てる。

use sake_winapi::encoding::Encoding;
use sake_num::host_len;
use super::super::caps::device_type;
use super::super::custom::Kind;
use super::super::guids::{Instance, Named, instance_guid};
use super::*;

/// 構造体の文字の形と世代。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    /// dinput.dll (dwDevType の番号が違う)。
    pub classic: bool,
    /// W の構造体。
    pub encoding: Encoding,
}

/// tszName の文字数。
pub(super) const NAME: usize = 260;

/// 呼び出し側の dwSize が、DIDEVICEINSTANCE の受け取れる大きさか。
///
/// # 契約
/// - 後: A は 0x244 と DirectX 3 の 0x230、W は 0x44C と 0x438 @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub const fn instance_size(size: u32, encoding: Encoding) -> bool {
    matches!((size, encoding), (0x244 | 0x230, Encoding::Ansi) | (0x44C | 0x438, Encoding::Wide))
}

/// 呼び出し側の dwSize が、DIDEVICEOBJECTINSTANCE の受け取れる大きさか。
///
/// # 契約
/// - 後: A は 0x13C と DirectX 3 の 0x124、W は 0x240 と 0x228 @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub const fn object_size(size: u32, encoding: Encoding) -> bool {
    matches!((size, encoding), (0x13C | 0x124, Encoding::Ansi) | (0x240 | 0x228, Encoding::Wide))
}

/// DIDEVICEINSTANCE・DIDEVICEOBJECTINSTANCE の書く中身を順に足すもの。
pub(super) struct Record {
    pub(super) bytes: Vec<u8>,
    pub(super) encoding: Encoding,
}

impl Record {
    /// dwSize で始まる中身。
    pub(super) fn new(size: u32, encoding: Encoding) -> Self {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&size.to_le_bytes());
        Self { bytes, encoding }
    }

    /// 語。
    pub(super) fn word(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// GUID。
    pub(super) fn guid(&mut self, value: [u8; 16]) {
        self.bytes.extend_from_slice(&value);
    }

    /// 260 文字の欄 (名前の後は 0)。
    pub(super) fn name(&mut self, text: &str) {
        let units = text.bytes().chain(core::iter::repeat(0)).take(NAME);
        for unit in units {
            self.bytes.push(unit);
            if self.encoding == Encoding::Wide {
                self.bytes.push(0);
            }
        }
    }

    /// 残りを 0 にして dwSize の長さにする。
    pub(super) fn sized(mut self, size: u32) -> Vec<u8> {
        self.bytes.resize(host_len(size), 0);
        self.bytes
    }
}

/// 装置 `listed` の DIDEVICEINSTANCE を `size` バイト。
///
/// # 契約
/// - 後: 長さは `size` @test(records_have_their_size) @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub fn instance(listed: Listed, form: Form, size: u32) -> Vec<u8> {
    let name = match listed.gear {
        Kind::Keyboard => "Keyboard",
        Kind::Mouse => "Mouse",
    };
    let mut record = Record::new(size, form.encoding);
    record.guid(instance_guid(Named { gear: listed.gear, instance: listed.instance }));
    record.guid(instance_guid(Named { gear: listed.gear, instance: Instance::System }));
    record.word(device_type(listed.gear, form.classic));
    record.name(name);
    record.name(name);
    record.sized(size)
}

/// オブジェクト `object` の DIDEVICEOBJECTINSTANCE を `size` バイト。
///
/// # 契約
/// - 後: 長さは `size` @test(records_have_their_size) @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub fn record(object: &Object, encoding: Encoding, size: u32) -> Vec<u8> {
    let mut record = Record::new(size, encoding);
    record.guid(object.guid);
    record.word(object.offset);
    record.word(object.id);
    record.word(object.flags);
    record.name(object.name);
    record.sized(size)
}
