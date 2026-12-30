//! DMO_MEDIA_TYPE の欄の番地。幅ごとに欄の位置が違う。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::portable::MediaTypeAt;
use sake_winapi::word::Word;

/// 一つの型: 番地と、プログラムの番地の幅。
#[derive(Clone, Copy, Debug, Save)]
pub struct Type {
    /// 型の先頭の番地。
    pub(super) at: u32,
    /// 持ち主と書式の番地の欄の幅。
    pub(super) width: Word,
}

/// 持ち主より前の欄 (二つの GUID、三つの語、書式の GUID) のバイト数。x64 の持ち主の前の詰め物は含まない。
pub(super) const HEAD: u32 = 60;

/// 型の後ろの欄の番地と長さ。二つの GUID、三つの語、書式の GUID の後に、持ち主・書式の大きさ・書式の番地が番地の幅の境に並ぶ。
#[derive(Clone, Copy)]
pub(super) struct Fields {
    /// 持ち主 `pUnk` の番地。
    pub(super) owner: u32,
    /// 書式の大きさの欄の番地。
    pub(super) format_size: u32,
    /// 書式の番地の欄の番地。
    pub(super) format: u32,
    /// 型のバイト数。
    pub(super) bytes: u32,
}

impl Type {
    /// 引数の型。
    pub(super) const fn of(arg: MediaTypeAt) -> Type {
        Type { at: arg.at().get(), width: arg.width() }
    }

    /// 欄の番地と長さ。
    pub(super) const fn fields(self) -> Fields {
        let at = self.at;
        match self.width {
            Word::Narrow => Fields { owner: at.wrapping_add(60), format_size: at.wrapping_add(64), format: at.wrapping_add(68), bytes: 72 },
            Word::Wide => Fields { owner: at.wrapping_add(64), format_size: at.wrapping_add(72), format: at.wrapping_add(80), bytes: 88 },
        }
    }

    /// 番地の欄に書くバイト。
    pub(super) fn pointer(self, value: u32) -> Vec<u8> {
        let mut bytes = value.to_le_bytes().to_vec();
        bytes.resize(host_len(self.width.size()), 0);
        bytes
    }
}
