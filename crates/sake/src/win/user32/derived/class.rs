//! GetClassInfoA が答えるシステムのクラス (EDIT・LISTBOX・BUTTON・STATIC・COMBOBOX・SCROLLBAR と、riched20・riched32 の RichEdit のクラス)。
//!
//! Windows 実機: システムのクラスは、モジュールが NULL でも自分のモジュールでも引け、hInstance の欄は問うたモジュールになる。
//! Common-Controls 6 の manifest のあるプロセス (guest/stdctl.golden・guest/clsinit.golden) は comctl32 の版 6 のクラスを、無いプロセス
//! (guest/richview.golden) は user32 のクラスを答え、様式・追加のバイト・背景が違う。版 6 のクラスをプロセスで初めて問うと、最初の
//! 一つは最後のエラーを 0 に、他は ERROR_CLASS_DOES_NOT_EXIST にして、在ると答える (InitCommonControls の後でも、無いクラスを先に
//! 問うても同じ)。riched20 を読み込んでいれば最初の一つは ERROR_MOD_NOT_FOUND (guest/clsrich.golden)、その前に縦の棒のある
//! RichEdit20A を作っていれば最初の一つから ERROR_CLASS_DOES_NOT_EXIST (guest/ctltwo.golden)。プロセスのウィンドウが一度でもフォーカスを
//! 受けていれば (入力の部品の読み込み)、最初の一つは riched20 と同じく ERROR_MOD_NOT_FOUND (guest/wizpaint.ja-golden。隠れたウィンドウを作るか、
//! 活性にしないで見せただけなら 0)。

use sake_save::Save;
use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::win::abi::{self, Guest};
use crate::win::api::{Dll, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::state;
use super::super::control::{CONTROL_PROC, SystemClass};
use super::super::sysclass::{IDC_ARROW, IDC_IBEAM};

/// CS_GLOBALCLASS。
const CS_GLOBALCLASS: u32 = 0x4000;
/// COLOR_WINDOW + 1。
const WINDOW_BRUSH: u32 = 6;
/// RT_MANIFEST。
const RT_MANIFEST: u16 = 24;
/// 実行ファイルの manifest の番号 (CREATEPROCESS_MANIFEST_RESOURCE_ID)。
const PROCESS_MANIFEST: u16 = 1;
/// manifest の、コモンコントロールの名前。
const COMMON_CONTROLS: &[u8] = b"\"Microsoft.Windows.Common-Controls\"";
/// manifest の、版 6。
const VERSION_6: &[u8] = b"version=\"6.0.0.0\"";
/// 要素の終わり。
const ELEMENT_END: u8 = b'>';

/// 版 6 のクラスを問うた覚え (プロセスごと)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Queries {
    /// 問うたクラスのビット ([`Known::bit`])。
    #[save(1)]
    asked: u8,
    /// 縦の棒のある RichEdit20A を作って、版 6 の comctl32 を使い始めたか。
    #[save(2)]
    begun: bool,
    /// プロセスのウィンドウがフォーカスを受けたことがあるか。
    #[save(3)]
    focused: bool,
    /// 版 6 の EDIT の手続きが WM_SETFONT を受けたことがあるか。
    #[save(4)]
    dressed: bool,
}

impl Queries {
    /// 縦の棒のある RichEdit20A を作った後の覚え (Windows 実機 guest/ctltwo.golden)。
    ///
    /// # 契約
    /// - 後: 問うたビットはそのままで、使い始めている @kani(user_class_query_begun)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Queries)]
    pub const fn begin(self) -> Queries {
        Queries { begun: true, ..self }
    }

    /// プロセスのウィンドウがフォーカスを受けた後の覚え (日本語版 Windows 808 の guest/wizpaint.ja-golden)。
    ///
    /// # 契約
    /// - 後: フォーカスを受けたことになり、他はそのまま @kani(user_class_query_begun)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Queries)]
    pub const fn focus(self) -> Queries {
        Queries { focused: true, ..self }
    }

    /// 版 6 の EDIT の手続きが WM_SETFONT を受けた後の覚えと、初めてだったか (日本語版 Windows 808 の guest/wizedit.ja-golden)。
    ///
    /// # 契約
    /// - 後: 受けたことになり、他はそのまま。前に受けていなければ真 @kani(user_class_query_begun)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> (Queries, bool))]
    pub(super) const fn dress(self) -> (Queries, bool) {
        (Queries { dressed: true, ..self }, !self.dressed)
    }

    /// クラスのビット `bit` を問うた後の覚えと、書く最後のエラー (書かなければ `None`)。riched20 を読み込んでいれば `rich`。
    ///
    /// # 契約
    /// - 後: ビットを立てる。初めてのビットなら、使い始めた後は ERROR_CLASS_DOES_NOT_EXIST、使い始める問いは `rich` かフォーカスを受けたことがあれば ERROR_MOD_NOT_FOUND、他は 0 @kani(user_class_query_errors)
    ///
    /// 篩型で絞らない: ビットはどの値でも (足すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u8, bool) -> (Queries, Option<WinError>))]
    pub const fn ask(self, bit: u8, rich: bool) -> (Queries, Option<WinError>) {
        let error = if self.asked & bit != 0 {
            None
        } else if self.begun {
            Some(WinError::CLASS_DOES_NOT_EXIST)
        } else if rich || self.focused {
            Some(WinError::MOD_NOT_FOUND)
        } else {
            Some(WinError::SUCCESS)
        };
        (Queries { asked: self.asked | bit, begun: true, ..self }, error)
    }
}

/// 答えの分かるシステムのクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Known {
    /// EDIT。
    Edit,
    /// LISTBOX。
    ListBox,
    /// BUTTON。
    Button,
    /// STATIC。
    Static,
    /// COMBOBOX。
    ComboBox,
    /// SCROLLBAR。
    ScrollBar,
}

/// クラスの、版ごとに違う情報 (様式、ウィンドウの追加のバイト、背景)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 様式。
    pub style: u32,
    /// ウィンドウの追加のバイト。
    pub window_extra: u32,
    /// 背景。
    pub background: u32,
}

impl Known {
    /// 大文字にした名前 `key` のクラス。
    ///
    /// # 契約
    /// - 拒む: 答えの分かるクラスの名前でなければ `None`
    /// - 後: そのクラス @test(sake::guests stdctl::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&[u8]) -> Option<Known>)]
    pub(in crate::win::user32) const fn named(key: &[u8]) -> Option<Known> {
        match key {
            b"EDIT" => Some(Known::Edit),
            b"LISTBOX" => Some(Known::ListBox),
            b"BUTTON" => Some(Known::Button),
            b"STATIC" => Some(Known::Static),
            b"COMBOBOX" => Some(Known::ComboBox),
            b"SCROLLBAR" => Some(Known::ScrollBar),
            _ => None,
        }
    }

    /// [`Queries`] のビット。
    ///
    /// # 契約
    /// - 後: クラスごとに違う一つのビット @kani(user_known_class_bits)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8)]
    pub(super) const fn bit(self) -> u8 {
        match self {
            Known::Edit => 1,
            Known::ListBox => 2,
            Known::Button => 4,
            Known::Static => 8,
            Known::ComboBox => 16,
            Known::ScrollBar => 32,
        }
    }

    /// 版 6 のクラス (`themed`) か、user32 のクラスの情報。
    ///
    /// # 契約
    /// - 後: Windows 実機の GetClassInfoA の答え @kani(user_known_class_shapes) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> Shape)]
    pub(super) const fn shape(self, themed: bool) -> Shape {
        let (style, window_extra, background) = match (self, themed) {
            (Known::Edit | Known::Static | Known::ListBox, false) => (0x0088, 8, 0),
            (Known::Button | Known::ComboBox, false) => (0x008B, 8, 0),
            (Known::ScrollBar, false) => (0x0088, 0x50, 0),
            (Known::Edit | Known::Static, true) => (CS_GLOBALCLASS | 0x0088, 4, 0),
            (Known::ListBox, true) => (CS_GLOBALCLASS | 0x0088, 4, WINDOW_BRUSH),
            (Known::Button | Known::ComboBox, true) => (CS_GLOBALCLASS | 0x008B, 4, 0),
            (Known::ScrollBar, true) => (CS_GLOBALCLASS | 0x008B, 0x160, 0),
        };
        Shape { style, window_extra, background }
    }

    /// クラスのカーソル。
    ///
    /// # 契約
    /// - 後: EDIT は IDC_IBEAM、他は IDC_ARROW @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests sysclass::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn cursor(self) -> u32 {
        match self {
            Known::Edit => IDC_IBEAM,
            Known::ListBox | Known::Button | Known::Static | Known::ComboBox | Known::ScrollBar => IDC_ARROW,
        }
    }

    /// クラスのアトム (システムのクラスの表の番号) と、手続きの sake.dll の入口の名前。
    ///
    /// # 契約
    /// - 後: [`SystemClass::atom`] と重ならないか同じクラスの番号と、入口の名前 @test(known_classes_share_the_system_atoms)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
    #[flux_rs::spec(fn(Self) -> (u16, &str))]
    const fn identity(self) -> (u16, &'static str) {
        match self {
            Known::Edit => (0x8081, super::EDIT_PROC),
            Known::ListBox => (0x8083, super::LIST_BOX_PROC),
            Known::Button => (0x8080, super::BUTTON_PROC),
            Known::Static => (0x8082, super::STATIC_PROC),
            Known::ComboBox => (0x8085, super::COMBO_BOX_PROC),
            Known::ScrollBar => (0x8084, CONTROL_PROC),
        }
    }
}

/// manifest の文字列 `text` が、コモンコントロールの版 6 を求めるか。
///
/// # 契約
/// - 拒む: コモンコントロールの名前があって版 6 でなければ (Windows で測っていない) `None`
/// - 後: 名前と版 6 が同じ要素にあれば真、名前が無ければ偽 @test(only_version_6_is_told_from_a_manifest)
///
/// 篩型で絞らない: 文字はどの長さでも (探すだけ)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> Option<bool>)]
fn asks_version_6(text: &[u8]) -> Option<bool> {
    let holds = |part: &[u8], word: &[u8]| part.windows(word.len()).any(|window| window == word);
    for element in text.split(|byte| *byte == ELEMENT_END) {
        if holds(element, COMMON_CONTROLS) {
            return holds(element, VERSION_6).then_some(true);
        }
    }
    Some(false)
}

/// 実行ファイルの manifest が Common-Controls 6 を求めるか。
///
/// # 契約
/// - 拒む: 言語の二つ以上ある manifest か、[`asks_version_6`] の拒むものなら `End`
/// - 後: 番号 1 の RT_MANIFEST が無ければ偽、在れば [`asks_version_6`] の答え @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を読むために借りる
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<User>, &str) -> Result<bool, End>)]
pub(in crate::win::user32) fn common_controls_6(ctx: &mut Ctx<'_, '_, User>, api: &'static str) -> Result<bool, End> {
    let core = ctx.core();
    let base = core.image_base;
    let process = core.process;
    let resources = core.resources_of(base).map_err(|_| state("実行ファイルの資源"))?;
    let data = match resources.map_or(&[][..], |resources| resources.languages(&Key::Id(RT_MANIFEST), &Key::Id(PROCESS_MANIFEST))) {
        [] => return Ok(false),
        [data] => *data,
        [_, _, ..] => return Err(unsupported(api, User32Case::UnmeasuredManifest)),
    };
    let text = abi::read_vec(process, ctx.env(), Va::new(base.wrapping_add(data.rva)), crate::guest::host_len(data.size)).or_none()?.ok_or(state("manifest を読めない"))?;
    asks_version_6(&text).ok_or(unsupported(api, User32Case::UnmeasuredManifest))
}

/// モジュール `instance` に問うたシステムのクラス `class` の WNDCLASSA の語 (名前は問うたポインタ `name`) とアトム。版 6 のクラスを
/// 初めて問うたら最後のエラーを書く。
///
/// # 契約
/// - 拒む: [`common_controls_6`] の拒むもの、境界の入口が尽きれば内部の不変条件の違反
/// - 後: 様式・手続き・0・追加のバイト・モジュール・0・カーソル・背景・0・名前と、アトム @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests clsinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 問うた覚えを付けた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: モジュールと番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Known, u32, u32) -> Result<([u32; 10], u16), End>)]
pub(in crate::win::user32) fn describe(ctx: &mut Ctx<'_, '_, User>, api: &'static str, class: Known, instance: u32, name: u32) -> Result<([u32; 10], u16), End> {
    let themed = common_controls_6(ctx, api)?;
    let (atom, gate) = class.identity();
    let proc_addr = super::super::needs::api_gate(ctx, Dll::Sake, gate)?;
    let cursor = super::super::icons::system_cursor(class.cursor());
    if themed {
        let rich = super::super::needs::table_loaded(ctx, "riched20");
        let queries = &mut ctx.dll_mut().local.class_queries;
        let (after, error) = queries.ask(class.bit(), rich);
        *queries = after;
        if let Some(error) = error {
            ctx.set_last_error(error)?;
        }
    }
    let Shape { style, window_extra, background } = class.shape(themed);
    Ok(([style, proc_addr, 0, window_extra, instance, 0, cursor, background, 0, name], atom))
}

/// モジュール `instance` に問うた RichEdit のクラスの WNDCLASSA の語とアトム (そのクラスを作る DLL を読み込んだ後)。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: GetClassInfoExA と同じ様式・手続き・追加のバイト・背景に、問うたモジュールと名前。カーソルは NULL で、最後のエラーは変えない @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests rich20::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録する途中で止まる
///
/// 篩型で絞らない: モジュールと番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, SystemClass, u32, u32) -> Result<([u32; 10], u16), End>)]
pub(in crate::win::user32) fn describe_rich(ctx: &mut Ctx<'_, '_, User>, class: SystemClass, instance: u32, name: u32) -> Result<([u32; 10], u16), End> {
    use super::super::richedit::{CLASS_BACKGROUND, CLASS_STYLE};
    let (atom, proc_addr) = super::super::control::ensure_class(ctx, class)?;
    Ok(([CLASS_STYLE, proc_addr, 0, class.window_extra(), instance, 0, 0, CLASS_BACKGROUND, 0, name], atom))
}

#[cfg(test)]
mod tests {
    use super::{Known, SystemClass, asks_version_6};

    /// 版 6 の名前と版が同じ要素にある manifest だけを版 6 とし、他の版は分からないとする。
    #[test]
    fn only_version_6_is_told_from_a_manifest() {
        assert_eq!(asks_version_6(b"<assembly></assembly>"), Some(false));
        assert_eq!(asks_version_6(b"<assemblyIdentity name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"/>"), Some(true));
        assert_eq!(asks_version_6(b"<assemblyIdentity version=\"6.0.0.0\" name=\"Setup\"/><assemblyIdentity name=\"Microsoft.Windows.Common-Controls\" version=\"5.82.0.0\"/>"), None);
    }

    /// コントロールとしても作るクラスのアトムは、クラスの表と同じ番号。
    #[test]
    fn known_classes_share_the_system_atoms() {
        for (known, system) in [(Known::Edit, SystemClass::Edit), (Known::Button, SystemClass::Button), (Known::Static, SystemClass::Static), (Known::ComboBox, SystemClass::ComboBox)] {
            assert_eq!(Some(known.identity().0), system.atom());
        }
    }
}

#[cfg(kani)]
mod proofs;
