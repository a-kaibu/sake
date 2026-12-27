//! ウィンドウのプロパティ (user32 の `SetPropA`・`SetPropW`・`GetPropA`・`GetPropW`・`RemovePropA`・`RemovePropW` と、列挙の
//! `EnumPropsA`・`EnumPropsW`・`EnumPropsExA`・`EnumPropsExW`)。
//!
//! Windows 実機 (guest/atoms.golden・guest/propwide.golden) で測った規則。A 版と W 版は、名前の文字の形のほかは同じ:
//! - プロパティはグローバルのアトム (kernel32 の表) で区別する。名前で付けると名前のアトムを足し (呼ぶたびに参照の数が増える)、外すときは、名前で
//!   指したか、名前で付けたプロパティなら一つ減らす (在ったときだけ)。名前で付けたプロパティのあるウィンドウを壊すと、プロパティごとに
//!   一つ減らす。アトム (MAKEINTATOM。表に無い番号でもよい) で付けても参照の数は変えない。"#4660" の形の名前は、その数のアトムと同じ。
//! - 名前は大文字と小文字を区別しない。データの無いプロパティは 0 で、0 のデータと区別できない。どちらも最後のエラーを変えない。
//! - 表に無い名前を読むと ERROR_FILE_NOT_FOUND、空の名前は ERROR_INVALID_NAME、255 文字を超える名前と "#0" の形は ERROR_INVALID_PARAMETER で 0。
//! - NULL の名前は、付けると ERROR_INVALID_PARAMETER で 0、読むか外すと最後のエラーを変えずに 0。
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 (アトムは足さない)。
//! - 外したプロパティの所には、並びの最後のプロパティが入る (列挙の順に現れる)。
//! - 列挙は、始めの並びを写してから順に呼び返す。呼び返しが外したプロパティも、名前のアトムが残っていれば渡す。名前のアトムが消えていれば
//!   (初めから表に無い番号でも) 最後のエラーを ERROR_INVALID_HANDLE にして飛ばす。整数のアトムは番号のまま渡す。
//! - 列挙は、呼び返しが 0 を返せばそこで止まる。答えは最後の呼び返しの答えで、一度も呼ばなければ -1。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, TRUE, unsupported};
use sake::win::args::Param;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle as KernelHandle;
use sake_kernel32::atoms::read_atom_name;
use sake_kernel32_core::atoms::{Atoms, FIRST_STRING_ATOM, Named};
use sake::win::kernel32::codepage;
use sake_kernel32::folders::Chars;
use sake::win::Reply;
use sake_save::Save;

use super::api::window_or_fail;
use super::{Encoding, Hwnd};
use crate::User;
use crate::cases::User32Case;
use crate::then::UserThen;

#[cfg(kani)]
mod proofs;

/// プロパティの関数。
pub static APIS: [Api; 10] = [
    row!(User32, "SetPropA", set_prop_a),
    row!(User32, "SetPropW", portable set_prop_w),
    row!(User32, "GetPropA", get_prop_a),
    row!(User32, "GetPropW", portable get_prop_w),
    row!(User32, "RemovePropA", remove_prop_a),
    row!(User32, "RemovePropW", portable remove_prop_w),
    row!(User32, "EnumPropsA", enum_props_a),
    row!(User32, "EnumPropsW", enum_props_w),
    row!(User32, "EnumPropsExA", enum_props_ex_a),
    row!(User32, "EnumPropsExW", enum_props_ex_w),
];

/// 列挙が一度も呼び返さなかったときの答え (-1)。
const NONE_CALLED: u32 = u32::MAX;

/// ウィンドウの一つのプロパティ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Prop {
    /// 区別するアトム。
    #[save(1)]
    pub atom: u16,
    /// データ。
    #[save(2)]
    pub data: u32,
    /// 名前で付けたことがある (壊すときにグローバルのアトムの参照の数を一つ減らす)。
    #[save(3)]
    pub named: bool,
}

/// プロパティの名前の引数の読み方。
enum Key {
    /// NULL。
    Null,
    /// 番号 (MAKEINTATOM か "#10 進")。
    Atom(u16),
    /// 名前。
    Text(Vec<u16>),
    /// アトムにならない名前。最後のエラー。
    Wrong(WinError),
}

/// 名前の引数 `name` を `encoding` の文字の形で読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の `Err(reply)`。コードページに無い字の名前なら `api` の `Unsupported`
/// - 後: モジュールの説明の読み方 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, Va) -> Result<Result<Key, Reply>, End>)]
fn key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, name: Va) -> Result<Result<Key, Reply>, End> {
    match u16::try_from(name.get()) {
        Ok(0) => return Ok(Ok(Key::Null)),
        Ok(atom) => return Ok(Ok(Key::Atom(atom))),
        Err(_) => {}
    }
    let at = ctx.at();
    let code_page = ctx.core().code_page;
    let chars = match encoding {
        Encoding::Ansi => Chars::Ansi,
        Encoding::Wide => Chars::Wide,
    };
    let named = match read_atom_name(ctx.process(), ctx.env(), api, name.get(), (chars, code_page))? {
        Ok(named) => named,
        Err(fault) => return Ok(Err(Reply::Raise(sake::win::access_violation(at.eip, fault)))),
    };
    Ok(Ok(match named {
        Named::Null => Key::Null,
        Named::Integer(atom) => Key::Atom(atom),
        Named::Text(text) => Key::Text(text),
        Named::Empty => Key::Wrong(WinError::INVALID_NAME),
        Named::Reserved | Named::ReservedText | Named::Long => Key::Wrong(WinError::INVALID_PARAMETER),
    }))
}

/// `props` のアトム `atom` のプロパティを外す。空いた所には最後のプロパティが入る。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 外したプロパティ。残りは、外した所に最後のものが入り、他は動かない @kani(user_prop_taken) @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Prop>, u16) -> Option<Prop>)]
fn taken(props: &mut Vec<Prop>, atom: u16) -> Option<Prop> {
    let index = props.iter().position(|prop| prop.atom == atom)?;
    Some(props.swap_remove(index))
}

/// ウィンドウ `hwnd` の、名前 `name` のプロパティのデータ。
///
/// # 契約
/// - 後: ウィンドウかプロパティが無ければ `None` @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn named(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, name: &str) -> Option<u32> {
    let atom = super::needs::find_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>())?;
    ctx.dll().windows.get(&hwnd)?.props.iter().find(|prop| prop.atom == atom).map(|prop| prop.data)
}

/// ウィンドウ `hwnd` に、名前 `name` のプロパティ `data` を足す。
///
/// # 契約
/// - 拒む: アトムの番号が尽きれば `End`、ウィンドウが無ければ内部の不変条件の違反
/// - 後: グローバルのアトムを足し、そのアトムのプロパティを置く @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn attach(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, name: &str, data: u32) -> Result<(), End> {
    let atom = super::needs::add_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>()).ok_or(unsupported("RegisterDragDrop", User32Case::AtomsExhausted))?;
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported("RegisterDragDrop", User32Case::MissingWindow))?;
    window.props.push(Prop { atom, data, named: true });
    Ok(())
}

/// ウィンドウ `hwnd` の、名前 `name` のプロパティを外してデータを返し、グローバルのアトムの参照を一つ減らす。
///
/// # 契約
/// - 後: ウィンドウかプロパティが無ければ `None` @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn detach(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, name: &str) -> Option<u32> {
    let atom = super::needs::find_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>())?;
    let window = ctx.dll_mut().windows.get_mut(hwnd)?;
    let removed = taken(&mut window.props, atom)?;
    super::needs::delete_atom(ctx, atom);
    Some(removed.data)
}

/// SetPropA と SetPropW の共通。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前、アトムの番号が尽きれば `End`
/// - 後: 名前ならグローバルのアトムを足し、そのアトムのプロパティのデータを置き換えるか足して TRUE (最後のエラーは変えない)。無いウィンドウ、NULL、誤った名前はモジュールの説明のエラーで 0 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Va, KernelHandle)) -> Result<Reply, End>)]
fn set_prop(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, name, data): (Hwnd, Va, KernelHandle)) -> Result<Reply, End> {
    let api = encoding.pick("SetPropA", "SetPropW");
    if let Err(reply) = window_or_fail(ctx, hwnd.0, 0)? {
        return Ok(reply);
    }
    let (atom, named) = match key(ctx, api, encoding, name)? {
        Ok(Key::Atom(atom)) => (atom, false),
        Ok(Key::Text(text)) => (super::needs::add_atom(ctx, &text).ok_or(unsupported(api, User32Case::AtomsExhausted))?, true),
        Ok(Key::Null) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Ok(Key::Wrong(error)) => return ctx.fail(error, 0),
        Err(reply) => return Ok(reply),
    };
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    match window.props.iter_mut().find(|prop| prop.atom == atom) {
        Some(prop) => {
            prop.data = data.0;
            prop.named |= named;
        }
        None => window.props.push(Prop { atom, data: data.0, named }),
    }
    Ok(Reply::Return(TRUE))
}

/// GetPropA と GetPropW の共通。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前なら `End`
/// - 後: そのアトムのプロパティのデータ (無ければ 0。最後のエラーは変えない)。無いウィンドウ、表に無い名前、誤った名前はモジュールの説明のエラーで 0。コンボボックスの開く一覧はプロパティの無いウィンドウ @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_prop(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, name): (Hwnd, Va)) -> Result<Reply, End> {
    // コンボボックスの開く一覧は本当のウィンドウで、ゲストの付けたプロパティを持たない。
    let props = if super::inherited::is_list(ctx.dll(), hwnd) { Vec::new() } else {
        match window_or_fail(ctx, hwnd.0, 0)? {
            Ok(window) => window.props.clone(),
            Err(reply) => return Ok(reply),
        }
    };
    let atom = match found(ctx, encoding.pick("GetPropA", "GetPropW"), encoding, name)? {
        Ok((atom, _)) => atom,
        Err(reply) => return Ok(reply),
    };
    let data = props.iter().find(|prop| prop.atom == atom).map(|prop| prop.data).absent(Absent::NotFound, 0);
    Ok(Reply::Return(data))
}

/// 読むか外すプロパティのアトムと、名前で指したか。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前なら `End`。NULL、表に無い名前、誤った名前は、モジュールの説明のエラーで 0 の `Err(reply)`
/// - 後: 番号はそのアトムと偽、表に在る名前はそのアトムと真 @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, Va) -> Result<Result<(u16, bool), Reply>, End>)]
fn found(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, name: Va) -> Result<Result<(u16, bool), Reply>, End> {
    let error = match key(ctx, api, encoding, name)? {
        Ok(Key::Atom(atom)) => return Ok(Ok((atom, false))),
        Ok(Key::Text(text)) => match super::needs::find_atom(ctx, &text) {
            Some(atom) => return Ok(Ok((atom, true))),
            None => WinError::FILE_NOT_FOUND,
        },
        Ok(Key::Null) => return Ok(Err(Reply::Return(0))),
        Ok(Key::Wrong(error)) => error,
        Err(reply) => return Ok(Err(reply)),
    };
    ctx.fail(error, 0).map(Err)
}

/// RemovePropA と RemovePropW の共通。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前なら `End`
/// - 後: そのアトムのプロパティを外してデータを返す (無ければ 0。最後のエラーは変えない)。名前で指したか、名前で付けたプロパティなら、グローバルのアトムの参照の数を一つ減らす。無いウィンドウ、表に無い名前、誤った名前はモジュールの説明のエラーで 0 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Va)) -> Result<Reply, End>)]
fn remove_prop(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, name): (Hwnd, Va)) -> Result<Reply, End> {
    let api = encoding.pick("RemovePropA", "RemovePropW");
    if let Err(reply) = window_or_fail(ctx, hwnd.0, 0)? {
        return Ok(reply);
    }
    let (atom, by_name) = match found(ctx, api, encoding, name)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    let Some(removed) = taken(&mut window.props, atom) else {
        return Ok(Reply::Return(0));
    };
    if by_name || removed.named {
        super::needs::delete_atom(ctx, atom);
    }
    Ok(Reply::Return(removed.data))
}

/// 壊したウィンドウのプロパティのうち、名前で付けたものの分だけグローバルのアトムの参照の数を減らす。
///
/// # 契約
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
#[flux_rs::spec(fn(&mut Atoms, &[Prop]))]
pub(crate) fn release_props(atoms: &mut Atoms, props: &[Prop]) {
    for prop in props {
        if prop.named {
            atoms.delete(prop.atom);
        }
    }
}

/// 途中の列挙。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct PropWalk {
    /// 呼び返しに渡すウィンドウ。
    #[save(1)]
    hwnd: Hwnd,
    /// 呼び返し。
    #[save(2)]
    proc_addr: u32,
    /// 名前の文字の形。
    #[save(3)]
    encoding: Encoding,
    /// 呼び返しの四つ目の引数 (`EnumPropsEx*` だけ)。
    #[save(4)]
    data: Option<u32>,
    /// まだ渡していないプロパティ (次に渡すものが最後)。
    #[save(5)]
    rest: Vec<Prop>,
}

impl PropWalk {
    /// 残りの次のプロパティを呼び返しへ渡す。残りが無ければ `answer`。
    ///
    /// # 契約
    /// - 拒む: A 版で、名前にコードページで測っていない文字があれば `Unsupported`
    /// - 後: 整数のアトムは番号、名前のアトムは名前をスタックに置いて、データと共に渡す。名前のアトムが消えていれば ERROR_INVALID_HANDLE にして飛ばす @test(sake::guests propwide::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<User>, u32) -> Result<Reply, End>)]
    fn next(mut self, ctx: &mut Ctx<'_, '_, User>, answer: u32) -> Result<Reply, End> {
        while let Some(prop) = self.rest.pop() {
            let name = if prop.atom < FIRST_STRING_ATOM {
                Arg::Value(u32::from(prop.atom))
            } else {
                let Some(units) = super::needs::atom_name(ctx, prop.atom) else {
                    ctx.set_last_error(WinError::INVALID_HANDLE)?;
                    continue;
                };
                Arg::Block(self.spelled(ctx, &units)?)
            };
            let mut args = vec![Arg::Value(self.hwnd.0), name, Arg::Value(prop.data)];
            args.extend(self.data.map(Arg::Value));
            return Ok(Reply::Call(Callback { target: self.proc_addr, args, then: UserThen::Props(self).then() }));
        }
        Ok(Reply::Return(answer))
    }

    /// 名前 `units` の、呼び返しへ渡す 0 終わりのバイト。
    ///
    /// # 契約
    /// - 拒む: A 版で、コードページで測っていない文字があれば `Unsupported`
    /// - 後: A 版は既定のコードページ (無い文字は `?`)、W 版は UTF-16 のバイト @test(sake::guests propwide::the_default_host_matches_windows)
    fn spelled(&self, ctx: &Ctx<'_, '_, User>, units: &[u16]) -> Result<Vec<u8>, End> {
        let mut bytes = match self.encoding {
            Encoding::Ansi => codepage::ansi(units, ctx.core().code_page).ok_or(unsupported(self.api(), User32Case::PropNameOutsideCodePage))?,
            Encoding::Wide => sake::guest::le_bytes(units),
        };
        bytes.extend(self.encoding.terminator());
        Ok(bytes)
    }

    /// 列挙を始めた関数の名前。
    const fn api(&self) -> &'static str {
        match self.data {
            None => self.encoding.pick("EnumPropsA", "EnumPropsW"),
            Some(_) => self.encoding.pick("EnumPropsExA", "EnumPropsExW"),
        }
    }
}

/// 列挙の呼び返しが `result` を返した後。
///
/// # 契約
/// - 拒む: [`PropWalk::next`] の拒むもの
/// - 後: 0 なら止めて 0、他は次のプロパティへ。次が無ければその答え @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`PropWalk::next`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, PropWalk, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, walk: PropWalk, result: u32) -> Result<Reply, End> {
    if result == 0 { Ok(Reply::Return(0)) } else { walk.next(ctx, result) }
}

/// 列挙の四つの関数の共通。`data` は `EnumPropsEx*` の呼び返しへ渡す値。
///
/// # 契約
/// - 拒む: [`PropWalk::next`] の拒むもの
/// - 後: 今の並びの順に呼び返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で -1、渡すものが無ければ -1 @test(sake::guests propwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Va), Option<Param>) -> Result<Reply, End>)]
fn enum_props(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, proc_addr): (Hwnd, Va), data: Option<Param>) -> Result<Reply, End> {
    let rest = match window_or_fail(ctx, hwnd.0, NONE_CALLED)? {
        Ok(window) => window.props.iter().rev().copied().collect(),
        Err(reply) => return Ok(reply),
    };
    PropWalk { hwnd, proc_addr: proc_addr.get(), encoding, data: data.map(|data| data.0), rest }.next(ctx, NONE_CALLED)
}

/// # 契約
/// - 拒む: [`set_prop`] の拒むもの
/// - 後: [`set_prop`] の A 版 @test(the_atoms_scenario_translated_matches_windows)
/// - 失敗: 変えうる ctx — [`set_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, KernelHandle)) -> Result<Reply, End>)]
fn set_prop_a(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va, KernelHandle)) -> Result<Reply, End> {
    set_prop(ctx, Encoding::Ansi, asked)
}

/// # 契約
/// - 拒む: [`set_prop`] の拒むもの
/// - 後: [`set_prop`] の W 版 @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, KernelHandle)) -> Result<Reply, End>)]
fn set_prop_w(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va, KernelHandle)) -> Result<Reply, End> {
    set_prop(ctx, Encoding::Wide, asked)
}

/// # 契約
/// - 拒む: [`get_prop`] の拒むもの
/// - 後: [`get_prop`] の A 版 @test(the_atoms_scenario_translated_matches_windows)
/// - 失敗: 変えうる ctx — [`get_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_prop_a(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    get_prop(ctx, Encoding::Ansi, asked)
}

/// # 契約
/// - 拒む: [`get_prop`] の拒むもの
/// - 後: [`get_prop`] の W 版 @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`get_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_prop_w(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    get_prop(ctx, Encoding::Wide, asked)
}

/// # 契約
/// - 拒む: [`remove_prop`] の拒むもの
/// - 後: [`remove_prop`] の A 版 @test(the_atoms_scenario_translated_matches_windows)
/// - 失敗: 変えうる ctx — [`remove_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn remove_prop_a(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    remove_prop(ctx, Encoding::Ansi, asked)
}

/// # 契約
/// - 拒む: [`remove_prop`] の拒むもの
/// - 後: [`remove_prop`] の W 版 @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`remove_prop`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn remove_prop_w(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    remove_prop(ctx, Encoding::Wide, asked)
}

/// # 契約
/// - 拒む: [`enum_props`] の拒むもの
/// - 後: [`enum_props`] の A 版 (呼び返しの引数は三つ) @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`enum_props`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn enum_props_a(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    enum_props(ctx, Encoding::Ansi, asked, None)
}

/// # 契約
/// - 拒む: [`enum_props`] の拒むもの
/// - 後: [`enum_props`] の W 版 (呼び返しの引数は三つ) @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`enum_props`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn enum_props_w(ctx: &mut Ctx<'_, '_, User>, asked: (Hwnd, Va)) -> Result<Reply, End> {
    enum_props(ctx, Encoding::Wide, asked, None)
}

/// # 契約
/// - 拒む: [`enum_props`] の拒むもの
/// - 後: [`enum_props`] の A 版 (呼び返しの四つ目の引数は `data`) @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`enum_props`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Param)) -> Result<Reply, End>)]
fn enum_props_ex_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, proc_addr, data): (Hwnd, Va, Param)) -> Result<Reply, End> {
    enum_props(ctx, Encoding::Ansi, (hwnd, proc_addr), Some(data))
}

/// # 契約
/// - 拒む: [`enum_props`] の拒むもの
/// - 後: [`enum_props`] の W 版 (呼び返しの四つ目の引数は `data`) @test(sake::guests propwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`enum_props`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Param)) -> Result<Reply, End>)]
fn enum_props_ex_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, proc_addr, data): (Hwnd, Va, Param)) -> Result<Reply, End> {
    enum_props(ctx, Encoding::Wide, (hwnd, proc_addr), Some(data))
}
