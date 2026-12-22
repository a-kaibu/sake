//! アクセラレータ: 表の関数 ([`table`]) と、キーのメッセージを表に合わせて送る TranslateAcceleratorA・TranslateAcceleratorW。
//!
//! 全て Windows 実機 (guest/translateaccel.golden・accelkeys.golden・accelansi.golden・accelinit.golden、日本語版は accelkeys.ja-golden・
//! accelansi.ja-golden) で測った:
//! - WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR・WM_SYSCHAR の他は何も見ずに 0。次に、NULL のウィンドウは (表が NULL でも消した表でも) 0。ここまで
//!   最後のエラーは変えない。次に、壊したウィンドウは ERROR_INVALID_WINDOW_HANDLE、表でない値は ERROR_INVALID_ACCEL_HANDLE で 0。
//! - 表の行を順に見る ([`matches`])。仮想キーの行は WM_KEYDOWN・WM_SYSKEYDOWN の wParam の全体と、押している Shift・Ctrl・Alt の組が
//!   行と全て等しいときに合う。文字の行は WM_CHAR・WM_SYSCHAR の文字が等しく、Alt を押しているかが FALT と同じときに合う (Shift と Ctrl は
//!   見ない)。A の関数は wParam の下位の二バイトを ANSI の文字として読む ([`typed`])。
//! - 合えば、渡したウィンドウ (MSG のウィンドウではない) のメニューから番号を探し ([`Menus::find_command`] と同じ順)、無ければシステムメニュー
//!   から探す。番号 0 は探さない。どちらにも無ければ WM_COMMAND (MAKEWPARAM(番号, 1), 0) だけを、無効なウィンドウにもマウスを捕まえた
//!   ときにも送る。
//! - 見つかれば WM_INITMENU (メニュー) を送り、最上段の位置の項目がポップアップなら WM_INITMENUPOPUP (サブメニュー, 位置)、選べる
//!   とき ([`available`]) だけ WM_COMMAND (システムメニューなら WM_SYSCOMMAND (番号, 0x10000))、ポップアップを開いていれば
//!   WM_UNINITMENUPOPUP (サブメニュー, 0) を送る。どの段も、前の知らせの手続きが変えた後の状態を見る ([`stage_steps`])。
//!   どれも 1 を返し、最後のエラーは変えない。
//!
//! [`Menus::find_command`]: super::menu::Menus::find_command

#[cfg(kani)]
mod proofs;
mod table;

pub use self::table::{Accels, Row};
use self::table::{copy_accelerator_table_a, copy_accelerator_table_w, create_accelerator_table_a, create_accelerator_table_w, destroy_accelerator_table, load_accelerators_a, load_accelerators_w};

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};

use super::input::api::WM_CHAR;
use super::input::keys::{VK_CONTROL, VK_MENU, VK_SHIFT};

use super::Hwnd;
use super::family::WS_DISABLED;
use super::frame::WS_SYSMENU;
use super::menu::item::{MFS_DISABLED, MFS_GRAYED};
use super::text::Text;
use super::syscommand::WM_SYSCOMMAND;
use super::seq::{self, Done, Send, Step};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::western_unit;
use crate::win::{Reply, state};

/// アクセラレータの表の関数。
pub static APIS: [Api; 9] = [
    api!(User32, "CreateAcceleratorTableA", create_accelerator_table_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateAcceleratorTableW", create_accelerator_table_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "LoadAcceleratorsA", load_accelerators_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "LoadAcceleratorsW", load_accelerators_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "CopyAcceleratorTableA", copy_accelerator_table_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CopyAcceleratorTableW", copy_accelerator_table_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyAcceleratorTable", destroy_accelerator_table, crate::win::api::FirstUse::CALLED),
    api!(User32, "TranslateAcceleratorA", translate_accelerator_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "TranslateAcceleratorW", translate_accelerator_w, crate::win::api::FirstUse::CALLED),
];

/// 行の印: 仮想キー (FVIRTKEY)。
const FVIRTKEY: u8 = 0x01;
/// 行の印: Shift (FSHIFT)。
const FSHIFT: u8 = 0x04;
/// 行の印: Ctrl (FCONTROL)。
const FCONTROL: u8 = 0x08;
/// 行の印: Alt (FALT)。
const FALT: u8 = 0x10;
/// WM_KEYDOWN。
const WM_KEYDOWN: u32 = 0x0100;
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
/// WS_MINIMIZE。
pub(in crate::win::user32) const WS_MINIMIZE: u32 = 0x2000_0000;
/// アクセラレータから来た WM_COMMAND の wParam と WM_SYSCOMMAND の lParam の上位の語。
const FROM_ACCELERATOR: u32 = 1 << 16;
/// 932 の先頭のバイトの後に文字の無いバイトが続いたときの文字 (実機の RtlMultiByteToUnicodeN の既定の文字)。
const JAPANESE_DEFAULT: u16 = 0x30FB;
/// 日本語の設定の WM_CHAR の wParam の、文字と合わなくなる印。
const NEVER_TYPED: u32 = 1 << 31;

/// メッセージのキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// WM_KEYDOWN・WM_SYSKEYDOWN の仮想キー。
    Virtual(u32),
    /// WM_CHAR・WM_SYSCHAR の文字。
    Char(u32),
}

/// 押している修飾のキー `held` (FSHIFT・FCONTROL・FALT の組) の下で、キー `input` が行 `row` に合うか。
///
/// # 契約
/// - 後: 仮想キーの行は、仮想キーの全体と修飾の三つが全て等しければ真。文字の行は、文字の全体が等しく、FALT が Alt と同じなら真。仮想キーの行と文字は合わず、文字の行と仮想キーも合わない。行の他の印は見ない @kani(user_accel_matching) @test(sake::guests accelkeys::the_default_host_matches_windows)
///
/// 篩型で絞らない: キーはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Row, Input, u8) -> bool)]
fn matches(row: Row, input: Input, held: u8) -> bool {
    let differing = row.flags ^ held;
    match input {
        Input::Virtual(vk) => row.flags & FVIRTKEY != 0 && u32::from(row.key) == vk && differing & (FSHIFT | FCONTROL | FALT) == 0,
        Input::Char(unit) => row.flags & FVIRTKEY == 0 && u32::from(row.key) == unit && differing & FALT == 0,
    }
}

/// 押している修飾のキー `held` の下で、キー `input` に合う最初の行の番号。
///
/// # 契約
/// - 拒む: 合う行が無ければ `None`
/// - 後: 表の順で最初の、[`matches`] の行の番号 @kani(user_accelerator_first_match) @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表はどの長さでも (順に比べるだけ)
#[flux_rs::spec(fn(&[Row], Input, u8) -> Option<u16>)]
fn first_match(rows: &[Row], input: Input, held: u8) -> Option<u16> {
    for row in rows {
        if matches(*row, input, held) {
            return Some(row.cmd);
        }
    }
    None
}

/// 932 の二バイト `bytes` の、UTF-16 の二つの単位 (足りない単位は 0)。
///
/// # 契約
/// - 後: 先頭のバイトと次のバイトは一つの文字 (文字が無ければ U+30FB)、他のバイトは一つずつの文字。終わりに一つ残った先頭のバイトは文字にならず 0 @kani(user_accel_japanese_pair) @test(sake::guests accelansi_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn([u8; 2]) -> [u16; 2])]
fn japanese_units([first, second]: [u8; 2]) -> [u16; 2] {
    let single = |byte: u8| if cp932::is_lead(byte) { 0 } else { cp932::decode_one(byte, &[], Invalid::Replace).map_or(0, |(unit, _)| unit) };
    if cp932::is_lead(first) {
        return [cp932::decode_one(first, &[second], Invalid::Fail).map_or(JAPANESE_DEFAULT, |(unit, _)| unit), 0];
    }
    [single(first), single(second)]
}

/// TranslateAcceleratorA が WM_CHAR (`system` なら WM_SYSCHAR) の wParam から文字の列として読む二バイト (読む順)。
///
/// # 契約
/// - 拒む: 日本語の設定の WM_CHAR で最上位のビットが立てば `None` (どの行とも合わない)
/// - 後: 下位のバイト、次のバイトの順。日本語の設定の WM_CHAR は、次のバイトが 0 でなければ逆の順 (先頭のバイトを上位に置く WM_CHAR の形)。他の上位の 16 ビットは見ない @kani(user_accel_typed_bytes) @test(sake::guests accelansi::the_default_host_matches_windows) @test(sake::guests accelansi_matches_japanese_windows)
///
/// 篩型で絞らない: 値はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(CodePage, u32, bool) -> Option<[u8; 2]>)]
const fn typed_bytes(pages: CodePage, wparam: u32, system: bool) -> Option<[u8; 2]> {
    let [low, high, _, _] = wparam.to_le_bytes();
    match pages {
        CodePage::Japanese if !system && wparam & NEVER_TYPED != 0 => None,
        CodePage::Japanese if !system && high != 0 => Some([high, low]),
        CodePage::Western | CodePage::Japanese => Some([low, high]),
    }
}

/// [`typed_bytes`] の二バイトの文字。
///
/// # 契約
/// - 後: 二バイトを `pages` の文字の列として読んだ UTF-16 の二つの単位の、最初を下位、次を上位に置いた値 (二つ目が文字なら 16 ビットのどの行とも合わない) @test(sake::guests accelansi::the_default_host_matches_windows) @test(sake::guests accelansi_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, [u8; 2]) -> u32)]
fn typed(pages: CodePage, bytes: [u8; 2]) -> u32 {
    let [first, second] = match pages {
        CodePage::Western => bytes.map(western_unit),
        CodePage::Japanese => japanese_units(bytes),
    };
    u32::from(second) << 16 | u32::from(first)
}

/// 見つかった番号の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 番号。
    cmd: u16,
    /// 番号を見つけたメニュー (ウィンドウのメニューの行か、システムメニューを項目に持つメニュー)。知らせの手続きがウィンドウのメニューを
    /// 替えても、見つけたメニューのまま続ける (guest/accelinit.golden の replace・strip)。
    menu: u32,
    /// システムメニューか。
    system: bool,
    /// 項目か、項目を中 (入れ子も) に持つポップアップの、最上段の位置。知らせの手続きが項目を足しても消しても、同じ位置を見る
    /// (guest/accelinit.golden の insert・delete)。
    position: u32,
}

/// WM_INITMENU を送った後の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 位置の項目がポップアップなら WM_INITMENUPOPUP を送る。
    Open,
    /// 項目を選べれば番号を送る。値は開いたサブメニュー。
    Choose(Option<u32>),
    /// 開いたサブメニューの WM_UNINITMENUPOPUP を送る。
    Close(u32),
}

/// メニュー `menu` の番号 `cmd` の最初の項目か、それを中 (入れ子も) に持つポップアップの、最上段の位置。
///
/// # 契約
/// - 拒む: 壊したメニュー、多すぎる項目は `End`
/// - 後: 番号が無ければ `None` @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, u16) -> Result<Option<u32>, End>)]
fn place(ctx: &Ctx<'_, '_, User>, api: &'static str, menu: u32, cmd: u16) -> Result<Option<u32>, End> {
    let menus = &ctx.dll().menus;
    let Some(found) = menus.find_command(menu, u32::from(cmd)).or(Err(unsupported(api, User32Case::DestroyedWindowMenu)))? else {
        return Ok(None);
    };
    let top = menus.get(menu).map_or_default(|top| top.items.as_slice());
    let position = if found.0 == menu {
        found.1
    } else {
        let holds = |item: &super::menu::Item| item.sub.is_some_and(|sub| menus.find_command(sub, u32::from(cmd)).ok().flatten() == Some(found));
        top.iter().position(holds).ok_or(state("最上段のポップアップに見つからない項目"))?
    };
    u32::try_from(position).map(Some).map_err(|_| unsupported(api, User32Case::TooManyItems))
}

/// 番号 `cmd` を、ウィンドウのメニューの行と、無ければシステムメニューから探す。
///
/// # 契約
/// - 拒む: [`place`]・[`super::menu::system::system_bar`] の拒むものなら `End`
/// - 後: 番号 0 か、どちらにも無ければ `None` @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 全てのウィンドウの初めのシステムメニューを作った後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u16) -> Result<Option<Route>, End>)]
fn route(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, cmd: u16) -> Result<Option<Route>, End> {
    let Some(window) = ctx.dll().window(hwnd.0).filter(|_| cmd != 0) else { return Ok(None) };
    // GetSystemMenu で取り出していないシステムメニューは、初めの項目しか持たない。
    let searched = window.system_menu.is_some() || (window.style & WS_SYSMENU != 0 && super::menu::system::SYSTEM_ITEMS.contains(&u32::from(cmd)));
    if let Some(menu) = window.menu.as_ref().map(|menu| menu.handle)
        && let Some(position) = place(ctx, api, menu, cmd)?
    {
        return Ok(Some(Route { hwnd, cmd, menu, system: false, position }));
    }
    if !searched {
        return Ok(None);
    }
    let menu = super::menu::system::system_bar(ctx, api, hwnd)?;
    Ok(place(ctx, api, menu, cmd)?.map(|position| Route { hwnd, cmd, menu, system: true, position }))
}

/// 番号を送れるか: 項目も、最上段の位置の項目も、灰色でも無効でもなく、ウィンドウが無効でなく、マウスを捕まえたウィンドウが無い。
///
/// # 契約
/// - 後: 間のポップアップの灰色は見ない。知らせの手続きが項目を消していれば、最上段の位置の項目だけを見る (その位置も無ければ送れる) @test(sake::guests accelkeys::the_default_host_matches_windows) @test(sake::guests accelinit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Route) -> bool)]
fn available(user: &User, route: Route) -> bool {
    let closed = |menu: u32, index: usize| user.menus.get(menu).and_then(|menu| menu.items.get(index)).is_some_and(|item| item.state.has(MFS_GRAYED | MFS_DISABLED));
    let item = user.menus.find_command(route.menu, u32::from(route.cmd)).ok().flatten();
    let shut = closed(route.menu, crate::guest::host_len(route.position)) || item.is_some_and(|(owner, index)| closed(owner, index));
    !shut && user.desktop.capture.is_none() && user.window(route.hwnd.0).is_some_and(|window| window.style & WS_DISABLED == 0)
}

/// WM_INITMENU を送った後の段 `stage` を、そのときのメニューとウィンドウの状態で送る段にする。
///
/// # 契約
/// - 拒む: 知らせの手続きが見つけたメニューを壊していれば `Unsupported` (測っていない)
/// - 後: 知らせの手続きがウィンドウを壊していれば何も送らない。`Open` は最上段の位置の項目がポップアップなら WM_INITMENUPOPUP (サブメニュー, 位置)、`Choose` は [`available`] なら WM_COMMAND か WM_SYSCOMMAND と、このとき番号の項目がまだメニューにあれば `Close`、`Close` は WM_UNINITMENUPOPUP (サブメニュー, 0) @test(sake::guests accelinit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Route, Stage) -> Result<Vec<Step>, End>)]
pub fn stage_steps(user: &User, route: Route, stage: Stage) -> Result<Vec<Step>, End> {
    if user.window(route.hwnd.0).is_none() {
        return Ok(Vec::new());
    }
    let menu = user.menus.get(route.menu).ok_or(unsupported("TranslateAccelerator", User32Case::DestroyedWindowMenu))?;
    let send = |message: u32, wparam: u32, lparam: u32| Step::Send(Send::values(route.hwnd, message, wparam, lparam));
    let mut steps = Vec::new();
    match stage {
        Stage::Open => {
            let sub = menu.items.get(crate::guest::host_len(route.position)).and_then(|item| item.sub);
            steps.extend(sub.map(|sub| send(WM_INITMENUPOPUP, sub, route.position)));
            steps.push(Step::Accelerate(route, Stage::Choose(sub)));
        }
        Stage::Choose(sub) => {
            let cmd = u32::from(route.cmd);
            if available(user, route) {
                steps.push(if route.system { send(WM_SYSCOMMAND, cmd, FROM_ACCELERATOR) } else { send(WM_COMMAND, FROM_ACCELERATOR | cmd, 0) });
            }
            let kept = user.menus.find_command(route.menu, u32::from(route.cmd)).ok().flatten().is_some();
            if let (true, Some(sub)) = (kept, sub) {
                steps.push(Step::Accelerate(route, Stage::Close(sub)));
            }
        }
        Stage::Close(sub) => steps.push(send(WM_UNINITMENUPOPUP, sub, 0)),
    }
    Ok(steps)
}

/// TranslateAcceleratorA の、`pages` の文字を読む [`translate`]。
///
/// # 契約
/// - 拒む: [`translate`] の拒むもの
/// - 後: [`translate`] を ANSI の文字で @test(sake::guests translateaccel::the_default_host_matches_windows) @test(sake::guests accelansi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メッセージを送る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn translate_accelerator_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    translate(ctx, "TranslateAcceleratorA", args, text)
}

/// TranslateAcceleratorW。
///
/// # 契約
/// - 拒む: [`translate`] の拒むもの
/// - 後: [`translate`] を wParam の全体を UTF-16 の文字として @test(sake::guests accelkeys::the_default_host_matches_windows) @test(sake::guests accelansi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メッセージを送る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn translate_accelerator_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    translate(ctx, "TranslateAcceleratorW", args, Text::Wide)
}

/// キーのメッセージを表の行に合わせ、合えばウィンドウへ WM_COMMAND か WM_SYSCOMMAND を送る。`text` は WM_CHAR と WM_SYSCHAR の
/// wParam の文字の読み方。
///
/// # 契約
/// - 拒む: 読めない MSG、他のスレッドのウィンドウ、メニューに番号のある最小化したウィンドウ、[`route`] の拒むもの、列を処理できなければ `End`
/// - 後: 答えと送るメッセージはモジュールの説明の通り @test(sake::guests translateaccel::the_default_host_matches_windows) @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メッセージを送る途中で止まる
/// - 順序: WM_INITMENU → WM_INITMENUPOPUP → WM_COMMAND か WM_SYSCOMMAND → WM_UNINITMENUPOPUP @test(sake::guests translateaccel::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32, u32), Text) -> Result<Reply, End>)]
fn translate(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, table, msg): (u32, u32, u32), text: Text) -> Result<Reply, End> {
    let at = ctx.at();
    let Ok([_, message, wparam]) = abi::read_value::<[u32; 3]>(ctx.core().process, ctx.env(), Va::new(msg)).or_fault()? else {
        return Err(unsupported(api, User32Case::UnreadableMsg));
    };
    if !matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_SYSCHAR) || hwnd == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(window) = ctx.dll().window(hwnd) else {
        return super::imewnd::missing(ctx, hwnd, 0);
    };
    let Some(rows) = ctx.dll().accels.rows(table) else {
        return ctx.fail(WinError::INVALID_ACCEL_HANDLE, 0);
    };
    let input = match (message, text) {
        (WM_KEYDOWN | WM_SYSKEYDOWN, _) => Some(Input::Virtual(wparam)),
        (_, Text::Wide) => Some(Input::Char(wparam)),
        (_, Text::Ansi(pages)) => typed_bytes(pages, wparam, message == WM_SYSCHAR).map(|bytes| Input::Char(typed(pages, bytes))),
    };
    let keys = ctx.dll().queues.get(&at.thread).map(|queue| &queue.keys);
    let held = [(VK_SHIFT, FSHIFT), (VK_CONTROL, FCONTROL), (VK_MENU, FALT)].iter().fold(0, |held, &(vk, flag)| if keys.is_some_and(|keys| keys.down(vk)) { held | flag } else { held });
    let Some(cmd) = input.and_then(|input| first_match(rows, input, held)) else {
        return Ok(Reply::Return(0));
    };
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    let minimized = window.style & WS_MINIMIZE != 0;
    let target = Hwnd(hwnd);
    let steps = match route(ctx, api, target, cmd)? {
        None => vec![Step::Send(Send::values(target, WM_COMMAND, FROM_ACCELERATOR | u32::from(cmd), 0))],
        Some(_) if minimized => return Err(unsupported(api, User32Case::MinimizedWindow)),
        Some(route) => vec![Step::Send(Send::values(target, WM_INITMENU, route.menu, 0)), Step::Accelerate(route, Stage::Open)],
    };
    seq::run(ctx, at.thread, steps, Done::Value(1))
}
