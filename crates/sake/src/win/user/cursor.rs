//! カーソル: CreateCursor・DestroyCursor・GetCursor・SetCursor と、ポインタの位置を比べる PtInRect。
//!
//! 今のカーソルはスレッドごとに持つ (guest/cursor.golden の Windows 実機: 始めの GetCursor は NULL)。
//! カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use std::collections::BTreeMap;

use kome::ThreadId;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation};

/// カーソルの関数。
pub static APIS: [Api; 5] = [
    api!("user32", "CreateCursor", create_cursor, 7),
    api!("user32", "DestroyCursor", destroy_cursor, 1),
    api!("user32", "GetCursor", get_cursor, 0),
    api!("user32", "SetCursor", set_cursor, 1),
    api!("user32", "PtInRect", pt_in_rect, 3),
];

/// カーソルのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hcursor(pub u32);

/// 最初のカーソルのハンドル (奇数で、ウィンドウのハンドルと重ならない範囲)。
const FIRST_CURSOR: u32 = 0x0003_0001;

/// CreateCursor のカーソル。
#[derive(Debug, PartialEq, Eq)]
pub struct Cursor {
    /// ホットスポット。
    pub hot: (i32, i32),
    /// 幅と高さ。
    pub size: (u32, u32),
    /// AND の面と XOR の面 (行は 2 バイトの境へ揃える)。
    pub planes: [Vec<u8>; 2],
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Cursor {
    fn clone(&self) -> Cursor {
        Cursor { hot: self.hot, size: self.size, planes: self.planes.clone() }
    }
}

/// カーソルの表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursors {
    /// 作ったカーソル。
    pub cursors: BTreeMap<Hcursor, Cursor>,
    /// スレッドごとの今のカーソル (無ければ NULL)。
    pub current: BTreeMap<ThreadId, Hcursor>,
    next: u32,
}

/// 白黒の面の長さ (行は 2 バイトの境へ揃える)。
///
/// # 契約
/// - 前: なし
/// - 後: 2 バイトへ揃えた行の長さ × 高さ (あふれは飽和) @test(the_cursor_scenario_translated_matches_windows)
const fn plane_len(width: u32, height: u32) -> u32 {
    width.saturating_add(15).div_euclid(16).saturating_mul(2).saturating_mul(height)
}

/// # 契約
/// - 前: なし
/// - 拒む: 正でない大きさ、ハンドルが尽きたなら `End`
/// - 後: AND と XOR の面を読んでカーソルを作り、ハンドルを返す (最後のエラーは変えない)。読めなければ access violation
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 面を読むために借りる
fn create_cursor(win: &mut Windows, env: &mut Env<'_>, at: At, [_instance, x, y, width, height, and, xor]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "CreateCursor";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Err(unsupported(API, "正でない大きさ"));
    }
    let len = crate::guest::host_len(plane_len(width, height));
    let mut planes = [vec![0u8; len], vec![0u8; len]];
    let read = env.mem(win.process, |mem| {
        let [and_plane, xor_plane] = &mut planes;
        mem.read(Va::new(and), and_plane)?;
        mem.read(Va::new(xor), xor_plane)
    })?;
    if let Err(fault) = read {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let cursors = &mut win.user.cursors;
    let handle = Hcursor(if cursors.next == 0 { FIRST_CURSOR } else { cursors.next });
    cursors.next = handle.0.checked_add(2).ok_or(unsupported(API, "尽きたカーソルのハンドル"))?;
    cursors.cursors.insert(handle, Cursor { hot: (x.cast_signed(), y.cast_signed()), size: (width, height), planes });
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 作ったカーソルなら消して TRUE (今のカーソルでも消し、そのスレッドの今のカーソルを NULL にする)。無いカーソルか NULL は ERROR_INVALID_CURSOR_HANDLE で FALSE
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn destroy_cursor(win: &mut Windows, env: &mut Env<'_>, at: At, [cursor]: [u32; 1]) -> Result<Reply, End> {
    let handle = Hcursor(cursor);
    if win.user.cursors.cursors.remove(&handle).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_CURSOR_HANDLE, FALSE);
    }
    win.user.cursors.current.retain(|_, current| *current != handle);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 呼んだスレッドの今のカーソル (無ければ NULL)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_cursor(win: &mut Windows, _: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.user.cursors.current.get(&at.thread).map_or(0, |cursor| cursor.0)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 作っていないカーソルなら `End`
/// - 後: 呼んだスレッドの今のカーソルを替え (NULL なら無くし)、前のカーソル (無ければ NULL) を返す
/// - 変える: win.user
/// - 失敗: 何も変えない
fn set_cursor(win: &mut Windows, _: &mut Env<'_>, at: At, [cursor]: [u32; 1]) -> Result<Reply, End> {
    if cursor != 0 && !win.user.cursors.cursors.contains_key(&Hcursor(cursor)) {
        return Err(unsupported("SetCursor", "作っていないカーソル"));
    }
    let cursors = &mut win.user.cursors;
    let previous = if cursor == 0 { cursors.current.remove(&at.thread) } else { cursors.current.insert(at.thread, Hcursor(cursor)) };
    Ok(Reply::Return(previous.map_or(0, |cursor| cursor.0)))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点が長方形の中 (左と上の辺を含み、右と下の辺を含まない) なら TRUE、外か空の長方形か NULL なら FALSE。読めなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 長方形を読むために借りる
fn pt_in_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, x, y]: [u32; 3]) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [left, top, right, bottom] = match super::api::words::<4>(win, env, rect)? {
        Ok(words) => words.map(u32::cast_signed),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let (x, y) = (x.cast_signed(), y.cast_signed());
    Ok(Reply::Return(u32::from(left <= x && x < right && top <= y && y < bottom)))
}
