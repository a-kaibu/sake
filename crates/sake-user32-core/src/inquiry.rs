//! ウィンドウを尋ねる関数: GetWindow・GetClassNameA・W・MapWindowPoints・IsWindowEnabled と、欄をまとめて読む [`info`]。
//!
//! 子のウィンドウの並び ([`crate::window::Window::children`]) は Z 順の上からで、Windows 実機 (guest/dialog.golden) の
//! GW_CHILD・GW_HWNDNEXT はテンプレートの項目の順に辿る。子の長方形も親と同じ画面の座標で持つ。

pub mod info;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_host::screen::Screen;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{DataLength, Hwnd, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::mapping;
use crate::stray::{Strays, missing};
use crate::styles;
use crate::window::{DESKTOP, Family, SHELL};
use crate::windows::Windows;

/// 尋ねる関数が、ウィンドウの表の外の状態に聞くこと。
pub trait Facts {
    /// アトム `atom` のクラスの登録した綴りの名前と文字種。
    fn class(&self, atom: u16) -> Option<(&[u8], Encoding)>;
    /// ウィンドウ `hwnd` の手続きの文字種。
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding>;
    /// ウィンドウ `hwnd` がコンボボックスの開く一覧か。
    fn combo_list_window(&self, hwnd: Hwnd) -> bool;
    /// このプログラムの最上位のウィンドウの重なりの順。
    fn listing(&self) -> Vec<Hwnd>;
    /// 活性のウィンドウ。
    fn active(&self) -> Option<Hwnd>;
}

/// 尋ねる関数の見る状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
    /// 表の外の状態。
    pub facts: &'a dyn Facts,
    /// 画面の大きさ。
    pub screen: Screen,
    /// 版 6.0 からの枠の太さか。版 4.0 より古い実行ファイルは測っていない。
    pub padded: Result<bool, User32Case>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// IME のウィンドウのクラスの名前。
const IME_CLASS: &[u8] = b"IME";
/// シェルのウィンドウのクラスの名前。
const SHELL_CLASS: &[u8] = b"Progman";
/// GetWindow の GW_HWNDFIRST。
const GW_HWNDFIRST: u32 = 0;
/// GW_HWNDLAST。
const GW_HWNDLAST: u32 = 1;
/// GW_HWNDNEXT。
const GW_HWNDNEXT: u32 = 2;
/// GW_HWNDPREV。
const GW_HWNDPREV: u32 = 3;
/// GW_OWNER。
const GW_OWNER: u32 = 4;
/// GW_CHILD。
const GW_CHILD: u32 = 5;
/// MapWindowPoints の点の数の上限 (それを超える数は読まない)。
const POINTS_LIMIT: u32 = 0x1000;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

const fn broken(text: &'static str) -> Halt {
    Halt::Broken(Broken::State(text))
}

/// 持ち主のあるウィンドウの持ち主。
///
/// # 契約
/// - 後: 子と持ち主の無いウィンドウは `None` @kani(user_family_get_parent)
#[must_use]
pub const fn owner(family: Family) -> Option<Hwnd> {
    match family {
        Family::Owned { owner } => Some(owner),
        Family::Child { .. } | Family::Top => None,
    }
}

/// 並びに無いか、兄弟を指さない指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NotSibling;

/// 並び `siblings` の中の `hwnd` から、GetWindow の `cmd` (GW_HWNDFIRST・GW_HWNDLAST・GW_HWNDNEXT・GW_HWNDPREV) が指す兄弟。
///
/// # 契約
/// - 拒む: `hwnd` が並びに無いか、他の `cmd` なら [`NotSibling`]
/// - 後: 最初・最後・次・前。端の先は `None` @kani(user_family_sibling_step) @test(sibling_steps_follow_the_child_order)
fn sibling(siblings: &[Hwnd], hwnd: Hwnd, cmd: u32) -> Result<Option<Hwnd>, NotSibling> {
    let at = siblings.iter().position(|entry| *entry == hwnd).ok_or(NotSibling)?;
    match cmd {
        GW_HWNDFIRST => Ok(siblings.first().copied()),
        GW_HWNDLAST => Ok(siblings.last().copied()),
        GW_HWNDNEXT => Ok(at.checked_add(1).and_then(|next| siblings.get(next)).copied()),
        GW_HWNDPREV => Ok(at.checked_sub(1).and_then(|prev| siblings.get(prev)).copied()),
        _ => Err(NotSibling),
    }
}

/// `GetWindow`。
///
/// # Errors
///
/// 他の指定、開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 最上位のウィンドウの兄弟はこのプログラムの最上位のウィンドウの重なりの順の最初・最後・次・前 (guest/zorder.golden)。子の兄弟は親の子の並びの最初・最後・次・前、GW_CHILD は最初の子、GW_OWNER は持ち主 (持ち主の無いウィンドウは NULL。子は SetParent で子になる前の持ち主)。無ければ NULL (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(get_window_walks_the_tree) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgowner::the_default_host_matches_windows)
pub fn get_window(view: View<'_>, (hwnd, cmd): (Hwnd, Number)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
    let found = match (cmd.0, window.family) {
        (GW_CHILD, _) => window.children.first().copied(),
        (GW_OWNER, family) => owner(family).or(window.kept_owner),
        (GW_HWNDFIRST | GW_HWNDLAST | GW_HWNDNEXT | GW_HWNDPREV, Family::Child { parent, .. }) => {
            let parent = view.windows.get(&parent).ok_or(broken("子の親が無い"))?;
            sibling(&parent.children, hwnd, cmd.0).map_err(|NotSibling| broken("親の子の並びに子が無い"))?
        }
        (GW_HWNDFIRST | GW_HWNDLAST | GW_HWNDNEXT | GW_HWNDPREV, Family::Top | Family::Owned { .. }) => {
            sibling(&view.facts.listing(), hwnd, cmd.0).map_err(|NotSibling| broken("重なりの順に最上位のウィンドウが無い"))?
        }
        _ => return Err(refused(User32Case::OtherGetWindowCommand)),
    };
    Ok(Answer::new(found.map(|found| found.0).absent(Absent::NotFound, 0)))
}

/// `IsWindowEnabled`。
///
/// # Errors
///
/// 開く一覧のウィンドウは扱わない。
///
/// # 契約
/// - 後: WS_DISABLED が無ければ TRUE。IME のウィンドウは FALSE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(enabled_follows_the_style) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn is_window_enabled(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if view.strays.ime.ime_window(hwnd) {
        return Ok(Answer::new(FALSE));
    }
    match view.windows.get(&hwnd) {
        Some(window) => Ok(Answer::new(if styles::enabled(window.style) { TRUE } else { FALSE })),
        None => missing(&view.strays, hwnd, FALSE),
    }
}

/// 入れ物の大きさに切り詰めた名前と終わりの 0。
///
/// # 契約
/// - 後: `name` の先頭の min(長さ, `room`) バイトと 0 @kani(user_class_name_clipped)
fn clipped_name(name: &[u8], room: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = name.iter().take(room).copied().collect();
    bytes.push(0);
    bytes
}

/// `GetClassNameA`。
///
/// # Errors
///
/// [`class_name`] の失敗。
///
/// # 契約
/// - 後: [`class_name`] の A 版 @test(class_names_are_cut_to_the_buffer) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn get_class_name_a(view: View<'_>, args: (Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    class_name(view, Encoding::Ansi, args)
}

/// `GetClassNameW`。
///
/// # Errors
///
/// [`class_name`] の失敗。
///
/// # 契約
/// - 後: [`class_name`] の W 版 @test(class_names_are_cut_to_the_buffer) @test(sake::guests widewin::the_default_host_matches_windows)
pub fn get_class_name_w(view: View<'_>, args: (Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    class_name(view, Encoding::Wide, args)
}

/// 文字種 `encoding` の版の GetClassName。
///
/// # 契約
/// - 拒む: 大きさが 0、関数と文字種の違うクラス、コンボボックスの開く一覧なら拒む。書けなければ access violation
/// - 後: クラスの名前 (登録した綴り) を大きさ -1 単位 (A 版はバイト、W 版は UTF-16 の単位) までの長さで NUL 終わりで書き、書いた長さ (NUL は数えない) を返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(class_names_are_cut_to_the_buffer)
fn class_name(mut view: View<'_>, encoding: Encoding, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    let full = if view.strays.ime.ime_window(hwnd) {
        IME_CLASS
    } else if hwnd.0 == SHELL {
        SHELL_CLASS
    } else {
        let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
        if window.atom == 0 && view.facts.combo_list_window(hwnd) {
            return Err(refused(User32Case::ComboListWindow));
        }
        let (name, registered) = view.facts.class(window.atom).ok_or(broken("ウィンドウのクラスが無い"))?;
        if registered != encoding && view.facts.encoding(hwnd) != Some(encoding) {
            return Err(refused(User32Case::WideClassName));
        }
        name
    };
    let room = size.0.checked_sub(1).ok_or_else(|| refused(User32Case::ZeroSizeBuffer))?;
    let name = clipped_name(full, host_len(room));
    let count = u32::try_from(name.len().saturating_sub(1)).map_err(|_| broken("写した長さが 32 ビットを超えた"))?;
    let bytes = match encoding {
        Encoding::Ansi => name,
        // W のクラスの名前は ASCII だけを登録するので、バイトがそのまま単位の値になる。
        Encoding::Wide => name.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect(),
    };
    view.guest.write(buffer, &bytes)?;
    Ok(Answer::new(count))
}

/// ウィンドウ `hwnd` のクライアントの左上の画面の座標 (0 はデスクトップの (0, 0))。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `None`
/// - 後: 0 なら (0, 0)、在るウィンドウはクライアントの左上 @test(mapped_points_move_between_clients)
fn client_corner(windows: &Windows, hwnd: Hwnd) -> Option<sake_geom::Point<i32>> {
    if hwnd.0 == 0 {
        return Some(sake_geom::Point { x: 0, y: 0 });
    }
    windows.get(&hwnd).map(|window| sake_geom::Point { x: window.client().left, y: window.client().top })
}

/// `MapWindowPoints`。
///
/// # Errors
///
/// [`POINTS_LIMIT`] を超える点の数、開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 元と先のクライアントの左上の差 (0 はデスクトップ) を点に足して書き、差の x を下位、y を上位の 16 ビットにした値を返す (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。読み書きできなければ access violation @test(mapped_points_move_between_clients) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn map_window_points(mut view: View<'_>, (from, to, points, count): (Hwnd, Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    if count.0 > POINTS_LIMIT {
        return Err(refused(User32Case::TooManyPoints));
    }
    let Some(start) = client_corner(view.windows, from) else { return missing(&view.strays, from, 0) };
    let Some(end) = client_corner(view.windows, to) else { return missing(&view.strays, to, 0) };
    let by = mapping::relative(start, end);
    let bytes = view.guest.read_vec(points, host_len(mapping::points_bytes(count.0)))?;
    view.guest.write(points, &mapping::moved_points(&bytes, by))?;
    Ok(Answer::new(mapping::point_word(by)))
}

/// デスクトップの (0, 0) の位置のウィンドウ番号か。
const fn is_desktop(hwnd: Hwnd) -> bool {
    hwnd.0 == DESKTOP
}
