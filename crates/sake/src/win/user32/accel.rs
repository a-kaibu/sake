//! 資源のアクセラレータの表: LoadAcceleratorsA・CopyAcceleratorTableA・TranslateAcceleratorA。
//!
//! 全て Windows 実機 (guest/accel.golden) で測った。表は (モジュール, 名前) ごとに一つの共有のハンドルで、
//! 何度読んでも (名前の大文字と小文字を変えても、モジュールが NULL でも実行ファイルの表を) 同じハンドルを返し、
//! 最後のエラーを変えない。無い名前と番号は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! CopyAcceleratorTableA は表の終わりの印 (fVirt の 0x80) を除いた行を、入れ物の行の数まで写す。
//!
//! TranslateAcceleratorA は Windows 実機 (guest/translateaccel.golden、隠れた重なるウィンドウ、修飾のキーを押していない
//! スレッド) で測った:
//! - WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR の他 (WM_TIMER・WM_KEYUP) は表もウィンドウも見ずに 0 (最後のエラーは変えない)。
//! - 表でない値 (NULL も) は 0 と ERROR_INVALID_ACCEL_HANDLE。ウィンドウが NULL なら 0 (最後のエラーは変えない)。
//! - 表の行を順に見て、修飾 (FSHIFT・FCONTROL・FALT) のある行は押していないので合わず、FVIRTKEY の行は WM_KEYDOWN と
//!   WM_SYSKEYDOWN の仮想キーに、他の行は WM_CHAR の文字に合う。合わなければ 0。
//! - 合えば、渡したウィンドウ (MSG のウィンドウではない) のメニューから番号を探す ([`Menus::find_command`] と同じ順)。
//!   無ければ WM_COMMAND (MAKEWPARAM(番号, 1), 0) だけを送る。最上段の項目なら WM_INITMENU (メニュー) と WM_COMMAND。
//!   ポップアップの中 (入れ子も) なら WM_INITMENU、その最上段のポップアップの WM_INITMENUPOPUP (サブメニュー, 最上段の
//!   位置)、灰色でなければ WM_COMMAND、WM_UNINITMENUPOPUP (サブメニュー, 0) を送る。どれも 1 を返し、最後のエラーは変えない。
//!
//! [`Menus::find_command`]: super::menu::Menus::find_command

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use super::input::keys::{VK_CONTROL, VK_MENU, VK_SHIFT};
use super::menu::Target;
use super::rescursor::{resource_key, table_bytes};
use super::Hwnd;
use super::seq::{self, Check, Done, Param, Send, Step};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, state};

/// アクセラレータの表の関数。
pub static APIS: [Api; 3] = [
    api!(User32, "LoadAcceleratorsA", load_accelerators_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CopyAcceleratorTableA", copy_accelerator_table_a),
    api!(User32, "TranslateAcceleratorA", translate_accelerator_a),
];

/// アクセラレータの表の資源の種類 (RT_ACCELERATOR)。
const RT_ACCELERATOR: u16 = 9;
/// 資源の一行の大きさ (fVirt・key・cmd・詰め物の 16 ビット 4 つ)。
const RESOURCE_ROW: usize = 8;
/// ゲストの ACCEL の一行の大きさ (fVirt のバイトと詰め物、key、cmd)。
const ACCEL_ROW_U32: u32 = 6;
/// 表の終わりの印 (資源の最後の行の fVirt)。
const LAST: u16 = 0x80;
/// 行の印: 仮想キー (FVIRTKEY)。
const FVIRTKEY: u8 = 0x01;
/// 行の印: 修飾のキー (FSHIFT・FCONTROL・FALT)。
const MODIFIERS: u8 = 0x04 | 0x08 | 0x10;
/// WM_KEYDOWN。
const WM_KEYDOWN: u32 = 0x0100;
/// WM_CHAR。
const WM_CHAR: u32 = 0x0102;
/// WM_SYSKEYDOWN。
const WM_SYSKEYDOWN: u32 = 0x0104;
/// WM_SYSCHAR。
const WM_SYSCHAR: u32 = 0x0106;
/// WM_COMMAND。
pub const WM_COMMAND: u32 = 0x0111;
/// WM_INITMENU。
pub const WM_INITMENU: u32 = 0x0116;
/// WM_INITMENUPOPUP。
pub const WM_INITMENUPOPUP: u32 = 0x0117;
/// WM_UNINITMENUPOPUP。
pub const WM_UNINITMENUPOPUP: u32 = 0x0125;
/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;
/// WS_MINIMIZE。
const WS_MINIMIZE: u32 = 0x2000_0000;
/// アクセラレータから来た WM_COMMAND の wParam の上位の語。
const FROM_ACCELERATOR: u32 = 1 << 16;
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
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: FIRST_ACCEL から STEP ずつの、前に返していないハンドル @test(sake::guests accel::the_default_host_matches_windows)
    /// - 変える: self.tables, self.loaded, self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Key, Vec<Row>) -> Option<u32>)]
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
    /// - 拒む: 読み込んだ表でないハンドルは `None`
    /// - 後: 読み込んだ表なら行、他は `None` @test(sake::guests accel::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&[Row]>)]
    pub fn rows(&self, handle: u32) -> Option<&[Row]> {
        self.tables.get(&handle).map(Vec::as_slice)
    }
}

/// 資源の内容を行にする。
///
/// # 契約
/// - 拒む: 8 バイトの倍数でない、空、終わりの印の無い、終わりの印が最後の行だけでない内容、0x80 の他の上位のバイトの立つ fVirt は `End`
/// - 後: 各行の fVirt の下位のバイト (終わりの印を除く)・key・cmd @test(sake::guests accel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<Vec<Row>, End>)]
fn parse(bytes: &[u8]) -> Result<Vec<Row>, End> {
    const API: &str = "LoadAcceleratorsA";
    let (chunks, rest) = bytes.as_chunks::<RESOURCE_ROW>();
    if !rest.is_empty() || chunks.is_empty() {
        return Err(unsupported(API, User32Case::BrokenAcceleratorResource));
    }
    let mut rows = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let [f0, f1, k0, k1, c0, c1, _, _] = *chunk;
        let flags = u16::from_le_bytes([f0, f1]);
        let last = index.saturating_add(1) == chunks.len();
        if (flags & LAST != 0) != last || flags & !(LAST | 0x7F) != 0 {
            return Err(unsupported(API, User32Case::BrokenAcceleratorResource));
        }
        let [low, _] = (flags & !LAST).to_le_bytes();
        rows.push(Row { flags: low, key: u16::from_le_bytes([k0, k1]), cmd: u16::from_le_bytes([c0, c1]) });
    }
    Ok(rows)
}

/// 資源のアクセラレータの表を読む。
///
/// # 契約
/// - 拒む: [`resource_key`]・[`table_bytes`]・[`parse`] の拒むもの、ハンドルが尽きれば `End`
/// - 後: モジュールが NULL なら実行ファイル。在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests accel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn load_accelerators_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsA";
    let (module, key) = match resource_key(ctx, API, args)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    if let Some(handle) = ctx.dll().accels.loaded.get(&(module, key.clone())).copied() {
        return Ok(Reply::Return(handle));
    }
    let (_, core, env) = ctx.parts();
    let Some(bytes) = table_bytes(core, env, API, module, RT_ACCELERATOR, &key)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    let rows = parse(&bytes)?;
    let handle = ctx.dll_mut().accels.insert(module, key, rows).ok_or(unsupported(API, User32Case::AcceleratorHandlesExhausted))?;
    Ok(Reply::Return(handle))
}

/// アクセラレータの表の行を写す。
///
/// # 契約
/// - 拒む: 読み込んだ表でないハンドル、NULL の入れ物と 0 でない数、入れ物と 0 以下の数は `Unsupported`
/// - 後: 入れ物が NULL なら行の数を返す。他は min(数, 行の数) の行を ACCEL の形で書いて (fVirt の後の詰め物は書かない) その数を返す。書けない入れ物は 0 と ERROR_NOACCESS。どちらも最後のエラーは変えない @test(sake::guests accel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn copy_accelerator_table_a(ctx: &mut Ctx<'_, '_, User>, [table, entries, count]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CopyAcceleratorTableA";
    let rows = ctx.dll().accels.rows(table).ok_or(unsupported(API, User32Case::NotLoadedAccelerator))?;
    let total = u32::try_from(rows.len()).map_err(|_| unsupported(API, User32Case::RowCount))?;
    if entries == 0 {
        if count != 0 {
            return Err(unsupported(API, User32Case::NullBufferNonzeroCount));
        }
        return Ok(Reply::Return(total));
    }
    let room = count.cast_signed();
    let Some(room) = u32::try_from(room).ok().filter(|room| *room > 0) else {
        return Err(unsupported(API, User32Case::BufferNonPositiveCount));
    };
    let written = room.min(total);
    let rows: Vec<Row> = rows.iter().take(crate::guest::host_len(written)).copied().collect();
    // 詰め物のバイト (fVirt の次) は測っていないので書かない。
    let mut cursor = entries;
    for row in rows {
        let mut tail = [0u8; 4];
        let (key, cmd) = tail.split_at_mut(2);
        key.copy_from_slice(&row.key.to_le_bytes());
        cmd.copy_from_slice(&row.cmd.to_le_bytes());
        let wrote = abi::write_bytes(ctx.process(), ctx.env(), Va::new(cursor), &[row.flags]).and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), Va::new(cursor.wrapping_add(2)), &tail)).or_fault()?;
        // 実機は書けない入れ物を access violation ではなく 0 と ERROR_NOACCESS とする
        // (membad プローブの cacc.badbuf — 検査のある珍しい API)。
        if wrote.is_err() {
            return ctx.fail(WinError::NOACCESS, 0);
        }
        cursor = cursor.wrapping_add(ACCEL_ROW_U32);
    }
    Ok(Reply::Return(written))
}

/// メッセージの種類から見た、表の行の合い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// WM_KEYDOWN・WM_SYSKEYDOWN の仮想キー。
    Virtual(u32),
    /// WM_CHAR の文字。
    Char(u32),
}

/// 修飾のキーを押していないスレッドで、`input` に合う最初の行の番号。
///
/// # 契約
/// - 前: 修飾のキー (Shift・Ctrl・Alt) を押していない
/// - 拒む: 仮想キーの行と同じ値の WM_CHAR、文字の行と同じ値の仮想キー (どちらも測っていない) は `End`
/// - 後: 修飾の無い行のうち、FVIRTKEY の行は仮想キーに、他の行は文字に等しい最初の行の番号。無ければ `None` @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[Row], Input) -> Result<Option<u16>, End>)]
fn matching(rows: &[Row], input: Input) -> Result<Option<u16>, End> {
    const API: &str = "TranslateAcceleratorA";
    for row in rows.iter().filter(|row| row.flags & MODIFIERS == 0) {
        let virtual_row = row.flags & FVIRTKEY != 0;
        let key = u32::from(row.key);
        match input {
            Input::Virtual(vk) if vk == key && virtual_row => return Ok(Some(row.cmd)),
            Input::Char(ch) if ch == key && !virtual_row => return Ok(Some(row.cmd)),
            Input::Virtual(value) | Input::Char(value) if value == key => {
                return Err(unsupported(API, User32Case::KeyMatchingSwappedRow));
            }
            Input::Virtual(_) | Input::Char(_) => {}
        }
    }
    Ok(None)
}

/// 番号 `cmd` のメニューの行き先: 最上段の項目か、最上段のポップアップ (位置とサブメニュー) の中の項目か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// メニューに無い。
    Missing,
    /// 最上段の項目。
    Top,
    /// 最上段のポップアップの中 (入れ子も) の項目。
    Popup {
        /// 最上段の位置。
        position: u32,
        /// 最上段のポップアップのサブメニュー。
        sub: u32,
        /// 項目が灰色か。
        grayed: bool,
    },
}

/// メニュー `menu` の番号 `cmd` の項目の場所 ([`super::menu::Menus::find_command`] の最初のもの)。
///
/// # 契約
/// - 拒む: メニューでないハンドル、灰色の最上段の項目、灰色のポップアップを通る項目、多すぎる項目は `End`
/// - 後: 最上段の項目なら `Top`、ポップアップの中なら、それを含む最上段のポップアップの位置とサブメニューと項目が灰色か、無ければ `Missing` @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32, u16) -> Result<Place, End>)]
pub fn place(ctx: &Ctx<'_, '_, User>, menu: u32, cmd: u16) -> Result<Place, End> {
    const API: &str = "TranslateAcceleratorA";
    let menus = &ctx.dll().menus;
    let Some((owner, index)) = menus.find_command(menu, cmd).or(Err(unsupported(API, User32Case::DestroyedWindowMenu)))? else {
        return Ok(Place::Missing);
    };
    let grayed = menus.get(owner).and_then(|found| found.items.get(index)).is_some_and(|found| found.grayed);
    if owner == menu {
        if grayed {
            return Err(unsupported(API, User32Case::GrayTopItem));
        }
        return Ok(Place::Top);
    }
    let top = menus.get(menu).map_or_default(|found| found.items.as_slice());
    for (position, item) in top.iter().enumerate() {
        let Target::Popup(sub) = item.target else { continue };
        if menus.find_command(sub, cmd).ok().flatten() != Some((owner, index)) {
            continue;
        }
        if item.grayed || popup_path_grayed(ctx, sub, owner) {
            return Err(unsupported(API, User32Case::GrayItemInPopup));
        }
        let position = u32::try_from(position).map_err(|_| unsupported(API, User32Case::TooManyItems))?;
        return Ok(Place::Popup { position, sub, grayed });
    }
    Err(state("最上段のポップアップに見つからない項目"))
}

/// サブメニュー `sub` から項目を持つ `owner` までの入れ子のポップアップの項目に、灰色のものがあるか。
///
/// # 契約
/// - 後: `sub` の中から `owner` へ辿るポップアップの項目のどれかが灰色なら `true` @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32, u32) -> bool)]
fn popup_path_grayed(ctx: &Ctx<'_, '_, User>, sub: u32, owner: u32) -> bool {
    let menus = &ctx.dll().menus;
    let mut pending = vec![(sub, false)];
    while let Some((at, grayed)) = pending.pop() {
        if at == owner {
            return grayed;
        }
        for item in menus.get(at).map_or_default(|menu| menu.items.as_slice()) {
            if let Target::Popup(inner) = item.target {
                pending.push((inner, grayed || item.grayed));
            }
        }
    }
    false
}

/// 送ったメニューの知らせの手続きが戻った後も、番号の場所が送る前と同じことを確かめる (知らせの中でメニューを変えた後の
/// 振る舞いは測っていない)。
///
/// # 契約
/// - 拒む: ウィンドウのメニューか番号の場所が `before` と違えば、[`place`] の拒むものなら `End`
/// - 後: 同じなら `Ok(())` @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u16, (u32, Place)) -> Result<(), End>)]
pub fn same_place(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, cmd: u16, before: (u32, Place)) -> Result<(), End> {
    const API: &str = "TranslateAcceleratorA";
    let menu = ctx.dll().window(hwnd.0).and_then(|window| window.menu.as_ref()).map(|menu| menu.handle);
    if menu != Some(before.0) || place(ctx, before.0, cmd)? != before.1 {
        return Err(unsupported(API, User32Case::MenuChangedByNotification));
    }
    Ok(())
}

/// キーのメッセージを表の行に合わせ、合えばウィンドウへ WM_COMMAND を送る。
///
/// # 契約
/// - 拒む: 読めない MSG、WM_SYSCHAR、表でない値と NULL のウィンドウの組、ウィンドウでない値、他のスレッドのウィンドウ、修飾のキーを押したスレッド、[`matching`] の拒むもの、システムメニューの番号、無効か最小化したウィンドウ、マウスを捕まえたウィンドウのあるとき、[`place`] の拒むもの、列を処理できなければ `End`
/// - 後: WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR の他は 0。表でない値は ERROR_INVALID_ACCEL_HANDLE で 0。NULL のウィンドウと合わないキーは 0。合えば上の (モジュールの説明の) 順にメッセージを送って 1。どれも他に最後のエラーは変えない @test(sake::guests translateaccel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メッセージを送る途中で止まる
/// - 順序: WM_INITMENU → WM_INITMENUPOPUP → WM_COMMAND → WM_UNINITMENUPOPUP @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn translate_accelerator_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, table, msg): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "TranslateAcceleratorA";
    let Ok([_, message, wparam]) = abi::read_value::<[u32; 3]>(ctx.core().process, ctx.env(), Va::new(msg)).or_fault()? else {
        return Err(unsupported(API, User32Case::UnreadableMsg));
    };
    let input = match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => Input::Virtual(wparam),
        WM_CHAR => Input::Char(wparam),
        WM_SYSCHAR => return Err(unsupported(API, User32Case::SysChar)),
        _ => return Ok(Reply::Return(0)),
    };
    let Some(rows) = ctx.dll().accels.rows(table) else {
        if hwnd == 0 {
            return Err(unsupported(API, User32Case::NonTableValueNullWindow));
        }
        return ctx.fail(WinError::INVALID_ACCEL_HANDLE, 0);
    };
    if hwnd == 0 {
        return Ok(Reply::Return(0));
    }
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::NotWindowValue))?;
    if window.thread != at.thread {
        return Err(unsupported(API, User32Case::OtherThreadWindow));
    }
    let keys = ctx.dll().queues.get(&at.thread).map(|queue| &queue.keys);
    if keys.is_some_and(|keys| [VK_SHIFT, VK_CONTROL, VK_MENU].iter().any(|&vk| keys.down(vk))) {
        return Err(unsupported(API, User32Case::ModifierHeldByThread));
    }
    let Some(cmd) = matching(rows, input)? else {
        return Ok(Reply::Return(0));
    };
    if super::menu::system::SYSTEM_ITEMS.contains(&cmd) {
        return Err(unsupported(API, User32Case::SystemMenuIndex));
    }
    if window.style & (WS_DISABLED | WS_MINIMIZE) != 0 {
        return Err(unsupported(API, User32Case::DisabledOrMinimized));
    }
    if ctx.dll().desktop.capture.is_some() {
        return Err(unsupported(API, User32Case::WhileCaptured));
    }
    let target = Hwnd(hwnd);
    let command = Step::Send(Send::values(target, WM_COMMAND, FROM_ACCELERATOR | u32::from(cmd), 0));
    let place = match window.menu.as_ref().map(|menu| menu.handle) {
        Some(menu) => Some((menu, place(ctx, menu, cmd)?)),
        None => None,
    };
    let kept = |found| Check::SamePlace { hwnd: target, cmd, before: found };
    let init = |found: (u32, Place)| Step::Send(Send { hwnd: target, message: WM_INITMENU, wparam: Param::Value(found.0), lparam: Param::Value(0), check: kept(found) });
    let steps = match place {
        None | Some((_, Place::Missing)) => vec![command],
        Some(found @ (_, Place::Top)) => vec![init(found), command],
        Some(found @ (_, Place::Popup { position, sub, grayed })) => {
            let popup = Step::Send(Send { hwnd: target, message: WM_INITMENUPOPUP, wparam: Param::Value(sub), lparam: Param::Value(position), check: kept(found) });
            let uninit = Step::Send(Send::values(target, WM_UNINITMENUPOPUP, sub, 0));
            if grayed { vec![init(found), popup, uninit] } else { vec![init(found), popup, command, uninit] }
        }
    };
    seq::run(ctx, at.thread, steps, Done::Value(1))
}
