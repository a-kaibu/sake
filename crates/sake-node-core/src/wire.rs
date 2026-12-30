//! JavaScript (node/runtime/namespace.mjs など) と受け渡す番号とバイトの形。

use kome::HostError;
use sake_host::{Change, Create, FileIdentity, HostPath, Listed, ListedKind, OpenHow, Relocate, Relocation, StorageError};
use sake_isa::Addr64;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;

/// JavaScript の失敗の番号 (`StorageError::code`) を戻す。知らない番号は止める失敗にする。
fn refusal<N: TryInto<u32>>(code: N) -> StorageError {
    code.try_into().ok().and_then(|code| StorageError::from_code(HostError::new(code))).absent(Absent::NotFound, StorageError::Failed)
}

/// 済めば 0、済まなければ失敗の番号を返す関数の答え。
///
/// # 契約
/// - 拒む: 0 でなければ、その番号の失敗。知らない番号は [`StorageError::Failed`] @test(an_unknown_number_is_a_failure_that_stops)
/// - 後: 0 なら済んだ @test(every_failure_comes_back_from_its_number)
pub fn settled(status: i32) -> Result<(), StorageError> {
    if status == 0 { Ok(()) } else { Err(refusal(status)) }
}

/// 0 以上の量か、負にした失敗の番号を返す関数の答え。
///
/// # 契約
/// - 拒む: 負なら、符号を外した番号の失敗。知らない番号は [`StorageError::Failed`] @test(an_unknown_number_is_a_failure_that_stops)
/// - 後: 0 以上ならその量 @test(every_failure_comes_back_from_its_number)
pub fn amount(status: i64) -> Result<u64, StorageError> {
    u64::try_from(status).map_err(|_| refusal(status.unsigned_abs()))
}

/// 開き方の番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る。
///
/// # 契約
/// - 後: 開き方の各々の印の和。違う開き方は違う番号 @test(different_ways_have_different_numbers)
#[must_use]
pub const fn opening(how: OpenHow) -> u32 {
    let create = match how.create {
        Create::Never => 0,
        Create::IfMissing => 8,
        Create::New => 16,
    };
    (if how.read { 1 } else { 0 }) | (if how.write { 2 } else { 0 }) | (if how.truncate { 4 } else { 0 }) | create
}

/// 変更の番号: 0 ディレクトリを作る、1 ディレクトリを消す、2 ファイルを消す、3 途中のディレクトリも作る。
///
/// # 契約
/// - 後: 違う変更は違う番号 @test(different_ways_have_different_numbers)
#[must_use]
pub const fn changing(change: Change) -> u32 {
    match change {
        Change::CreateDirectory => 0,
        Change::RemoveDirectory => 1,
        Change::RemoveFile => 2,
        Change::CreateTree => 3,
    }
}

/// 移し方の番号: 1 写す、2 先に在るファイルを置き換える、4 中身を 0 にして写す。
///
/// # 契約
/// - 後: 写すなら 1、0 で埋めて写すなら 5、置き換えるなら 2 を足した番号 @test(different_ways_have_different_numbers)
#[must_use]
pub const fn relocating(how: Relocation) -> u32 {
    let copy = match how.how {
        Relocate::Move => 0,
        Relocate::Copy => 1,
        Relocate::Reserve => 5,
    };
    copy | if how.replace { 2 } else { 0 }
}

/// 道筋の名前 (WTF-8) を 0 で区切って繋いだバイト (JavaScript の `names` が分ける)。名前は 0 を含まない
/// (ゲストの文字列の終わりの 0 は名前に入らず、`resolve` は制御文字の名前を拒む)。
///
/// # 契約
/// - 後: 各々の名前の WTF-8 のバイトを 0 で繋いだ並び。根は空 @test(a_path_is_split_back_into_its_names)
#[must_use]
pub fn names(path: &HostPath) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (at, part) in path.parts().iter().enumerate() {
        if at > 0 {
            bytes.push(0);
        }
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes
}

/// JavaScript の書いた並び (各々、名前の WTF-8 の長さ u32、名前、種類 u8 (0 ファイル、1 ディレクトリ)、長さ u64) を読む。
///
/// # 契約
/// - 拒む: 途中で切れた並び、WTF-8 でない名前、知らない種類は `None`
/// - 後: 並びの順の名前と種類 @test(a_listing_is_read_back_and_a_cut_one_is_refused)
#[must_use]
pub fn listing(bytes: &[u8]) -> Option<Vec<Listed>> {
    let mut listed = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, after) = rest.split_first_chunk::<4>()?;
        let len = usize::try_from(u32::from_le_bytes(*len)).ok()?;
        let (name, after) = after.split_at_checked(len)?;
        let (kind, after) = after.split_first()?;
        let (size, after) = after.split_first_chunk::<8>()?;
        let name = Wtf8::from_bytes(name.to_vec())?;
        let kind = match kind {
            0 => ListedKind::File { len: u64::from_le_bytes(*size) },
            1 => ListedKind::Directory,
            _ => return None,
        };
        listed.push(Listed { name, kind });
        rest = after;
    }
    Some(listed)
}

/// JavaScript の書いた、ファイルの見分け (番号 u64、名前の数 u32)。
///
/// # 契約
/// - 後: 名前の数が 0 ならディレクトリで `None`、他はその番号と名前の数 @test(a_file_with_no_names_is_a_directory)
#[must_use]
pub fn identity(bytes: [u8; 12]) -> Option<FileIdentity> {
    let [a, b, c, d, e, f, g, h, i, j, k, l] = bytes;
    let (node, links) = (u64::from_le_bytes([a, b, c, d, e, f, g, h]), u32::from_le_bytes([i, j, k, l]));
    (links != 0).then_some(FileIdentity { node, links })
}

/// 受け口の `jit_load`・`jit_store` が扱う幅 (1・2・4 バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 1 バイト。
    Byte,
    /// 2 バイト。
    Half,
    /// 4 バイト。
    Word,
}

impl Width {
    /// バイト数 `len` の幅。
    ///
    /// # 契約
    /// - 拒む: 1・2・4 でなければ `None`
    /// - 後: その幅 @test(a_loaded_word_keeps_only_its_bytes)
    #[must_use]
    pub const fn of(len: u32) -> Option<Width> {
        match len {
            1 => Some(Width::Byte),
            2 => Some(Width::Half),
            4 => Some(Width::Word),
            _ => None,
        }
    }

    /// 受け渡しの領域の初めの 4 バイトから、この幅の値。
    ///
    /// # 契約
    /// - 後: 幅の分のリトルエンディアンの値で、上位は 0 @test(a_loaded_word_keeps_only_its_bytes)
    #[must_use]
    pub const fn read(self, bytes: [u8; 4]) -> u32 {
        let [a, b, c, d] = bytes;
        match self {
            Width::Byte => u32::from_le_bytes([a, 0, 0, 0]),
            Width::Half => u32::from_le_bytes([a, b, 0, 0]),
            Width::Word => u32::from_le_bytes([a, b, c, d]),
        }
    }
}

/// つなぎの表の欄の印にする番地の、下位と上位の 32 ビット。
///
/// # 契約
/// - 後: 上位を 32 ビット左へずらして下位を足すと元の番地 @test(an_address_is_its_two_halves)
#[must_use]
pub const fn halves(address: Addr64) -> (u32, u32) {
    let [a, b, c, d, e, f, g, h] = address.get().to_le_bytes();
    (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]))
}

#[cfg(test)]
mod tests;
