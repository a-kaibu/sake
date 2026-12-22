//! 通常のゲストクラスの登録と W の照会。A と W は同じ名前とアトムの表を使う。
//! 手続きは登録した文字種でだけ返す。文字種をまたぐ手続きや CREATESTRUCT は作らない。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::abi::{self, Guest};
use super::api::{NAME_LIMIT, SYSTEM_CLASSES, name};
use super::usage::Usage;
use super::{Class, User};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::error::WinError;

/// クラスを登録した手続きの文字種。呼び出す側の API の文字種とは限らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassEncoding {
    /// WNDCLASSA。
    Ansi,
    /// WNDCLASSEXW。
    Wide,
}

/// クラスの名前を比べるための形 (ASCII の大文字)。
///
/// # 契約
/// - 後: ASCII の大文字にした名前 (冪等) @test(class_names_compare_in_ascii_upper_case)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
pub fn class_key(name: &[u8]) -> Vec<u8> {
    name.to_ascii_uppercase()
}
use crate::win::{Reply, access_violation};

/// CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC・CS_SAVEBITS・CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW。二つのバイトの境に揃える
/// 様式は、Windows 実機 (guest/bytealign.golden) でポップアップと題名の欄のあるウィンドウの長方形を変えない。CS_SAVEBITS は、
/// Windows 実機 (guest/savebits.golden) で作る間と壊す間のメッセージと長方形を変えない。
const CS_KNOWN: u32 = 0x0001 | 0x0002 | 0x0008 | super::paint::CS_OWNDC | CS_SAVEBITS | CS_BYTEALIGNCLIENT | CS_BYTEALIGNWINDOW;
/// CS_SAVEBITS。
const CS_SAVEBITS: u32 = 0x0800;
/// CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW。
const CS_BYTEALIGNCLIENT: u32 = 0x1000;
const CS_BYTEALIGNWINDOW: u32 = 0x2000;
/// WNDCLASSA の大きさ。
const WNDCLASSA_LEN: usize = 40;
/// i386 の WNDCLASSEXW の大きさ。
const WNDCLASSEXW_LEN: u32 = 48;
/// i386 の WNDCLASSEXA の大きさ (WNDCLASSEXW と同じ)。
const WNDCLASSEX_LEN: u32 = WNDCLASSEXW_LEN;
/// ウィンドウごとの追加のバイト数の上限。
const EXTRA_LIMIT: u32 = 1024;

/// # 契約
/// - 拒む: [`register_ansi`] と同じ。読めなければ access violation
/// - 後: [`register_ansi`] と同じ @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests bytealign::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WNDCLASSA と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn register_class_a(ctx: &mut Ctx<'_, '_, User>, (wc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassA";
    let fields = match ctx.read_or_raise::<[u32; WNDCLASSA_LEN / 4]>(Va::new(wc))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    register_ansi(ctx, API, fields, 0)
}

/// # 契約
/// - 拒む: [`register_ansi`] と同じ。読めなければ access violation
/// - 後: cbSize が 48 でなければ (guest/classexa.golden の reg.44・reg.0・reg.52) ERROR_INVALID_PARAMETER で 0。48 なら WNDCLASSEXA の WNDCLASSA の欄と小さいアイコンで [`register_ansi`] と同じ @test(sake::guests classexa::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WNDCLASSEXA と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn register_class_ex_a(ctx: &mut Ctx<'_, '_, User>, (wc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassExA";
    let fields = match read_class_ex(ctx, wc)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let Some((ansi, small)) = ansi_fields_of_ex(fields) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    register_ansi(ctx, API, ansi, small)
}

/// WNDCLASSEXA・WNDCLASSEXW の 12 語を読む。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事
/// - 後: `wc` からの 12 語 @test(sake::guests classexa::the_default_host_matches_windows) @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<[u32; 12], Reply>, End>)]
fn read_class_ex(ctx: &mut Ctx<'_, '_, User>, wc: u32) -> Result<Result<[u32; 12], Reply>, End> {
    let at = ctx.at();
    Ok(abi::read_value::<[u32; 12]>(ctx.core().process, ctx.env(), Va::new(wc)).or_fault()?.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// WNDCLASSEXA の 12 語を、WNDCLASSA の 10 語と小さいアイコンに分ける。
///
/// # 契約
/// - 拒む: cbSize が 48 でなければ `None`
/// - 後: cbSize と hIconSm を除いた欄を WNDCLASSA の順に並べたものと hIconSm @test(sake::guests classexa::the_default_host_matches_windows) @kani(user_ansi_class_ex_words)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 12]) -> Option<([u32; 10], u32)>)]
const fn ansi_fields_of_ex(fields: [u32; 12]) -> Option<([u32; 10], u32)> {
    let [WNDCLASSEX_LEN, style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name, small] = fields else {
        return None;
    };
    Some(([style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name], small))
}

/// # 契約
/// - 拒む: CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC・CS_SAVEBITS・CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW 以外の様式、クラスの追加のバイト、1024 バイトを超えるウィンドウの追加のバイト、[`super::rescursor::menu_name`] の拒むメニューの名前、[`icon::registrable`] の拒むアイコン、アトムで指定した名前、256 バイトを超える名前なら `End`。アトムが尽きれば `Limit`。読めなければ access violation
/// - 後: 空の名前なら ERROR_INVALID_NAME で 0 (Windows 実機 guest/ownedpop.golden)。アイコンでない hIcon は ERROR_INVALID_PARAMETER で 0 @test(sake::guests iconclass::the_default_host_matches_windows)。同じモジュールに同じ名前 (大文字と小文字を区別しない) があれば ERROR_CLASS_ALREADY_EXISTS で 0。他は新しいアトムでクラスを登録してアトムを返す (バイトの境に揃える様式はウィンドウの長方形を、CS_SAVEBITS は作る間と壊す間のメッセージも変えない。メニューの名前は資源の名前か ASCII でない名前のバイトとして覚える) @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests bytealign::the_default_host_matches_windows) @test(sake::guests savebits::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メニューの名前・名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
/// - 順序: メニューの名前と名前を確かめてからアトムを取り、クラスを登録する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, [u32; 10], u32) -> Result<Reply, End>)]
fn register_ansi(ctx: &mut Ctx<'_, '_, User>, api: &'static str, fields: [u32; 10], small: u32) -> Result<Reply, End> {
    let [style, proc_addr, class_extra, window_extra, instance, big, cursor, background, menu_name, class_name] = fields;
    if style & !CS_KNOWN != 0 {
        return Err(unsupported(api, User32Case::OtherClassStyle));
    }
    if class_extra != 0 {
        return Err(unsupported(api, User32Case::ClassExtraBytes));
    }
    if window_extra > EXTRA_LIMIT {
        return Err(unsupported(api, User32Case::WindowExtraOver1024));
    }
    let menu_name = if menu_name == 0 {
        None
    } else {
        let at = ctx.at();
        match super::rescursor::menu_name(ctx.process(), ctx.env(), at, api, menu_name)? {
            Ok(name) => Some(name),
            Err(reply) => return Ok(reply),
        }
    };
    let text = match name(ctx, api, class_name)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(api, User32Case::ClassNameByAtom)),
        Err(reply) => return Ok(reply),
    };
    if text.is_empty() {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    if !icon::registrable(ctx.dll(), big, small).map_err(|case| unsupported(api, case))? {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let class = Class {
        encoding: ClassEncoding::Ansi, key: class_key(&text), name: text.clone(), atom: 0, instance, proc_addr, style, window_extra,
        icons: icon::ClassIcons::registered(big, small), background, cursor, menu_name, windows: Usage::default(),
    };
    register(ctx, api, class)
}

/// 受け付ける WNDCLASSEXW の欄。short は 48 バイトの領域で cbSize だけが 44。
#[derive(Debug, PartialEq, Eq)]
struct WideInput {
    short: bool,
    instance: u32,
    proc_addr: u32,
    name: u32,
}

/// # 契約
/// - 前: proc_image は手続きが属する配置済み PE の基底。exe は実行ファイルの基底
/// - 拒む: 実行ファイルに属さない手続き・所有者、名前のアトム、測っていない欄なら None
/// - 後: 実測した 2 種のレイアウトだけを、渡された所有者・手続き・名前のまま返す @test(wide_registration_keeps_one_owner_procedure_and_encoding)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 12], u32, Option<u32>) -> Option<WideInput>)]
fn wide_input(fields: [u32; 12], exe: u32, proc_image: Option<u32>) -> Option<WideInput> {
    let [size @ (44 | WNDCLASSEXW_LEN), 0, proc_addr, 0, 0, instance, 0, 0, 0, 0, name, 0] = fields else {
        return None;
    };
    if exe == 0 || instance != exe || proc_addr == 0 || proc_image != Some(exe) || name >> 16 == 0 {
        return None;
    }
    Some(WideInput { short: size == 44, instance, proc_addr, name })
}

impl WideInput {
    /// # 契約
    /// - 前: key は wide_key で得た名前
    /// - 拒む: 44 なら ERROR_INVALID_PARAMETER
    /// - 後: 48 なら名前・所有者・手続きが一致する未登録の W クラス @test(wide_registration_keeps_one_owner_procedure_and_encoding)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, Vec<u8>) -> Result<Class, WinError>)]
    fn into_class(self, key: Vec<u8>) -> Result<Class, WinError> {
        if self.short {
            return Err(WinError::INVALID_PARAMETER);
        }
        Ok(Class {
            encoding: ClassEncoding::Wide, name: key.clone(), key, atom: 0, instance: self.instance, proc_addr: self.proc_addr,
            style: 0, window_extra: 0, icons: icon::ClassIcons::NONE, background: 0, cursor: 0, menu_name: None, windows: Usage::default(),
        })
    }
}

/// # 契約
/// - 前: アトムでない名前のポインタ
/// - 拒む: 空・非 ASCII・終端込み 256 語を超える名前、システムのクラス、kome の失敗なら End。読めなければアクセス違反
/// - 後: UTF-16 の ASCII 部分を A と同じ大文字のキーにする @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn wide_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    let text = match abi::read_wide(ctx.core().process, ctx.env(), Va::new(name), NAME_LIMIT).or_fault()? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, User32Case::ClassNameOver256Words)),
        Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    };
    let mut key = text.ascii().ok_or(unsupported(api, User32Case::NonAsciiClassName))?;
    key.make_ascii_uppercase();
    if key.is_empty() || SYSTEM_CLASSES.contains(&key.as_slice()) {
        return Err(unsupported(api, User32Case::EmptyNameOrSystemClass));
    }
    Ok(Ok(key))
}

/// # 契約
/// - 拒む: wide_input・wide_key の範囲外、登録したメッセージと同じ名前なら End。読めなければアクセス違反。アトムが尽きれば Limit
/// - 後: cbSize 44 は 0 と ERROR_INVALID_PARAMETER、同名の重複は 0 と ERROR_CLASS_ALREADY_EXISTS。成功は W のクラスを登録してアトムを返し、最後のエラーは変えない @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入力の読み取りか最後のエラーの書き込み。アトムや登録済みのクラスは変えない
/// - 順序: 12 語と名前を読み、短い宣言を除いてから登録する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn register_class_ex_w(ctx: &mut Ctx<'_, '_, User>, (wc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassExW";
    let fields = match read_class_ex(ctx, wc)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let [_, _, proc_addr, ..] = fields;
    let proc_image = ctx.core().guest_image_at(proc_addr).map(|(base, _, _)| base);
    let input = wide_input(fields, ctx.core().image_base, proc_image).ok_or(unsupported(API, User32Case::OtherWideClassForm))?;
    let key = match wide_key(ctx, API, input.name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let class = match input.into_class(key) {
        Ok(class) => class,
        Err(error) => return ctx.fail(error, 0),
    };
    register(ctx, API, class)
}

/// # 契約
/// - 前: class は同じ実行ファイルが登録した、通常の W のクラス。name は照会した名前のポインタ
/// - 後: i386 の WNDCLASSEXW の 12 語。元の W の手続きと所有者、照会した名前を返し、クラス追加・メニュー・小アイコンは 0 @test(sake::classexw measured_registration_rows_match_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Class, u32) -> [u32; 12])]
const fn wide_info(class: &Class, name: u32) -> [u32; 12] {
    [
        WNDCLASSEXW_LEN, class.style, class.proc_addr, 0, class.window_extra, class.instance,
        class.icons.big, class.cursor, class.background, 0, name, 0,
    ]
}

/// # 契約
/// - 拒む: 実行ファイルの通常の W のクラスを名前で見つけた場合以外、書けない WNDCLASSEXW と cbSize 48 以外は End
/// - 後: cbSize はそのまま、残りの WNDCLASSEXW を書きクラスのアトムを返す。最後のエラーとクラスの表は変えない @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
/// - 順序: 所有者・名前・文字種・出力先のサイズを確かめてからまとめて書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_class_info_ex_w(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoExW";
    if instance == 0 || instance != ctx.core().image_base || class_name >> 16 == 0 {
        return Err(unsupported(API, User32Case::OtherClassQuery));
    }
    let key = match wide_key(ctx, API, class_name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let atom = ctx.dll().find_class(&key, instance).ok_or(unsupported(API, User32Case::OtherClassForm))?;
    let class = ctx.dll().local.classes.get(&atom).filter(|class| class.encoding == ClassEncoding::Wide)
        .ok_or(unsupported(API, User32Case::OtherClassForm))?;
    let fields = wide_info(class, class_name);
    if !matches!(abi::read_value::<[u32; 1]>(ctx.core().process, ctx.env(), Va::new(wc)).or_fault()?, Ok([WNDCLASSEXW_LEN])) {
        return Err(unsupported(API, User32Case::UnreadableOrWrongCbSize));
    }
    let body = wc.checked_add(4).ok_or(unsupported(API, User32Case::UnwritableWndClassExW))?;
    let mut bytes = [0; core::mem::size_of::<[u32; 11]>()];
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (field, slot) in fields.into_iter().skip(1).zip(slots) {
        *slot = field.to_le_bytes();
    }
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(body), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableWndClassExW));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// # 契約
/// - 前: class は未登録。key は class_key の形
/// - 拒む: メッセージと同名なら End。アトムが尽きれば Limit
/// - 後: 同じモジュール・名前のクラスがあれば None。他は新しいアトムを付けて登録し、その番号を返す @test(wide_registration_keeps_one_owner_procedure_and_encoding)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut User, &str, Class) -> Result<Option<u16>, End>)]
fn install(user: &mut User, api: &'static str, mut class: Class) -> Result<Option<u16>, End> {
    if user.messages.contains_key(&class.key) {
        return Err(unsupported(api, User32Case::NameOfRegisteredMessage));
    }
    if user.find_class(&class.key, class.instance).is_some() {
        return Ok(None);
    }
    let atom = user.take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    class.atom = atom;
    user.local.classes.insert(atom, class);
    Ok(Some(atom))
}

/// # 契約
/// - 前: install の前提
/// - 拒む: install の拒否か最後のエラーを書けないときは End
/// - 後: 新規ならアトムを返す。重複なら 0 と ERROR_CLASS_ALREADY_EXISTS @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。クラスの表は変えない
fn register(ctx: &mut Ctx<'_, '_, User>, api: &'static str, class: Class) -> Result<Reply, End> {
    match install(ctx.dll_mut(), api, class)? {
        Some(atom) => Ok(Reply::Return(u32::from(atom))),
        None => ctx.fail(WinError::CLASS_ALREADY_EXISTS, 0),
    }
}

/// # 契約
/// - 拒む: W で登録した手続きなら End。A からの検索の成功だけでは A 用の手続きは分からない
/// - 後: A のクラスだけを通す @test(sake::classexw unsupported_crossings_stop_by_name_and_atom)
pub(super) fn require_ansi(api: &'static str, encoding: ClassEncoding) -> Result<(), End> {
    match encoding {
        ClassEncoding::Ansi => Ok(()),
        ClassEncoding::Wide => Err(unsupported(api, User32Case::WideClass)),
    }
}

pub(in crate::win) mod icon;

impl User {
    /// 名前とモジュールでクラスを探す。
    ///
    /// # 契約
    /// - 拒む: その名前とモジュールのクラスが無ければ `None`
    /// - 後: そのクラスのアトム @test(the_gui_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &[u8], u32) -> Option<u16>)]
    pub fn find_class(&self, key: &[u8], instance: u32) -> Option<u16> {
        self.local.classes.values().find(|class| class.key == key && class.instance == instance).map(|class| class.atom)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_registration_keeps_one_owner_procedure_and_encoding() {
        let mut user = User::new(crate::run::Screen::Xga);
        let owner = 0x0040_0000;
        let proc = 0x0040_1040;
        let fields = [48, 0, proc, 0, 0, owner, 0, 0, 0, 0, 0x0040_3020, 0];
        let input = wide_input(fields, owner, Some(owner)).unwrap();
        let key = class_key(b"SakeObserveWideClass");
        let class = input.into_class(key.clone()).unwrap();
        let atom = install(&mut user, "RegisterClassExW", class).unwrap().unwrap();
        assert_eq!(user.find_class(&class_key(b"sakeobservewideclass"), owner), Some(atom));
        assert_eq!(user.find_class(&key, 0x0050_0000), None);
        let expected = Class {
            encoding: ClassEncoding::Wide, key: key.clone(), name: key.clone(), atom, instance: owner, proc_addr: proc,
            style: 0, window_extra: 0, icons: icon::ClassIcons::NONE, background: 0, cursor: 0, menu_name: None, windows: Usage::default(),
        };
        for (api, encoding) in [("RegisterClassExW", ClassEncoding::Wide), ("RegisterClassA", ClassEncoding::Ansi)] {
            let duplicate = Class { encoding, atom: 0, proc_addr: 0x0040_1080, ..expected.clone() };
            assert_eq!(install(&mut user, api, duplicate), Ok(None));
        }
        let mut short = fields;
        short[0] = 44;
        assert_eq!(wide_input(short, owner, Some(owner)).unwrap().into_class(key), Err(WinError::code::<87>()));
        assert_eq!(user.local.classes.len(), 1);
        assert_eq!(user.local.classes.get(&atom), Some(&expected));
        assert_eq!(user.take_atom(), atom.checked_add(1));
        assert!(user.windows.is_empty() && user.creating.is_empty());
        assert_eq!(user.local.metrics, super::super::frame::MetricsOnce::default());
    }

    #[test]
    fn wide_layout_keeps_the_measured_boundary() {
        let owner = 0x0040_0000;
        let fields = [48, 0, 0x0040_1040, 0, 0, owner, 0, 0, 0, 0, 0x0040_3020, 0];
        for slot in [0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
            let mut altered = fields;
            altered[slot] = 1;
            assert_eq!(wide_input(altered, owner, Some(owner)), None);
        }
        assert_eq!(wide_input(fields, owner, None), None);
        assert_eq!(wide_input(fields, owner, Some(0x0050_0000)), None);
        let mut metrics = super::super::frame::MetricsOnce::default();
        metrics.saw(crate::win::api::FirstUse::UNMEASURED);
        assert!(metrics.first("CreateWindowExA").is_err());
    }
}
