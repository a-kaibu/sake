//! `RegisterClassA`・`W`・`ExA`・`ExW`。アイコンを受け付けるかは DLL に尋ねる。
//!
//! Windows 実機 guest/classlong.golden・classexa.golden・ownedpop.golden・bytealign.golden・savebits.golden・classmenu.golden。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;
use sake_core::end::{Broken, Case};
use sake_winapi::encoding::{Encoding, Letters};
use sake_kernel32_core::resources::names::{Hash, ascii_key, key_at};
use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WndClassIn;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::query::WNDCLASSEX_LEN;
use super::{CS_GLOBALCLASS, Class, ClassExtra, ClassIcons, EXTRA_LIMIT, MenuName, Registration, STYLES_WITHOUT_DC, Usage};
use crate::atoms::Atoms;
use crate::cases::User32Case;
use crate::findwindow::SYSTEM_CLASSES;
use crate::names::{class_name, name};
use crate::styles::{CS_CLASSDC, CS_OWNDC, CS_PARENTDC};

/// 受け付ける様式。二つのバイトの境に揃える様式はポップアップと題名の欄のあるウィンドウの長方形を変えない (guest/bytealign.golden)。
/// `CS_SAVEBITS` は作る間と壊す間のメッセージと長方形を変えない (guest/savebits.golden)。
const KNOWN: u32 = STYLES_WITHOUT_DC | CS_OWNDC | CS_CLASSDC | CS_PARENTDC | CS_GLOBALCLASS;
/// `ERROR_INVALID_PARAMETER` になると測った、`hIconSm` の無い `WNDCLASSEXW` の大きさ。
const WNDCLASSEX_SHORT: u32 = 44;
/// 登録を測ったクラスの追加のバイト数の上限 (guest/classlong.golden の limit)。
const CLASS_EXTRA_LIMIT: u32 = 0x1_0000;

/// 登録の関数の状態。
pub struct Registering<'a> {
    /// 登録したクラス (アトムの順)。
    pub classes: &'a mut BTreeMap<u16, Class>,
    /// クラスの追加のバイト。
    pub extras: &'a mut BTreeMap<u16, ClassExtra>,
    /// アトムの表。
    pub atoms: &'a mut Atoms,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 登録で渡したアイコンを受け付けるかの尋ね。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registrable(pub Registration);

impl Ask for Registrable {
    /// 生きているアイコンか 0 なら真。
    type Reply = bool;
}

/// 読み終えて、アイコンの答えを待つ登録。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    class: Class,
    extra: u32,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `wc` の構造体 `name` を読み、32 ビットの並びの先頭 `N` 語にする。
fn words<const N: usize>(guest: &mut Guest<'_>, wc: WndClassIn, name: &str) -> Result<[u32; N], Halt> {
    let size = wc.size(name).ok_or(Halt::Broken(Broken::State("クラスの構造体が型の表に無い")))?;
    let bytes = guest.read_vec(wc.at(), size)?;
    let narrow = wc.narrowed(name, bytes).map_err(|_| refused(User32Case::ClassFieldOver32Bits))?;
    let mut words = [0; N];
    for (word, chunk) in words.iter_mut().zip(narrow.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(words)
}

/// `WNDCLASSEXA`・`WNDCLASSEXW` の 12 語を、`WNDCLASSA` の 10 語と小さいアイコンに分ける。`ERROR_INVALID_PARAMETER` になる
/// cbSize なら `None`。
///
/// # 契約
/// - 拒む: W 版で、cbSize が 44 と 48 のどちらでもないか、cbSize が 48 でモジュールが NULL なら、その場合 (Windows で測っていない)
/// - 後: cbSize が 48 なら cbSize と `hIconSm` を除いた欄を `WNDCLASSA` の順に並べたものと `hIconSm`、他は `None` @test(sake::guests classexa::the_default_host_matches_windows) @test(sake::classexw measured_registration_rows_match_windows) @kani(user_ansi_class_ex_words) @kani(user_ordinary_wide_class_layout)
const fn class_ex_fields(encoding: Encoding, fields: [u32; 12]) -> Result<Option<([u32; 10], u32)>, User32Case> {
    let [size, style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name, small] = fields;
    match (encoding, size) {
        (Encoding::Wide, WNDCLASSEX_LEN) if instance == 0 => Err(User32Case::OtherWideClassForm),
        (Encoding::Ansi | Encoding::Wide, WNDCLASSEX_LEN) => {
            Ok(Some(([style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name], small)))
        }
        (Encoding::Ansi, _) | (Encoding::Wide, WNDCLASSEX_SHORT) => Ok(None),
        (Encoding::Wide, _) => Err(User32Case::OtherWideClassForm),
    }
}

/// クラスのメニューの名前を読む。HIWORD が 0 なら番号の鍵、ASCII の名前は大文字にした名前の鍵、他は名前のバイト。
fn menu_name<L: Letters>(guest: &mut Guest<'_>, at: u32) -> Result<Option<MenuName>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    if L::ENCODING == Encoding::Wide {
        return key_at(guest.reborrow(), (Encoding::Wide, at), Hash::Refuse).map(|key| Some(MenuName::Key(key)));
    }
    Ok(Some(match name(guest, Va::new(at))? {
        Ok(text) if text.is_ascii() => MenuName::Key(ascii_key(&text, Hash::Refuse)?),
        Ok(text) => MenuName::NonAscii(text),
        Err(id) => MenuName::Key(Key::Id(id)),
    }))
}

/// `RegisterClassA` (`L`・`EX` が偽)・`W`・`ExA`・`ExW`。
///
/// # 契約
/// - 拒む: 知らない様式、`CS_OWNDC` と `CS_CLASSDC` の両方、65536 バイトを超えるクラスの追加のバイト、1024 バイトを超えるウィンドウの追加のバイト、扱わないメニューの名前とアイコン、アトムで指定した名前、W 版の空の名前とシステムのクラスの名前、登録したメッセージと同じ名前は止まる
/// - 後: cbSize が合わない Ex と、負のクラスの追加のバイト数、アイコンでない `hIcon` は `ERROR_INVALID_PARAMETER` で 0、A 版の空の名前は `ERROR_INVALID_NAME` で 0、同じモジュールの同じ名前は `ERROR_CLASS_ALREADY_EXISTS` で 0。他は新しいアトムで登録して返す @test(wide_registration_keeps_one_owner_procedure_and_encoding) @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests classexa::the_default_host_matches_windows)
/// - 順序: メニューの名前と名前を確かめ、アイコンを尋ねてからアトムを取り、クラスを登録する
pub struct RegisterClass<L, const EX: bool>(PhantomData<L>);

/// RegisterClassA・W (WNDCLASS)。
pub type RegisterPlain<L> = RegisterClass<L, false>;
/// RegisterClassExA・W (WNDCLASSEX)。
pub type RegisterEx<L> = RegisterClass<L, true>;

impl<L: Letters, const EX: bool> Operation for RegisterClass<L, EX> {
    type Args = (WndClassIn,);
    type State<'a> = Registering<'a>;
    type Ask = Registrable;
    type Next = Pending;

    fn start(mut view: Registering<'_>, (wc,): (WndClassIn,)) -> Result<Step<Registrable, Pending>, Halt> {
        let encoding = L::ENCODING;
        let (fields, small) = if EX {
            let fields = words(&mut view.guest, wc, L::ENCODING.pick("WNDCLASSEXA", "WNDCLASSEXW"))?;
            match class_ex_fields(encoding, fields).map_err(refused)? {
                Some(split) => split,
                None => return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))),
            }
        } else {
            (words(&mut view.guest, wc, L::ENCODING.pick("WNDCLASSA", "WNDCLASSW"))?, 0)
        };
        let [style, proc_addr, class_extra, window_extra, instance, big, cursor, background, menu, class] = fields;
        if style & !KNOWN != 0 {
            return Err(refused(User32Case::OtherClassStyle));
        }
        if style & (CS_OWNDC | CS_CLASSDC) == CS_OWNDC | CS_CLASSDC {
            return Err(refused(User32Case::OwnAndClassDc));
        }
        if class_extra.cast_signed() < 0 {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        if class_extra > CLASS_EXTRA_LIMIT {
            return Err(refused(User32Case::ClassExtraOver65536));
        }
        if window_extra > EXTRA_LIMIT {
            return Err(refused(User32Case::WindowExtraOver1024));
        }
        let menu_name = menu_name::<L>(&mut view.guest, menu)?;
        let text = class_name::<L>(&mut view.guest, Va::new(class))?.map_err(|_| refused(User32Case::ClassNameByAtom))?;
        if L::ENCODING == Encoding::Ansi && text.is_empty() {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_NAME, 0)));
        }
        let icons = Registration { big, small };
        let class = Class {
            encoding, key: text.to_ascii_uppercase().into_boxed_slice(), name: text, atom: 0, instance, proc_addr, style, window_extra,
            icons: ClassIcons::registered(icons), background, cursor, menu_name, windows: Usage::default(),
        };
        Ok(Step::Ask(Registrable(icons), Pending { class, extra: class_extra }))
    }

    fn resume(view: Registering<'_>, Pending { mut class, extra }: Pending, registrable: bool) -> Result<Step<Registrable, Pending>, Halt> {
        if !registrable {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        if L::ENCODING == Encoding::Wide && (class.key.is_empty() || SYSTEM_CLASSES.contains(&&*class.key)) {
            return Err(refused(User32Case::EmptyNameOrSystemClass));
        }
        if view.atoms.message(&class.key).is_some() {
            return Err(refused(User32Case::NameOfRegisteredMessage));
        }
        let new = class.registration();
        if view.classes.values().any(|old| *old.key == *class.key && old.registration().blocks(new)) {
            return Ok(Step::Done(Answer::fail(WinError::CLASS_ALREADY_EXISTS, 0)));
        }
        let atom = view.atoms.take().ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
        class.atom = atom;
        view.classes.insert(atom, class);
        if extra != 0 {
            view.extras.insert(atom, ClassExtra::zeroed(extra));
        }
        Ok(Step::Done(Answer::new(u32::from(atom))))
    }
}
