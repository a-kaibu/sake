//! 記憶域の関数。

use super::*;

/// ファイルを開く。`path` は名前を 0 で区切った道筋。成功なら (番号、在ったか、開いた後の長さ)、
/// 失敗なら失敗の番号 (`StorageError::code`)。
///
/// # 契約
/// - 拒む: JavaScript が開けなければ `Err` (失敗の番号 StorageError::code)
/// - 後: 名前を 0 で区切った道筋 `path` を開き方 `how` で開いた (番号、在ったか、開いた後の長さ、他の名前もあるか) @test(exiting_during_a_read_on_node_gives_the_same_run)
/// - 失敗: 何も変えない @test(exiting_during_a_read_on_node_gives_the_same_run)
pub fn open(path: &[u8], how: u32) -> Result<(u64, bool, u64, bool), i32> {
    let mut out = [0u8; 18];
    // SAFETY: JavaScript は `path` の `path.len()` バイトを読み、`out` の 18 バイトを書くだけである。
    let status = unsafe { host_open(path.as_ptr(), path.len(), how, out.as_mut_ptr()) };
    if status != 0 {
        return Err(status);
    }
    let [t0, t1, t2, t3, t4, t5, t6, t7, existed, l0, l1, l2, l3, l4, l5, l6, l7, linked] = out;
    Ok((u64::from_le_bytes([t0, t1, t2, t3, t4, t5, t6, t7]), existed != 0, u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7]), linked != 0))
}

/// ディレクトリを作るか、ディレクトリかファイルを消す。`path` は名前を 0 で区切った道筋、`change` は
/// 変更の番号 (0 作る、1 ディレクトリを消す、2 ファイルを消す)。
///
/// # 契約
/// - 拒む: JavaScript が変えられなければ `Err` (失敗の番号 StorageError::code)
/// - 後: 名前を 0 で区切った道筋 `path` を変更 `change` で変えた @test(the_folders_scenario_on_node_matches_windows)
/// - 失敗: 何も変えない @test(the_folders_scenario_on_node_matches_windows)
pub fn change(path: &[u8], change: u32) -> Result<(), i32> {
    // SAFETY: JavaScript は `path` の `path.len()` バイトを読むだけである。
    let status = unsafe { host_change(path.as_ptr(), path.len(), change) };
    if status == 0 { Ok(()) } else { Err(status) }
}

/// 名前を 0 で区切った道筋 `from` を `to` へ移すか写す。`how` は移し方の番号 (1 写す、2 先を置き換える)。
///
/// # 契約
/// - 拒む: JavaScript が移せないか写せなければ `Err` (失敗の番号 StorageError::code)
/// - 後: 移したか写した後の `to` のファイルの長さ (ディレクトリは 0) @test(the_movecopy_scenario_on_node_matches_windows)
/// - 失敗: 何も変えない @test(the_movecopy_scenario_on_node_matches_windows)
pub fn relocate(from: &[u8], to: &[u8], how: u32) -> Result<u64, i64> {
    // SAFETY: JavaScript は `from` の `from.len()` バイトと `to` の `to.len()` バイトを読むだけである。
    let status = unsafe { host_relocate(from.as_ptr(), from.len(), to.as_ptr(), to.len(), how) };
    u64::try_from(status).map_err(|_| status.saturating_neg())
}

/// 名前を 0 で区切った道筋 `existing` の中身を指す名前 `name` を足す。
///
/// # 契約
/// - 拒む: JavaScript が足せなければ `Err` (失敗の番号 StorageError::code)
/// - 後: `name` が `existing` と同じ中身を指す @test(the_hardlink_scenario_on_node_matches_windows)
/// - 失敗: 何も変えない @test(the_hardlink_scenario_on_node_matches_windows)
pub fn hard_link(existing: &[u8], name: &[u8]) -> Result<(), i32> {
    // SAFETY: JavaScript は `existing` の `existing.len()` バイトと `name` の `name.len()` バイトを読むだけである。
    let status = unsafe { host_hard_link(existing.as_ptr(), existing.len(), name.as_ptr(), name.len()) };
    if status == 0 { Ok(()) } else { Err(status) }
}

/// 名前を 0 で区切った道筋 `path` のファイルの見分け。
///
/// # 契約
/// - 拒む: JavaScript が見分けられなければ `Err` (失敗の番号 StorageError::code)
/// - 後: ファイルは番号と名前の数、ディレクトリは `None` @test(the_hardlink_scenario_on_node_matches_windows)
pub fn identify(path: &[u8]) -> Result<Option<FileIdentity>, i32> {
    let mut out = [0u8; 12];
    // SAFETY: JavaScript は `path` の `path.len()` バイトを読み、`out` の 12 バイトを書くだけである。
    let status = unsafe { host_identify(path.as_ptr(), path.len(), out.as_mut_ptr()) };
    if status != 0 {
        return Err(status);
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l] = out;
    let (node, links) = (u64::from_le_bytes([a, b, c, d, e, f, g, h]), u32::from_le_bytes([i, j, k, l]));
    Ok((links != 0).then_some(FileIdentity { node, links }))
}

/// ディレクトリの中を並べた並び (各々、名前の UTF-8 の長さ u32、名前、種類 u8、長さ u64)。`path` は名前を 0 で区切った道筋
/// (根は空)。
///
/// # 契約
/// - 拒む: JavaScript が並べられなければ `Err` (失敗の番号 StorageError::code)
/// - 後: JavaScript の書いた並びのバイト (入れ物が足りなければ大きくして並べ直す) @test(the_findfile_scenario_on_node_matches_windows)
/// - 失敗: 何も変えない @test(the_findfile_scenario_on_node_matches_windows)
pub fn list(path: &[u8]) -> Result<Vec<u8>, i32> {
    let mut out = vec![0u8; 4096];
    loop {
        // SAFETY: JavaScript は `path` の `path.len()` バイトを読み、`out` の高々 `out.len()` バイトを書くだけである。
        let status = unsafe { host_list(path.as_ptr(), path.len(), out.as_mut_ptr(), out.len()) };
        let Ok(len) = usize::try_from(status) else {
            return Err(i32::clamped(status.unsigned_abs()));
        };
        if len <= out.len() {
            out.truncate(len);
            return Ok(out);
        }
        out.resize(len, 0);
    }
}

/// ファイルを閉じる。
///
/// # 契約
/// - 後: 番号 `token` のファイルを閉じる @test(exiting_during_a_read_on_node_gives_the_same_run)
pub fn close(token: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_close(token) }
}

/// `offset` から `out` へ読む。読んだバイト数、または負の失敗の番号。
///
/// # 契約
/// - 後: `offset` から `out` へ読んだバイト数 (`out.len()` 以下)、または負の失敗の番号 @test(exiting_during_a_read_on_node_gives_the_same_run)
#[flux_rs::spec(fn(u64, u64, &mut [u8]) -> i64)]
pub(crate) fn read(token: u64, offset: u64, out: &mut [u8]) -> i64 {
    let len = u32::clamped(out.len());
    // SAFETY: JavaScript は `out` の高々 `len` バイトを書くだけである (`len` は `out.len()` 以下)。
    unsafe { host_read(token, offset, len, out.as_mut_ptr()) }
}

/// `offset` へ `data` を書く。書いたバイト数、または負の失敗の番号。
///
/// # 契約
/// - 後: `offset` へ `data` を書いたバイト数、または負の失敗の番号 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub(crate) fn write(token: u64, offset: u64, data: &[u8]) -> i64 {
    let len = u32::clamped(data.len());
    // SAFETY: JavaScript は `data` の高々 `len` バイトを読むだけである。
    unsafe { host_write(token, offset, data.as_ptr(), len) }
}

/// ファイルの長さを `len` にする (切り詰めるか 0 で伸ばす)。0 か失敗の番号 (`StorageError::code`)。
///
/// # 契約
/// - 拒む: JavaScript が長さを変えられなければ `Err` (失敗の番号 StorageError::code)
/// - 後: 番号 `token` のファイルの長さを `len` にした @test(the_setend_scenario_on_node_matches_windows)
/// - 失敗: 何も変えない @test(the_setend_scenario_on_node_matches_windows)
pub(crate) fn resize(token: u64, len: u64) -> Result<(), i32> {
    // SAFETY: 指し先を渡さない。
    let status = unsafe { host_resize(token, len) };
    if status == 0 { Ok(()) } else { Err(status) }
}
