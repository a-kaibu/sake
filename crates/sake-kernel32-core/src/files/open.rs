//! CreateFile の引数の判定: 求める権利、属性と旗、属性のために拒む開き方と、開いた後の属性の印。
//!
//! どれも guest の実機の答えに合わせる。開くこと自体 (記憶域、表、ハンドル) は sake の `win::kernel32::open`。

use crate::files::attributes::{self, Attributes, Marks};
use crate::files::opening::{Access, SecurityRights};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// GENERIC_READ。
pub const GENERIC_READ: u32 = 0x8000_0000;
/// GENERIC_WRITE。
pub const GENERIC_WRITE: u32 = 0x4000_0000;
/// GENERIC_ALL。
pub const GENERIC_ALL: u32 = 0x1000_0000;
/// FILE_READ_DATA。
pub const FILE_READ_DATA: u32 = 0x1;
/// FILE_WRITE_DATA。
pub const FILE_WRITE_DATA: u32 = 0x2;
/// FILE_APPEND_DATA。
pub const FILE_APPEND_DATA: u32 = 0x4;
/// FILE_WRITE_ATTRIBUTES。
pub const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
/// DELETE。
pub const DELETE: u32 = 0x1_0000;
/// READ_CONTROL。
pub const READ_CONTROL: u32 = 0x2_0000;
/// WRITE_DAC。
pub const WRITE_DAC: u32 = 0x4_0000;
/// WRITE_OWNER。
pub const WRITE_OWNER: u32 = 0x8_0000;
/// 開き方の答えを変えない権利: 拡張属性の読み書き、属性を読む (CreateFile はいつも足す)、記述子を読む、待つ (同じく足す)。
pub const SILENT_RIGHTS: u32 = 0x8 | 0x10 | 0x80 | 0x2_0000 | 0x10_0000;
/// 作るときに渡せると測った属性 (guest/fileattr.golden の create.*。READONLY・HIDDEN・SYSTEM・TEMPORARY・OFFLINE は
/// 作ったファイルに残り、ARCHIVE・NORMAL・NOT_CONTENT_INDEXED・DIRECTORY・COMPRESSED・DEVICE は残らない)。
pub const CREATE_ATTRIBUTES: u32 = 0x1 | 0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x800 | 0x1000 | 0x2000;
/// FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS: 読み方の手掛かりで、開き方と読み書きの答えを変えない
/// (guest/sysmisc.golden の hint.*)。
pub const ACCESS_HINTS: u32 = 0x0800_0000 | 0x1000_0000;
/// FILE_FLAG_WRITE_THROUGH: 書いたバイトが記憶域へ届いてから WriteFile が戻る。sake の WriteFile はいつも記憶域の書き込みが済むのを
/// 待って戻るので、開き方と読み書きの答えを変えない (guest/writethru.golden)。
pub const WRITE_THROUGH: u32 = 0x8000_0000;
/// FILE_FLAG_OVERLAPPED: 読み書きの位置を OVERLAPPED で渡す (OVERLAPPED の扱い)。
pub const OVERLAPPED: u32 = 0x4000_0000;
/// FILE_FLAG_BACKUP_SEMANTICS: ディレクトリを開くための旗。ディレクトリでないファイルの開き方と読み書きの答えは変えない
/// (guest/backupsem.golden)。
pub const BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// 再解析点そのものを開く旗。sake のファイルに再解析点は無いので、開く先は変わらない (guest/reparse.golden)。
pub const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// FILE_FLAG_DELETE_ON_CLOSE: 最後のハンドルを閉じるとファイルが消える (guest/closedel.golden)。
pub const DELETE_ON_CLOSE: u32 = 0x0400_0000;
/// CREATE_NEW。
pub const CREATE_NEW: u32 = 1;
/// CREATE_ALWAYS。
pub const CREATE_ALWAYS: u32 = 2;
/// OPEN_EXISTING。
pub const OPEN_EXISTING: u32 = 3;
/// OPEN_ALWAYS。
pub const OPEN_ALWAYS: u32 = 4;
/// TRUNCATE_EXISTING。
pub const TRUNCATE_EXISTING: u32 = 5;

/// CreateFile の属性と旗 `flags` が、測った属性と読み方の手掛かりだけか。
///
/// # 契約
/// - 後: `CREATE_ATTRIBUTES`・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED・FILE_FLAG_BACKUP_SEMANTICS・FILE_FLAG_DELETE_ON_CLOSE・FILE_FLAG_OPEN_REPARSE_POINT の他のビットが無ければ真 (ENCRYPTED などの属性と他の旗は偽) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests writethru::the_default_host_matches_windows) @test(sake::guests reparse::the_default_host_matches_windows) @kani(create_file_hint_flags)
/// - 変える: なし
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn plain_attributes(flags: u32) -> bool {
    flags & !(CREATE_ATTRIBUTES | ACCESS_HINTS | WRITE_THROUGH | OVERLAPPED | BACKUP_SEMANTICS | DELETE_ON_CLOSE | OPEN_REPARSE_POINT) == 0
}

/// 求めた権利 `access` のアクセス。`vanishes` (FILE_FLAG_DELETE_ON_CLOSE) なら消す権利を足す。
///
/// # 契約
/// - 拒む: 測っていない権利は `None`: 書く位置を選べない FILE_APPEND_DATA だけのもの、実行・中のものを消す・許される限りの権利
/// - 後: GENERIC_READ・FILE_READ_DATA なら読め、GENERIC_WRITE・FILE_WRITE_DATA なら書け、DELETE か `vanishes` なら消せ、GENERIC_WRITE・FILE_WRITE_ATTRIBUTES なら属性と時刻を変えられる。GENERIC_ALL は全て。READ_CONTROL か GENERIC_READ・WRITE・ALL なら記述子を読め、WRITE_DAC・WRITE_OWNER は GENERIC_ALL か名指しで持つ (guest/handlesec.golden の access) @test(sake::guests handlesec::the_default_host_matches_windows) @test(sake::guests fileinfo::the_default_host_matches_windows) @test(sake::guests filerights::the_default_host_matches_windows) @kani(create_file_rights)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn rights(access: u32, vanishes: bool) -> Option<Access> {
    const KNOWN: u32 = GENERIC_READ | GENERIC_WRITE | GENERIC_ALL | FILE_READ_DATA | FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_ATTRIBUTES | DELETE | SILENT_RIGHTS | WRITE_DAC | WRITE_OWNER;
    let write = access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA) != 0;
    if access & !KNOWN != 0 || (access & FILE_APPEND_DATA != 0 && !write) {
        return None;
    }
    Some(Access {
        read: access & (GENERIC_READ | GENERIC_ALL | FILE_READ_DATA) != 0,
        write,
        delete: vanishes || access & (GENERIC_ALL | DELETE) != 0,
        attributes: access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_ATTRIBUTES) != 0,
        security: SecurityRights {
            read_control: access & (READ_CONTROL | GENERIC_READ | GENERIC_WRITE | GENERIC_ALL) != 0,
            write_dac: access & (WRITE_DAC | GENERIC_ALL) != 0,
            write_owner: access & (WRITE_OWNER | GENERIC_ALL) != 0,
        },
    })
}

/// 呼び出しの開き方と属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// `dwCreationDisposition`。
    pub how: u32,
    /// `dwFlagsAndAttributes`。
    pub flags: u32,
}

/// 閉じると消えるファイルとして、`asked` の属性と開き方で開くと、読み取り専用のために拒まれるか。`marks` は前からあるファイルの印、
/// `missing` はファイルが無いか。
///
/// # 契約
/// - 後: 前からあるファイルが READONLY を持つか、無いファイルを READONLY を渡して作るなら真。在るファイルは渡した属性を見ない (CREATE_ALWAYS で置き換えても開ける、guest/closedel.golden の over.how=2)。CREATE_NEW で在るファイルは、在ることを先に答えるので偽 @test(sake::guests closedel::the_default_host_matches_windows) @kani(create_file_vanishing_readonly)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
#[must_use]
pub const fn undeletable(marks: Option<Marks>, missing: bool, asked: Asked) -> bool {
    let Asked { how, flags } = asked;
    let makes = missing && how != OPEN_EXISTING && how != TRUNCATE_EXISTING;
    let guarded = !missing && how != CREATE_NEW && matches!(marks, Some(Marks::File(marks)) if marks.any(attributes::READONLY));
    guarded || (makes && flags & attributes::READONLY != 0)
}

/// 前からあるファイルの印 `marks` を、書くか (`write`)、`asked` の開き方と属性で開くと、属性のために拒まれるか。
///
/// # 契約
/// - 後: CREATE_NEW なら偽 (在ることを先に答える @test(sake::guests d3dfiles::the_default_host_matches_windows))。READONLY のファイルを書くか CREATE_ALWAYS・TRUNCATE_EXISTING で開くか、HIDDEN か SYSTEM のファイルをその属性を渡さずに CREATE_ALWAYS で開くなら真 (guest/fileattr.golden の attr.readonly.*・over.*) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(create_file_refuses_marked_files)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
#[must_use]
pub const fn refused(marks: Option<Marks>, write: bool, asked: Asked) -> bool {
    let Asked { how, flags } = asked;
    let Some(Marks::File(marks)) = marks else {
        return false;
    };
    let replaces = how == CREATE_ALWAYS || how == TRUNCATE_EXISTING;
    (how != CREATE_NEW && marks.any(attributes::READONLY) && (write || replaces)) || (how == CREATE_ALWAYS && marks.any((attributes::HIDDEN | attributes::SYSTEM) & !flags))
}

/// 開いたファイルの新しい印。
///
/// 前に無かったファイルは渡した属性 `flags` で作った印、CREATE_ALWAYS で置き換えたファイルは
/// 前の印 `before` (覚えていなければ作った直後の印) にそれを足したもの、TRUNCATE_EXISTING で切り詰めたファイルは前の印に
/// ARCHIVE を足したもの、他は変えない (guest/fileattr.golden の create.*・over.*)。
///
/// # 契約
/// - 拒む: 前からあるファイルを CREATE_ALWAYS・TRUNCATE_EXISTING の他で開いたなら `None` (変えない)
/// - 後: 前に無ければ `Attributes::created(flags)`、CREATE_ALWAYS なら前の印の `recreated(flags)`、TRUNCATE_EXISTING なら前の印の `archived` @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows) @kani(create_file_replaces_attributes)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
#[must_use]
pub const fn marks_after(before: Option<Marks>, existed: bool, asked: Asked) -> Option<Attributes> {
    let Asked { how, flags } = asked;
    if !existed {
        return Some(Attributes::created(flags));
    }
    let before = Marks::file_or(before, Attributes::FRESH_FILE);
    match how {
        CREATE_ALWAYS => Some(before.recreated(flags)),
        // 切り詰めたファイルは ARCHIVE を持つ (over.hidden.truncate_plain)。
        TRUNCATE_EXISTING => Some(before.archived()),
        _ => None,
    }
}
