//! 名前でウィンドウを探す関数 (user32 の `FindWindowA`・`FindWindowW`・`FindWindowExA`・`FindWindowExW`)。
//!
//! Windows 実機 (guest/findwin.golden・guest/comboedit.golden) で測った規則: クラスはアトムか大文字と小文字を区別しない名前、題は
//! 名前の照合の大文字の表で畳んだ単位の全体で比べる。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::encoding::{Encoding, Letters};
use sake_core::end::{Broken, Case};
use sake_host::fold_unit;
use sake_kernel32_core::codepage::{CodePage, cp932::Invalid, widen};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::names::{self, NAME_LIMIT};
use crate::window::{Family, Life, SHELL, Window};
use crate::windows::Windows;

/// システムのコントロールのクラスの名前 (大文字)。
pub const SYSTEM_CLASSES: [&[u8]; 9] =
    [b"BUTTON", b"EDIT", b"STATIC", b"LISTBOX", b"COMBOBOX", b"SCROLLBAR", b"MDICLIENT", b"COMBOLBOX", b"#32770"];

/// シェルのウィンドウの題。
const SHELL_TITLE: &str = "Program Manager";

/// ウィンドウの表の外の、探すのに使う状態。
pub trait Facts {
    /// ウィンドウ `hwnd` がコンボボックスの開く一覧か。
    fn combo_list_window(&self, hwnd: Hwnd) -> bool;
    /// ウィンドウ `hwnd` が文字を自分で持つ Edit の仲間か。
    fn edits_text(&self, hwnd: Hwnd) -> bool;
    /// アトム `atom` のクラスの、照合に使う大文字の名前。
    fn class_key(&self, atom: u16) -> Option<&[u8]>;
    /// 大文字の名前 `key` のクラスを登録したか。
    fn registered(&self, key: &[u8]) -> bool;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表の外の状態。
    pub facts: &'a dyn Facts,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 探すクラス。
#[derive(Debug, PartialEq, Eq)]
enum ClassWanted {
    /// 全てのクラス (NULL)。
    Any,
    /// アトム。
    Atom(u16),
    /// 名前 (大文字)。
    Key(Vec<u8>),
}

impl ClassWanted {
    /// ウィンドウ `window` のクラスが探すクラスか。
    fn matches(&self, facts: &dyn Facts, window: &Window) -> bool {
        match self {
            Self::Any => true,
            Self::Atom(atom) => window.atom == *atom,
            Self::Key(key) => facts.class_key(window.atom) == Some(key.as_slice()),
        }
    }
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 題の単位を、名前の照合の大文字の表で畳む。
///
/// # 契約
/// - 後: 各々の単位を `fold_unit` で畳んだ同じ長さの並び @kani(findwin_title_fold) @test(sake::guests findwin::the_default_host_matches_windows)
fn folded(units: &[u16]) -> Vec<u16> {
    units.iter().copied().map(fold_unit).collect()
}

/// 題を比べるための形: 既定の ANSI コードページから UTF-16 にし、[`folded`] で畳んだ単位。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗すれば `None`
/// - 後: 932 は `MultiByteToWideChar(932, 0)` と同じ単位 (変換できない組は置き換える)、1252 は `MultiByteToWideChar(1252, 0)` と同じ表の単位を畳んだもの @kani(findwin_title_fold) @test(sake::guests findwin::the_default_host_matches_windows)
fn folded_title(text: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    widen(text, code_page, Invalid::Replace).map(|units| folded(&units))
}

/// `FindWindowExA` が見始める子の位置: `after` が NULL (`None`) なら最初の子、子 (並びの `at`) ならその次。
///
/// # 契約
/// - 拒む: 次の位置が usize を超えれば `None`
/// - 後: `None` は 0、`Some(at)` は `at + 1` @kani(find_child_start) @test(sake::guests comboedit::the_default_host_matches_windows)
const fn search_start(after_at: Option<usize>) -> Option<usize> {
    match after_at {
        None => Some(0),
        Some(at) => at.checked_add(1),
    }
}

impl View<'_> {
    /// クラスの引数。
    fn class<L: Letters>(&mut self, at: Va) -> Result<ClassWanted, Halt> {
        let name = names::class_name::<L>(&mut self.guest, at)?;
        Ok(match name {
            Ok(mut text) => {
                text.make_ascii_uppercase();
                ClassWanted::Key(text)
            }
            Err(0) => ClassWanted::Any,
            Err(atom) => ClassWanted::Atom(atom),
        })
    }

    /// 表の外のシェルのウィンドウ (クラス `Progman`、題 `Program Manager`) が、クラス `class` と題 `title` の探すものに当たるか。
    /// どちらも NULL の検索には数えない (Windows の並びで何が先に来るかを測っていない)。
    fn shell_matches(class: &ClassWanted, title: Option<&[u16]>) -> bool {
        let class_matches = match class {
            ClassWanted::Any => title.is_some(),
            ClassWanted::Key(key) => key.as_slice() == b"PROGMAN",
            ClassWanted::Atom(_) => false,
        };
        class_matches && title.is_none_or(|wanted| folded(&SHELL_TITLE.encode_utf16().collect::<Vec<u16>>()) == wanted)
    }

    /// 題の引数の畳んだ単位。NULL は `None`。
    fn title<L: Letters>(&mut self, at: Va) -> Result<Option<Vec<u16>>, Halt> {
        if L::ENCODING == Encoding::Wide && at.get() >> 16 != 0 {
            let units = self.guest.wide_string(at, NAME_LIMIT)?.ok_or(refused(User32Case::NameOver256Bytes))?;
            return Ok(Some(folded(&units)));
        }
        match names::name(&mut self.guest, at)? {
            Ok(text) => Ok(Some(folded_title(&text, self.code_page).ok_or(refused(User32Case::FindTitleNonAsciiIn1252))?)),
            Err(0) => Ok(None),
            Err(_) => Err(refused(User32Case::NameOver256Bytes)),
        }
    }

    /// ウィンドウ `window` が最上位のウィンドウの並びに現れるか。
    fn listed_top(&self, hwnd: Hwnd, window: &Window) -> Result<bool, Halt> {
        // コンボボックスの開く一覧 (クラス ComboLBox) は Windows では親の無いウィンドウで、列挙に現れる。
        if self.facts.combo_list_window(hwnd) {
            return Err(refused(User32Case::ComboListWindow));
        }
        if matches!(window.family, Family::Child { .. }) {
            return Ok(false);
        }
        if window.life != Life::Alive {
            return Err(refused(User32Case::FindWithDyingWindow));
        }
        Ok(true)
    }
}

/// `FindWindowA` と `FindWindowW`。
///
/// # Errors
///
/// 256 単位を超える名前、HIWORD が 0 で 0 でない題、W 版の ASCII でないクラス、作成か破棄の途中のウィンドウ、当たる見えるウィンドウ。
///
/// # 契約
/// - 後: このプロセスの最上位のウィンドウのうちクラス (名前は大文字と小文字を区別しない、アトム、NULL は全て) と題 (NULL は全て、他は畳んだ単位の全体が等しい) の当たる最も新しいものを返し、無ければシェルのウィンドウが当たればそれ、他は 0。最後のエラーは変えない @test(the_newest_match_is_found) @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
pub fn find_window<L: Letters>(mut view: View<'_>, (class_name, window_name): (Va, Va)) -> Result<Answer, Halt> {
    let class = view.class::<L>(class_name)?;
    let title = view.title::<L>(window_name)?;
    let mut found = None;
    // ハンドルは作った順に大きくなるので、後ろから見ると新しい順。
    for (hwnd, window) in view.windows.iter().rev() {
        if !view.listed_top(*hwnd, window)? {
            continue;
        }
        let title_matches = title.as_ref().is_none_or(|wanted| folded(window.text.units()) == *wanted);
        if class.matches(view.facts, window) && title_matches {
            if window.visible() {
                return Err(refused(User32Case::FindAmongVisible));
            }
            found = found.or(Some(*hwnd));
        }
    }
    let shell = View::shell_matches(&class, title.as_deref()).then_some(SHELL);
    Ok(Answer::new(found.map(|hwnd| hwnd.0).or(shell).absent(Absent::NotFound, 0)))
}

/// `FindWindowExA` と `FindWindowExW`。
///
/// # Errors
///
/// 読む名前の [`find_window`] の拒むもの、NULL・HWND_MESSAGE・無い親、見える親、親の子でない `after`、破棄の途中の子、
/// 登録もシステムのクラスでもないクラスの名前、文字を持つ Edit の題との照合。
///
/// # 契約
/// - 後: 親の直の子のうち `after` の後 (NULL なら最初) からクラスと題の当たる最初の子を返し、無ければ 0。最後のエラーは変えない @test(the_next_child_after_is_found) @test(sake::guests comboedit::the_default_host_matches_windows) @test(sake::guests dlgtextw::the_default_host_matches_windows)
pub fn find_window_ex<L: Letters>(mut view: View<'_>, (parent, after, class_name, window_name): (Hwnd, Hwnd, Va, Va)) -> Result<Answer, Halt> {
    let class = view.class::<L>(class_name)?;
    let title = view.title::<L>(window_name)?;
    if let ClassWanted::Key(key) = &class
        && !view.facts.registered(key)
        && !SYSTEM_CLASSES.contains(&key.as_slice())
    {
        return Err(refused(User32Case::FindUnregisteredClass));
    }
    let Some(window) = view.windows.get(&parent) else { return Err(refused(User32Case::FindChildOfNoWindow)) };
    if view.windows.shown(parent) {
        return Err(refused(User32Case::FindAmongVisible));
    }
    let after_at = if after.0 == 0 {
        None
    } else {
        Some(window.children.iter().position(|child| child.0 == after.0).ok_or(refused(User32Case::FindAfterNotChild))?)
    };
    let start = search_start(after_at).ok_or(Halt::Broken(Broken::State("子の位置")))?;
    for hwnd in window.children.iter().skip(start) {
        let child = view.windows.get(hwnd).ok_or(Halt::Broken(Broken::State("子のウィンドウが無い")))?;
        if child.life != Life::Alive {
            return Err(refused(User32Case::FindWithDyingWindow));
        }
        let title_matches = match &title {
            None => true,
            Some(wanted) => {
                // Edit は文字を自分で持つので、文字を持つ Edit の題 (ウィンドウの名前) は測っていない。
                if view.facts.edits_text(*hwnd) && !child.text.is_empty() {
                    return Err(refused(User32Case::FindEditTitle));
                }
                folded(child.text.units()) == *wanted
            }
        };
        if class.matches(view.facts, child) && title_matches {
            return Ok(Answer::new(hwnd.0));
        }
    }
    Ok(Answer::new(0))
}
