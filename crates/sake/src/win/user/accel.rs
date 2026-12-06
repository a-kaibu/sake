//! 資源のアクセラレータの表: LoadAcceleratorsA・CopyAcceleratorTableA。
//!
//! 全て Windows 実機 (guest/accel.golden) で測った。表は (モジュール, 名前) ごとに一つの共有のハンドルで、
//! 何度読んでも (名前の大文字と小文字を変えても、モジュールが NULL でも実行ファイルの表を) 同じハンドルを返し、
//! 最後のエラーを変えない。無い名前と番号は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! CopyAcceleratorTableA は表の終わりの印 (fVirt の 0x80) を除いた行を、入れ物の行の数まで写す。

use std::collections::BTreeMap;

use super::rescursor::{Name, read_name, single};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// アクセラレータの表の関数。
pub static APIS: [Api; 2] = [
    api!("user32", "LoadAcceleratorsA", load_accelerators_a, 2),
    api!("user32", "CopyAcceleratorTableA", copy_accelerator_table_a, 3),
];

/// アクセラレータの表の資源の種類 (RT_ACCELERATOR)。
const RT_ACCELERATOR: u16 = 9;
/// 資源の一行の大きさ (fVirt・key・cmd・詰め物の 16 ビット 4 つ)。
const RESOURCE_ROW: usize = 8;
/// ゲストの ACCEL の一行の大きさ (fVirt のバイトと詰め物、key、cmd)。
const ACCEL_ROW_U32: u32 = 6;
/// 表の終わりの印 (資源の最後の行の fVirt)。
const LAST: u16 = 0x80;
/// 読む資源の最も大きいバイト数。
const RESOURCE_LIMIT: u32 = 0x1_0000;
/// 最初のハンドル (ウィンドウ・アイコン・カーソルの並びと重ならない奇数)。
const FIRST_ACCEL: u32 = 0x0005_0003;
/// ハンドルの間隔。
const STEP: u32 = 4;

/// アクセラレータの一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// FVIRTKEY・FNOINVERT・FSHIFT・FCONTROL・FALT の組 (終わりの印を除く)。
    pub flags: u8,
    /// 仮想キーか文字。
    pub key: u16,
    /// WM_COMMAND の番号。
    pub cmd: u16,
}

/// 読み込んだアクセラレータの表。
#[derive(Debug, Default)]
pub struct Accels {
    /// ハンドルから表の行へ。
    tables: BTreeMap<u32, Vec<Row>>,
    /// (モジュール, 名前) から共有のハンドルへ。
    loaded: BTreeMap<(u32, Key), u32>,
    next: u32,
}

impl Accels {
    /// 新しい表を (モジュール, 名前) の共有のハンドルで覚える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: FIRST_ACCEL から STEP ずつの、前に返していないハンドル @test(sake::accel accel::the_default_host_matches_windows)
    /// - 変える: self.tables, self.loaded, self.next
    /// - 失敗: 何も変えない
    fn insert(&mut self, module: u32, name: Key, rows: Vec<Row>) -> Option<u32> {
        let handle = if self.next == 0 { FIRST_ACCEL } else { self.next };
        let next = handle.checked_add(STEP)?;
        self.next = next;
        self.tables.insert(handle, rows);
        self.loaded.insert((module, name), handle);
        Some(handle)
    }

    /// ハンドルの表の行。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 読み込んだ表でないハンドルは `None`
    /// - 後: 読み込んだ表なら行、他は `None` @test(sake::accel accel::the_default_host_matches_windows)
    #[must_use]
    pub fn rows(&self, handle: u32) -> Option<&[Row]> {
        self.tables.get(&handle).map(Vec::as_slice)
    }
}

/// 資源の内容を行にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 8 バイトの倍数でない、空、終わりの印の無い、終わりの印が最後の行だけでない内容、0x80 の他の上位のバイトの立つ fVirt は `End`
/// - 後: 各行の fVirt の下位のバイト (終わりの印を除く)・key・cmd @test(sake::accel accel::the_default_host_matches_windows)
fn parse(bytes: &[u8]) -> Result<Vec<Row>, End> {
    const API: &str = "LoadAcceleratorsA";
    let (chunks, rest) = bytes.as_chunks::<RESOURCE_ROW>();
    if !rest.is_empty() || chunks.is_empty() {
        return Err(unsupported(API, "壊れたアクセラレータの表の資源"));
    }
    let mut rows = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let [f0, f1, k0, k1, c0, c1, _, _] = *chunk;
        let flags = u16::from_le_bytes([f0, f1]);
        let last = index.saturating_add(1) == chunks.len();
        if (flags & LAST != 0) != last || flags & !(LAST | 0x7F) != 0 {
            return Err(unsupported(API, "壊れたアクセラレータの表の資源"));
        }
        let [low, _] = (flags & !LAST).to_le_bytes();
        rows.push(Row { flags: low, key: u16::from_le_bytes([k0, k1]), cmd: u16::from_le_bytes([c0, c1]) });
    }
    Ok(rows)
}

/// 資源のアクセラレータの表を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`read_name`]・[`single`]・[`parse`] の拒むもの、大きすぎるか読めない資源、ハンドルが尽きれば `End`
/// - 後: モジュールが NULL なら実行ファイル。在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::accel accel::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 名前と内容を読むか最後のエラーを書く途中で止まる
fn load_accelerators_a(win: &mut Windows, env: &mut Env<'_>, at: At, [module, name]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsA";
    let module = if module == 0 { win.image_base } else { module };
    let key = match read_name(win, env, at, API, name)? {
        Name::Key(key) => key,
        Name::Raise(reply) => return Ok(reply),
    };
    if let Some(handle) = win.user.accels.loaded.get(&(module, key.clone())).copied() {
        return Ok(Reply::Return(handle));
    }
    let Some(data) = single(win, API, module, RT_ACCELERATOR, &key)? else {
        return win.fail(env, at.thread, WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    if data.size > RESOURCE_LIMIT {
        return Err(unsupported(API, "大きすぎるアクセラレータの表の資源"));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    if env.mem(win.process, |mem| mem.read(Va::new(module.wrapping_add(data.rva)), &mut bytes))?.is_err() {
        return Err(unsupported(API, "読めないアクセラレータの表の資源"));
    }
    let rows = parse(&bytes)?;
    let handle = win.user.accels.insert(module, key, rows).ok_or(unsupported(API, "尽きたアクセラレータの表のハンドル"))?;
    Ok(Reply::Return(handle))
}

/// アクセラレータの表の行を写す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読み込んだ表でないハンドル、NULL の入れ物と 0 でない数、入れ物と 0 以下の数、書けない入れ物は `Unsupported`
/// - 後: 入れ物が NULL なら行の数を返す。他は min(数, 行の数) の行を ACCEL の形で書いて (fVirt の後の詰め物は書かない) その数を返す。どちらも最後のエラーは変えない @test(sake::accel accel::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn copy_accelerator_table_a(win: &mut Windows, env: &mut Env<'_>, _at: At, [table, entries, count]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CopyAcceleratorTableA";
    let rows = win.user.accels.rows(table).ok_or(unsupported(API, "読み込んだアクセラレータの表でないハンドル"))?;
    let total = u32::try_from(rows.len()).map_err(|_| unsupported(API, "行の数"))?;
    if entries == 0 {
        if count != 0 {
            return Err(unsupported(API, "NULL の入れ物と 0 でない数"));
        }
        return Ok(Reply::Return(total));
    }
    let room = i32::from_ne_bytes(count.to_ne_bytes());
    let Some(room) = u32::try_from(room).ok().filter(|room| *room > 0) else {
        return Err(unsupported(API, "入れ物と 0 以下の数"));
    };
    let written = room.min(total);
    // 詰め物のバイト (fVirt の次) は測っていないので書かない。
    let mut at = entries;
    for row in rows.iter().take(crate::guest::host_len(written)) {
        let mut tail = [0u8; 4];
        let (key, cmd) = tail.split_at_mut(2);
        key.copy_from_slice(&row.key.to_le_bytes());
        cmd.copy_from_slice(&row.cmd.to_le_bytes());
        let wrote = env.mem(win.process, |mem| mem.write(Va::new(at), &[row.flags]).and_then(|()| mem.write(Va::new(at.wrapping_add(2)), &tail)))?;
        if wrote.is_err() {
            return Err(unsupported(API, "書けない入れ物"));
        }
        at = at.wrapping_add(ACCEL_ROW_U32);
    }
    Ok(Reply::Return(written))
}
