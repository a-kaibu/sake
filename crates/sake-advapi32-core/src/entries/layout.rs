//! EXPLICIT_ACCESS・TRUSTEE・OBJECTS_AND_SID・OBJECTS_AND_NAME の欄の読み方。番地の欄は呼んだ側の番地の幅 (4 か 8 バイト)。

use sake_winapi::word::Word;
use sake_num::{Absent, OrAbsent as _};

/// EXPLICIT_ACCESS の 1 つ。
#[derive(Clone, Copy, Debug)]
pub struct Explicit {
    /// 権利。
    pub mask: u32,
    /// 仕方の番号。
    pub mode: u32,
    /// 継承の旗の語。
    pub inheritance: u32,
    /// TRUSTEE の MultipleTrusteeOperation。
    pub operation: u32,
    /// TRUSTEE の TrusteeForm。
    pub form: u32,
    /// TRUSTEE の ptstrName の値。
    pub name: u64,
}

impl Explicit {
    /// 構造体のバイト数 (32 ビットは 32、x64 は 48)。
    #[must_use]
    pub const fn bytes(width: Word) -> u32 {
        if width.is_wide() { 48 } else { 32 }
    }

    /// 並びの先頭 `list` の、番号 `index` の構造体の番地。
    #[must_use]
    pub const fn at(list: u32, Position(index): Position, width: Word) -> u32 {
        list.wrapping_add(index.wrapping_mul(Self::bytes(width)))
    }

    /// 32 ビットの 32 バイトか、x64 の 48 バイトから。
    #[must_use]
    pub fn read(bytes: &[u8], width: Word) -> Self {
        let [operation, form, name] = if width.is_wide() { [24, 28, 40] } else { [16, 20, 28] };
        Self {
            mask: word(bytes, 0),
            mode: word(bytes, 4),
            inheritance: word(bytes, 8),
            operation: word(bytes, operation),
            form: word(bytes, form),
            name: pointer(bytes, name, width),
        }
    }
}

/// `bytes` の `at` バイト目の little endian の語。外は 0。
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes.get(at..).and_then(<[u8]>::first_chunk::<4>).copied().absent(Absent::PastEnd, [0; 4]))
}

/// `bytes` の `at` バイト目の番地の欄。
fn pointer(bytes: &[u8], at: usize, width: Word) -> u64 {
    let high = if width.is_wide() { word(bytes, at.saturating_add(4)) } else { 0 };
    u64::from(word(bytes, at)) | (u64::from(high) << 32)
}

/// 並びの中の番号。
#[derive(Clone, Copy, Debug)]
pub struct Position(pub u32);

/// 型付きの項目の、権利と SID の間のバイト: ObjectsPresent と、そのビット 1・2 の言う GUID。
fn object_part(present: u32, [object, inherited]: [[u32; 4]; 2]) -> Vec<u8> {
    let mut words = vec![present];
    if present & 1 != 0 {
        words.extend(object);
    }
    if present & 2 != 0 {
        words.extend(inherited);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// OBJECTS_AND_SID の欄。
#[derive(Clone, Copy, Debug)]
pub struct ObjectsAndSid {
    /// ObjectsPresent。
    pub present: u32,
    /// 型と、引き継ぐ型の GUID の語。
    pub guids: [[u32; 4]; 2],
    /// pSid の値。
    pub sid: u64,
}

impl ObjectsAndSid {
    /// 32 ビットの 40 バイトか、x64 の 48 バイトから。
    #[must_use]
    pub fn read(bytes: &[u8], width: Word) -> Self {
        let guid = |start: usize| [0, 4, 8, 12].map(|offset| word(bytes, start.saturating_add(offset)));
        Self { present: word(bytes, 0), guids: [guid(4), guid(20)], sid: pointer(bytes, if width.is_wide() { 40 } else { 36 }, width) }
    }

    /// 構造体 `at` の SID の番地の欄。Windows はここを先に読む。
    #[must_use]
    pub const fn sid_field(at: u32, width: Word) -> u32 {
        at.wrapping_add(if width.is_wide() { 40 } else { 36 })
    }

    /// 型付きの項目の、権利と SID の間のバイトと、SID の番地。
    #[must_use]
    pub fn split(&self) -> (Vec<u8>, u64) {
        (object_part(self.present, self.guids), self.sid)
    }
}

/// OBJECTS_AND_NAME の欄のうち、読むもの。
#[derive(Clone, Copy, Debug)]
pub struct ObjectsAndName {
    /// ObjectsPresent。
    pub present: u32,
    /// 持ち主の名前の番地。
    pub name: u64,
}

impl ObjectsAndName {
    /// 32 ビットの 20 バイトか、x64 の 32 バイトから。
    #[must_use]
    pub fn read(bytes: &[u8], width: Word) -> Self {
        Self { present: word(bytes, 0), name: pointer(bytes, if width.is_wide() { 24 } else { 16 }, width) }
    }

    /// 型の名前を引くか (ObjectsPresent のビット 1・2)。ディレクトリのサービスが無いので、引くなら SetEntriesInAcl は断る
    /// (名前の番地が NULL でも)。
    #[must_use]
    pub const fn names_type(&self) -> bool {
        self.present & 3 != 0
    }

    /// 型付きの項目の、権利と SID の間のバイトと、持ち主の名前の番地。
    #[must_use]
    pub fn split(&self) -> (Vec<u8>, u64) {
        (object_part(self.present, [[0; 4]; 2]), self.name)
    }
}
