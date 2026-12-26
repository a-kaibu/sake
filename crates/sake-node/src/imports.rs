//! JavaScript (node/sake.mjs) が与える関数と、それを安全に呼ぶ包み。
//!
//! 指し先を渡す関数は、渡した範囲だけを JavaScript が読み書きする約束である。包みは範囲を
//! Rust の slice から作るので、範囲の外を指すことは無い。

use sake::host::FileIdentity;
use sake_num::Clamped;

#[link(wasm_import_module = "sake")]
unsafe extern "C" {
    fn host_open(path: *const u8, len: usize, how: u32, out: *mut u8) -> i32;
    fn host_change(path: *const u8, len: usize, change: u32) -> i32;
    fn host_hard_link(existing: *const u8, existing_len: usize, name: *const u8, name_len: usize) -> i32;
    fn host_identify(path: *const u8, len: usize, out: *mut u8) -> i32;
    fn host_relocate(from: *const u8, from_len: usize, to: *const u8, to_len: usize, how: u32) -> i64;
    fn host_list(path: *const u8, len: usize, out: *mut u8, cap: usize) -> i64;
    fn host_close(token: u64);
    fn host_read(token: u64, offset: u64, len: u32, out: *mut u8) -> i64;
    fn host_write(token: u64, offset: u64, data: *const u8, len: u32) -> i64;
    fn host_resize(token: u64, len: u64) -> i32;
    fn host_now() -> u64;
    fn host_sleep_until(nanos: u64);
    fn host_random(out: *mut u8, len: usize) -> i32;
    fn host_wall_utc() -> u64;
    fn host_wall_bias() -> i32;
    fn host_console(stream: u32, data: *const u8, len: usize) -> i32;
    fn jit_instantiate(wasm: *const u8, len: usize, out: *mut i32, count: usize) -> i32;
    fn jit_call(module: i32, state: *mut u8, budget: u64) -> i32;
    fn jit_release(module: i32);
    fn jit_link(module: i32, slot: u32, low: u32, high: u32) -> i32;
    fn jit_unlink();
    fn jit_unlink_slot(slot: u32);
    fn jit_narrow();
    fn jit_use(side: i32);
    fn jit_drop(side: i32);
    fn jit_wide(adapter: *const u8, adapter_len: usize, chain: *const u8, chain_len: usize) -> i32;
}

/// ファイルを開く。`path` は名前を 0 で区切った道筋。成功なら (番号、在ったか、開いた後の長さ)、
/// 失敗なら失敗の番号 (`StorageError::code`)。
///
/// # 契約
/// - 拒む: JavaScript が開けなければ `Err` (失敗の番号 StorageError::code)
/// - 後: 名前を 0 で区切った道筋 `path` を開き方 `how` で開いた (番号、在ったか、開いた後の長さ、他の名前もあるか) @test(exiting_during_a_read_on_node_gives_the_same_run)
/// - 失敗: 何も変えない @test(exiting_during_a_read_on_node_gives_the_same_run)
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 手はどの値でも (閉じるだけ)
pub fn close(token: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_close(token) }
}

/// `offset` から `out` へ読む。読んだバイト数、または負の失敗の番号。
///
/// # 契約
/// - 後: `offset` から `out` へ読んだバイト数 (`out.len()` 以下)、または負の失敗の番号 @test(exiting_during_a_read_on_node_gives_the_same_run)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (読んで埋めるだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// 篩型で絞らない: 長さはどの値でも (ホストへ渡すだけ)
pub(crate) fn resize(token: u64, len: u64) -> Result<(), i32> {
    // SAFETY: 指し先を渡さない。
    let status = unsafe { host_resize(token, len) };
    if status == 0 { Ok(()) } else { Err(status) }
}

/// 始まってからの実時間 (ナノ秒)。
///
/// # 契約
/// - 後: 始まってからの実時間 (ナノ秒) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 整数を受け取らず返さない (時計を読むだけ)
pub fn now() -> u64 {
    // SAFETY: 指し先を渡さない。
    unsafe { host_now() }
}

/// 壁時計 (1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒) と、UTC から地方時を引いた分。
///
/// # 契約
/// - 後: JavaScript の Date が読んだ壁時計と、地方時のずれ (getTimezoneOffset) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 整数を受け取らず返さない (時計を読むだけ)
pub fn wall() -> (u64, i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { (host_wall_utc(), host_wall_bias()) }
}

/// `out` を乱数で埋める。0 で成功。
///
/// # 契約
/// - 後: `out` の全てを JavaScript の暗号の乱数で埋めて 0。作れなければ他の値 @test(random_bytes_on_node_differ)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (埋めるだけ)
#[flux_rs::spec(fn(&mut [u8]) -> i32)]
pub fn random(out: &mut [u8]) -> i32 {
    // SAFETY: JavaScript は `out` の `out.len()` バイトの中だけに書く。
    unsafe { host_random(out.as_mut_ptr(), out.len()) }
}

/// 実時間で `nanos` まで待つ。
///
/// # 契約
/// - 後: 実時間で `nanos` まで待つ @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 時刻はどの値でも (眠るだけ)
pub fn sleep_until(nanos: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_sleep_until(nanos) }
}

/// 標準出力 (0) か標準エラー出力 (1) へ書く。0 で成功。
///
/// # 契約
/// - 後: 標準出力 (0) か標準エラー出力 (1) へ `data` を書き、0 で成功 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
pub fn console(stream: u32, data: &[u8]) -> i32 {
    // SAFETY: JavaScript は `data` の `data.len()` バイトを読むだけである。
    unsafe { host_console(stream, data.as_ptr(), data.len()) }
}

/// まとめたブロックの module を読み込み、関数ごとの番号 (0 以上) を `out` に書く。読み込めなければ負。
///
/// # 契約
/// - 後: まとめた module `wasm` を一度だけ読み込み、その関数の順の番号 (0 以上) を `out` の全てに書いて 0、読み込めなければ負 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡し、番号を受け取るだけ)
#[flux_rs::spec(fn(&[u8], &mut [i32]) -> i32)]
pub fn instantiate(wasm: &[u8], out: &mut [i32]) -> i32 {
    // SAFETY: JavaScript は `wasm` の `wasm.len()` バイトを読み、`out` の `out.len()` 個の番号を書くだけである。
    unsafe { jit_instantiate(wasm.as_ptr(), wasm.len(), out.as_mut_ptr(), out.len()) }
}

/// ブロックの module を返す。JavaScript は `WebAssembly.Instance` への参照を消し、番号を次の
/// module に使い直す。
///
/// # 契約
/// - 後: 番号 `module` の module を JavaScript へ返す (番号は次の module に使い直される) @test(repeated_translated_runs_return_every_module_to_javascript)
///
/// 篩型で絞らない: 番号はどの値でも (解放するだけ)
pub fn release(module: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_release(module) }
}

/// ブロック `module` の `run(budget)` を呼ぶ。`state` は状態の記憶 (呼ぶ前に読まれ、返った後に
/// 書かれる)。返る理由の番号、または JavaScript の失敗なら負。
///
/// # 契約
/// - 前: `module` は instantiate が返して、まだ返していない番号。`state` の長さは、JavaScript の今の組 (narrow か wide) のつなぎの module が写す長さ @caller
/// - 後: ブロック `module` の run(`budget`) を呼んだ、返る理由の番号 (JavaScript の失敗なら負)。`state` は呼ぶ前に読まれ、返った後に書かれる @test(the_node_host_matches_windows_with_v8_compiled_blocks)
/// - 変える: state
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
#[flux_rs::spec(fn(i32, &mut [u8], u64) -> i32)]
pub fn call(module: i32, state: &mut [u8], budget: u64) -> i32 {
    // SAFETY: つなぎの module は `state` の長さ (前の契約) だけを読み書きする。呼び出しの間の
    // 呼び返しは `state` に触れない。
    unsafe { jit_call(module, state.as_mut_ptr(), budget) }
}

/// ブロック `module` の `run` を、つなぎの表の欄 `slot` に置き、欄の印を `start` (下の 32 ビット, 上の 32 ビット) にする。0 で成功、
/// 番号の module が無い・欄が表の外なら負。
///
/// # 契約
/// - 後: ブロック `module` の run をつなぎの表の欄 `slot` に置き、印を `start` にして 0。module が無いか欄が表の外なら負 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub(crate) fn link(module: i32, slot: u32, start: (u32, u32)) -> i32 {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_link(module, slot, start.0, start.1) }
}

/// つなぎの表の置いた欄を全て空にする。
///
/// # 契約
/// - 後: つなぎの表の置いた欄を全て空にする @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn unlink() {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_unlink() }
}

/// 次からの instantiate・call・link・unlink に、組 `side` を使わせる。
///
/// # 契約
/// - 前: `side` は narrow の 0 か wide が返して drop_side していない番号 @caller
/// - 後: 次からの instantiate・call・link・unlink は組 `side` を使う @test(narrow_and_wide_runs_share_one_host)
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub fn use_side(side: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_use(side) }
}

/// 64 ビットの組 `side` を捨てる。
///
/// # 契約
/// - 後: JavaScript は組 `side` を持たない @test(narrow_and_wide_runs_share_one_host)
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub fn drop_side(side: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_drop(side) }
}

/// つなぎの表の欄 `slot` を空にする。
///
/// # 契約
/// - 後: 欄 `slot` を空にする @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub fn unlink_slot(slot: u32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_unlink_slot(slot) }
}

/// 32 ビットのブロックの組 (状態の記憶・つなぎの表・受け口) を使わせる。
///
/// # 契約
/// - 後: 次からの instantiate・call・link・unlink は 32 ビットの組を使う @test(narrow_and_wide_runs_share_one_host)
pub fn narrow() {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_narrow() }
}

/// 64 ビットのブロックの新しい組を作って使わせる。`adapter` は受け口の module、`chain` はつなぎの module。
///
/// # 契約
/// - 後: 次からの instantiate・call・link・unlink は `adapter` と `chain` の組を使い、その番号 (1 以上)。V8 が読み込めなければ負で、組は前のまま @test(narrow_and_wide_runs_share_one_host)
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
pub fn wide(adapter: &[u8], chain: &[u8]) -> i32 {
    // SAFETY: JavaScript は `adapter` の `adapter.len()` バイトと `chain` の `chain.len()` バイトを読むだけである。
    unsafe { jit_wide(adapter.as_ptr(), adapter.len(), chain.as_ptr(), chain.len()) }
}
