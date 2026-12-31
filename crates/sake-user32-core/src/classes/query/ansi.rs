//! A のクラスの照会 (`GetClassInfoA` と `GetClassInfoExA`)。
//!
//! ゲストが登録した A のクラスは core が答える。システムと `RichEdit` のクラスは作る DLL が持つので尋ねる。
//! `GetClassInfoExA` は測った `RichEdit` のクラスだけに答え、名前・クラスの有無・cbSize を確かめてからクラスを作ってもらう。

use core::marker::PhantomData;

use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{View, WNDCLASSEX_LEN, refused};
use crate::cases::User32Case;
use crate::classes::ClassExtra;
use crate::classscope::{atomic, named};
use crate::names::name;

/// `RichEdit` のクラスの様式 (`CS_GLOBALCLASS` | `CS_PARENTDC` | `CS_DBLCLKS`、guest/richedit.golden の style)。
pub const RICH_CLASS_STYLE: u32 = 0x4000 | 0x0080 | 0x0008;
/// `RichEdit` のクラスの背景 (`COLOR_WINDOW` + 1、guest/richedit.golden の background)。
pub const RICH_CLASS_BACKGROUND: u32 = 5 + 1;

/// ゲストのクラスに無い名前の、システムと `RichEdit` のクラスの WNDCLASSA を尋ねる。
#[derive(Debug)]
pub struct Foreign {
    /// 大文字にした名前。
    pub key: Vec<u8>,
    /// 照会したモジュール。
    pub instance: u32,
    /// 照会した名前の番地。
    pub name: u32,
}

/// [`Foreign`] の答え: クラスの WNDCLASSA の 10 語とアトム。
#[derive(Debug)]
pub struct Described {
    /// 10 語。
    pub words: [u32; 10],
    /// アトム。
    pub atom: u16,
}

impl Ask for Foreign {
    type Reply = Option<Described>;
}

/// `GetClassInfoA`。
///
/// # 契約
/// - 拒む: NULL のモジュールに問うたアトム、W で登録したクラス、アイコンを替えたクラス、メニューの名前のあるクラス、書けない構造体は止まる
/// - 後: ゲストのクラスか DLL のクラスの WNDCLASSA を書いてアトムを返し最後のエラーは変えない。無ければ書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(a_found_ansi_class_is_described) @test(sake::guests sysclass::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
pub struct GetClassInfoAnsi(PhantomData<()>);

/// 10 語を `wc` へ書く。
fn write(state: &mut View<'_>, wc: Va, words: [u32; 10]) -> Result<(), Halt> {
    refuse_fault(state.guest.write_words(wc, &words), User32Case::UnwritableWndClassA)
}

impl Operation for GetClassInfoAnsi {
    type Args = (Hinstance, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Foreign;
    type Next = Va;

    fn start(mut state: View<'_>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Step<Foreign, Va>, Halt> {
        let instance = instance.0;
        let asked = name(&mut state.guest, class_name)?.map(|mut key| {
            key.make_ascii_uppercase();
            key
        });
        let found = match &asked {
            Ok(key) => named(state.classes, key, instance),
            Err(_) if instance == 0 => return Err(refused(User32Case::NullModuleSystemClass)),
            Err(atom) => atomic(state.classes, *atom, instance),
        };
        let guest = found.and_then(|atom| state.classes.get(&atom)).filter(|class| class.instance != 0);
        let Some(class) = guest else {
            return Ok(match asked {
                Ok(key) => Step::Ask(Foreign { key, instance, name: class_name.get() }, wc),
                Err(_) => Step::Done(Answer::fail(WinError::CLASS_DOES_NOT_EXIST, 0)),
            });
        };
        if matches!(class.encoding, Encoding::Wide) {
            return Err(refused(User32Case::WideClass));
        }
        if class.icons.replaced {
            return Err(refused(User32Case::ClassIconReplaced));
        }
        if class.menu_name.is_some() {
            return Err(refused(User32Case::ClassMenuNameInfo));
        }
        let extra = state.extras.get(&class.atom).map(ClassExtra::length).absent(Absent::NotFound, 0);
        let atom = class.atom;
        let words = [class.style, class.proc_addr, extra, class.window_extra, instance, class.icons.big, class.cursor, class.background, 0, class_name.get()];
        write(&mut state, wc, words)?;
        Ok(Step::Done(Answer::new(u32::from(atom))))
    }

    fn resume(mut state: View<'_>, wc: Va, found: Option<Described>) -> Result<Step<Foreign, Va>, Halt> {
        let Some(Described { words, atom }) = found else { return Ok(Step::Done(Answer::fail(WinError::CLASS_DOES_NOT_EXIST, 0))) };
        write(&mut state, wc, words)?;
        Ok(Step::Done(Answer::new(u32::from(atom))))
    }
}

/// `GetClassInfoExA` が `RichEdit` のクラスを持つ DLL へ頼むこと。
#[derive(Debug)]
pub enum RichAsk {
    /// 大文字にした名前 `key` の `RichEdit` のクラスが今在るか。測っていない名前は DLL が止める。
    Present(Vec<u8>),
    /// 名前 `key` の `RichEdit` のクラスを作る。
    Make(Vec<u8>),
}

/// [`RichAsk`] の答え。
#[derive(Clone, Copy, Debug)]
pub enum RichReply {
    /// クラスが無い。
    Absent,
    /// クラスが在る。
    Present,
    /// 作ったクラス。
    Made(Made),
}

/// 作った `RichEdit` のクラス。
#[derive(Clone, Copy, Debug)]
pub struct Made {
    /// アトム。
    pub atom: u16,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// ウィンドウの追加のバイト数。
    pub window_extra: u32,
}

impl Ask for RichAsk {
    type Reply = RichReply;
}

/// 呼び出しの引数のうち、続きで使うもの。
#[derive(Clone, Debug, Save)]
pub struct Rich {
    key: Vec<u8>,
    name: Va,
    wc: Va,
}

/// `GetClassInfoExA`。
///
/// # 契約
/// - 拒む: NULL でないモジュール、アトム、ゲストが同じ名前のクラスを登録した名前、読めないか 48 でない cbSize、書けない構造体、DLL の拒む名前は止まる
/// - 後: 在る `RichEdit` のクラスの WNDCLASSEXA (cbSize はそのまま) を書いてアトムを返し最後のエラーは変えない。無ければ書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(an_ansi_class_ex_is_made_after_the_size_check) @test(sake::guests richedit::the_default_host_matches_windows)
/// - 順序: 名前・クラスの有無・cbSize を確かめてからクラスを作り、まとめて書く
pub struct GetClassInfoExAnsi(PhantomData<()>);

impl Operation for GetClassInfoExAnsi {
    type Args = (Hinstance, Va, Va);
    type State<'a> = View<'a>;
    type Ask = RichAsk;
    type Next = Rich;

    fn start(mut state: View<'_>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Step<RichAsk, Rich>, Halt> {
        if instance.0 != 0 {
            return Err(refused(User32Case::ModuleClassInfoEx));
        }
        let Ok(mut key) = name(&mut state.guest, class_name)? else { return Err(refused(User32Case::UnmeasuredGlobalClassQuery)) };
        key.make_ascii_uppercase();
        if state.classes.values().any(|class| *class.key == *key && class.instance != 0) {
            return Err(refused(User32Case::GlobalClassShadowed));
        }
        Ok(Step::Ask(RichAsk::Present(key.clone()), Rich { key, name: class_name, wc }))
    }

    fn resume(mut state: View<'_>, rich: Rich, reply: RichReply) -> Result<Step<RichAsk, Rich>, Halt> {
        match reply {
            RichReply::Absent => Ok(Step::Done(Answer::fail(WinError::CLASS_DOES_NOT_EXIST, 0))),
            RichReply::Present => {
                if refuse_fault(state.guest.words::<1>(rich.wc), User32Case::UnreadableOrWrongCbSize)? != [WNDCLASSEX_LEN] {
                    return Err(refused(User32Case::UnreadableOrWrongCbSize));
                }
                Ok(Step::Ask(RichAsk::Make(rich.key.clone()), rich))
            }
            RichReply::Made(made) => {
                state.write_long(rich.wc, rich_info(made, rich.name), User32Case::UnwritableWndClassExA)?;
                Ok(Step::Done(Answer::new(u32::from(made.atom))))
            }
        }
    }
}

/// `RichEdit` のクラスの WNDCLASSEXA の 12 語 (cbSize・style・lpfnWndProc・cbClsExtra・cbWndExtra・hInstance・hIcon・hCursor・
/// hbrBackground・lpszMenuName・lpszClassName・hIconSm)。
///
/// # 契約
/// - 後: 様式 [`RICH_CLASS_STYLE`]・手続き・追加のバイト・背景 [`RICH_CLASS_BACKGROUND`]・照会した名前、他は 0 @kani(rich_class_info_words)
const fn rich_info(made: Made, name: Va) -> [u32; 12] {
    [WNDCLASSEX_LEN, RICH_CLASS_STYLE, made.proc_addr, 0, made.window_extra, 0, 0, 0, RICH_CLASS_BACKGROUND, 0, name.get(), 0]
}

#[cfg(kani)]
mod proofs;
