//! SHChangeNotify の処理。知らせを受け取る側 (エクスプローラーや登録したウィンドウ) は無いので、呼び手に見えるのは項目の読み出しと
//! 呼んだ後の最後のエラーだけ (Windows 実機 guest/shchange.golden・shchange2.golden・shchange3.golden)。
//!
//! 最後のエラーは、プロセスのシェルがまだ名前を扱っていなければ ERROR_MOD_NOT_FOUND、扱った後は 0。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

/// 渡し方の番号の欄 (SHCNF_TYPE)。
const TYPE: u32 = 0xFF;

/// プロセスのシェルが名前を扱ったか。ITEMIDLIST を求める呼び出し (SHGetFolderLocation・SHGetSpecialFolderLocation)、SHGetFileInfo、
/// 文字列の項目を持つ SHChangeNotify の後は扱った後になる。道筋を返すだけの関数では変わらない (guest/shchange3.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Namespace {
    /// 扱った。
    #[save(1)]
    loaded: bool,
}

impl Namespace {
    /// 名前を扱った。
    pub const fn load(&mut self) {
        self.loaded = true;
    }
}

/// SHChangeNotify の借りる状態。
pub struct Notifier<'a> {
    /// シェルが名前を扱ったかの記録。
    pub namespace: &'a mut Namespace,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 渡し方の番号が指す、項目の番地の中身。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    /// ITEMIDLIST (SHCNF_IDLIST)。
    List,
    /// 0 で終わるバイトの文字列 (SHCNF_PATHA・SHCNF_PRINTERA と 4)。
    Narrow,
    /// 0 で終わる UTF-16 の文字列 (SHCNF_PATHW・SHCNF_PRINTERW と 7)。
    Wide,
    /// 値そのもの (SHCNF_DWORD)。読まない。
    Value,
    /// 知らない番号 (8 以上)。
    Unknown,
}

/// 渡し方の番号 `flags` の指すもの。
const fn kind(flags: u32) -> Item {
    match flags & TYPE {
        0 => Item::List,
        1 | 2 | 4 => Item::Narrow,
        3 => Item::Value,
        5..=7 => Item::Wide,
        _ => Item::Unknown,
    }
}

/// 項目 `at` を終わりまで読む。ITEMIDLIST は項目の長さだけを読んで次へ進む。
fn read(guest: &mut Guest<'_>, item: Item, at: Va) -> Result<(), Halt> {
    match item {
        Item::List => {
            let mut next = at.get();
            loop {
                let length = u16::from_le_bytes(guest.read(Va::new(next))?);
                if length == 0 {
                    return Ok(());
                }
                next = next.wrapping_add(u32::from(length));
            }
        }
        Item::Narrow => guest.c_string(at, usize::MAX).map(drop),
        Item::Wide => guest.wide_string(at, usize::MAX).map(drop),
        Item::Value | Item::Unknown => Ok(()),
    }
}

/// SHChangeNotify(event, flags, first, second)。知らせの種類 `event` によらない。
///
/// # 契約
/// - 後: 知っている渡し方なら、NULL でない項目を順に終わりまで読む (SHCNF_DWORD は読まない) @test(items_are_read_to_their_end)
/// - 後: NULL でない文字列の項目があれば、シェルは名前を扱った後になる @test(the_error_follows_the_names)
/// - 後: 名前を扱う前の最後のエラーは ERROR_MOD_NOT_FOUND、後は 0。後で知らない渡し方に NULL でない項目を渡すと変えない @test(the_error_follows_the_names)
///
/// # Errors
/// 項目が読めなければ [`Halt::Fault`]。
pub fn sh_change_notify(state: Notifier<'_>, (_, flags, first, second): (Number, Flags, Va, Va)) -> Result<Answer, Halt> {
    let Notifier { namespace, mut guest } = state;
    let item = kind(flags.0);
    let items: Vec<Va> = [first, second].into_iter().filter(|at| at.get() != 0).collect();
    for &at in &items {
        read(&mut guest, item, at)?;
    }
    if !items.is_empty() && matches!(item, Item::Narrow | Item::Wide) {
        namespace.load();
    }
    Ok(if !namespace.loaded {
        Answer::fail(WinError::code::<0x7E>(), 0)
    } else if !items.is_empty() && item == Item::Unknown {
        Answer::new(0)
    } else {
        Answer::fail(WinError::code::<0>(), 0)
    })
}
