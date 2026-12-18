//! 通常のゲストクラスの登録と W の照会。A と W は同じ名前とアトムの表を使う。
//! 手続きは登録した文字種でだけ返す。文字種をまたぐ手続きや CREATESTRUCT は作らない。

use crate::win::abi::{self, Guest};
use super::api::{NAME_LIMIT, SYSTEM_CLASSES, name};
use super::{Class, ClassEncoding, User, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{At, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation};

/// CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC。
const CS_KNOWN: u32 = 0x0001 | 0x0002 | 0x0008 | super::paint::CS_OWNDC;
/// WNDCLASSA の大きさ。
const WNDCLASSA_LEN: usize = 40;
/// i386 の WNDCLASSEXW の大きさ。
const WNDCLASSEXW_LEN: u32 = 48;
/// ウィンドウごとの追加のバイト数の上限。
const EXTRA_LIMIT: u32 = 1024;

/// # 契約
/// - 前: なし
/// - 拒む: CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC 以外の様式、クラスの追加のバイト、1024 バイトを超えるウィンドウの追加のバイト、メニューの名前、アトムで指定した名前、256 バイトを超える名前なら `End`。アトムが尽きれば `Limit`。読めなければ access violation
/// - 後: 同じモジュールに同じ名前 (大文字と小文字を区別しない) があれば ERROR_CLASS_ALREADY_EXISTS で 0。他は新しいアトムでクラスを登録してアトムを返す @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: win, env
/// - 失敗: 変えうる env — WNDCLASSA と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
/// - 順序: 名前を確かめてからアトムを取り、クラスを登録する
pub(super) fn register_class_a(win: &mut Windows, env: &mut Env<'_>, at: At, [wc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RegisterClassA";
    let fields = match abi::read_value::<[u32; WNDCLASSA_LEN / 4]>(win.core.process, env, Va::new(wc)).or_fault()? {
        Ok(fields) => fields,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let [style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name] = fields;
    if style & !CS_KNOWN != 0 {
        return Err(unsupported(API, "CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC 以外の様式"));
    }
    if class_extra != 0 {
        return Err(unsupported(API, "クラスの追加のバイト"));
    }
    if window_extra > EXTRA_LIMIT {
        return Err(unsupported(API, "1024 バイトを超えるウィンドウの追加のバイト"));
    }
    if menu_name != 0 {
        return Err(unsupported(API, "メニューの名前"));
    }
    let text = match name(win, env, at, API, class_name)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(API, "アトムで指定したクラスの名前")),
        Err(reply) => return Ok(reply),
    };
    let class = Class {
        encoding: ClassEncoding::Ansi, key: class_key(&text), atom: 0, instance, proc_addr, style, window_extra,
        icon, icon_replaced: false, background, cursor, windows: 0,
    };
    register(win, env, at, API, class)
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
    fn into_class(self, key: Vec<u8>) -> Result<Class, WinError> {
        if self.short {
            return Err(WinError::INVALID_PARAMETER);
        }
        Ok(Class {
            encoding: ClassEncoding::Wide, key, atom: 0, instance: self.instance, proc_addr: self.proc_addr,
            style: 0, window_extra: 0, icon: 0, icon_replaced: false, background: 0, cursor: 0, windows: 0,
        })
    }
}

/// # 契約
/// - 前: アトムでない名前のポインタ
/// - 拒む: 空・非 ASCII・終端込み 256 語を超える名前、システムのクラス、kome の失敗なら End。読めなければアクセス違反
/// - 後: UTF-16 の ASCII 部分を A と同じ大文字のキーにする @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。クラスの表は変えない
fn wide_key(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut text = Vec::new();
    let mut addr = Va::new(name);
    while text.len() < NAME_LIMIT {
        let mut bytes = [0; 2];
        if let Err(fault) = abi::read_into(win.core.process, env, addr, &mut bytes).or_fault()? {
            return Ok(Err(Reply::Raise(access_violation(at.eip, fault))));
        }
        let unit = u16::from_le_bytes(bytes);
        if unit == 0 {
            if text.is_empty() || SYSTEM_CLASSES.contains(&text.as_slice()) {
                return Err(unsupported(api, "空の名前またはシステムのクラス"));
            }
            return Ok(Ok(text));
        }
        let Some(byte) = u8::try_from(unit).ok().filter(u8::is_ascii) else {
            return Err(unsupported(api, "ASCII でないクラスの名前"));
        };
        text.push(byte.to_ascii_uppercase());
        addr = addr.wrapping_add(2);
    }
    Err(unsupported(api, "終端込みで 256 語を超えるクラスの名前"))
}

/// # 契約
/// - 前: なし
/// - 拒む: wide_input・wide_key の範囲外、登録したメッセージと同じ名前なら End。読めなければアクセス違反。アトムが尽きれば Limit
/// - 後: cbSize 44 は 0 と ERROR_INVALID_PARAMETER、同名の重複は 0 と ERROR_CLASS_ALREADY_EXISTS。成功は W のクラスを登録してアトムを返し、最後のエラーは変えない @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: win, env
/// - 失敗: 変えうる env — 入力の読み取りか最後のエラーの書き込み。アトムや登録済みのクラスは変えない
/// - 順序: 12 語と名前を読み、短い宣言を除いてから登録する
pub(super) fn register_class_ex_w(win: &mut Windows, env: &mut Env<'_>, at: At, [wc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RegisterClassExW";
    let fields = match abi::read_value::<[u32; 12]>(win.core.process, env, Va::new(wc)).or_fault()? {
        Ok(fields) => fields,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let [_, _, proc_addr, ..] = fields;
    let proc_image = win.guest_image_at(proc_addr).map(|(base, _, _)| base);
    let input = wide_input(fields, win.core.image_base, proc_image).ok_or(unsupported(API, "実行ファイルの通常の WNDCLASSEXW 以外"))?;
    let key = match wide_key(win, env, at, API, input.name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let class = match input.into_class(key) {
        Ok(class) => class,
        Err(error) => return win.fail(env, at.thread, error, 0),
    };
    register(win, env, at, API, class)
}

/// # 契約
/// - 前: class は同じ実行ファイルが登録した、通常の W のクラス。name は照会した名前のポインタ
/// - 後: i386 の WNDCLASSEXW の 12 語。元の W の手続きと所有者、照会した名前を返し、クラス追加・メニュー・小アイコンは 0 @test(sake::classexw measured_registration_rows_match_windows)
const fn wide_info(class: &Class, name: u32) -> [u32; 12] {
    [
        WNDCLASSEXW_LEN, class.style, class.proc_addr, 0, class.window_extra, class.instance,
        class.icon, class.cursor, class.background, 0, name, 0,
    ]
}

/// # 契約
/// - 前: なし
/// - 拒む: 実行ファイルの通常の W のクラスを名前で見つけた場合以外、書けない WNDCLASSEXW と cbSize 48 以外は End
/// - 後: cbSize はそのまま、残りの WNDCLASSEXW を書きクラスのアトムを返す。最後のエラーとクラスの表は変えない @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
/// - 順序: 所有者・名前・文字種・出力先のサイズを確かめてからまとめて書く
pub(super) fn get_class_info_ex_w(win: &mut Windows, env: &mut Env<'_>, at: At, [instance, class_name, wc]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetClassInfoExW";
    if instance == 0 || instance != win.core.image_base || class_name >> 16 == 0 {
        return Err(unsupported(API, "実行ファイルの明示か文字列のクラス名でない照会"));
    }
    let key = match wide_key(win, env, at, API, class_name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let atom = win.user32.find_class(&key, instance).ok_or(unsupported(API, "登録済みの通常の W クラスでない照会"))?;
    let class = win.user32.classes.get(&atom).filter(|class| class.encoding == ClassEncoding::Wide)
        .ok_or(unsupported(API, "登録済みの通常の W クラスでない照会"))?;
    if !matches!(abi::read_value::<[u32; 1]>(win.core.process, env, Va::new(wc)).or_fault()?, Ok([WNDCLASSEXW_LEN])) {
        return Err(unsupported(API, "読めない cbSize または 48 でない cbSize"));
    }
    let body = wc.checked_add(4).ok_or(unsupported(API, "書けない WNDCLASSEXW"))?;
    let fields = wide_info(class, class_name);
    let mut bytes = [0; core::mem::size_of::<[u32; 11]>()];
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (field, slot) in fields.into_iter().skip(1).zip(slots) {
        *slot = field.to_le_bytes();
    }
    if abi::write_bytes(win.core.process, env, Va::new(body), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, "書けない WNDCLASSEXW"));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// # 契約
/// - 前: class は未登録。key は class_key の形
/// - 拒む: メッセージと同名なら End。アトムが尽きれば Limit
/// - 後: 同じモジュール・名前のクラスがあれば None。他は新しいアトムを付けて登録し、その番号を返す @test(wide_registration_keeps_one_owner_procedure_and_encoding)
/// - 変える: user
/// - 失敗: 何も変えない
fn install(user: &mut User, api: &'static str, mut class: Class) -> Result<Option<u16>, End> {
    if user.messages.contains_key(&class.key) {
        return Err(unsupported(api, "登録したメッセージと同じ名前"));
    }
    if user.find_class(&class.key, class.instance).is_some() {
        return Ok(None);
    }
    let atom = user.take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    class.atom = atom;
    user.classes.insert(atom, class);
    Ok(Some(atom))
}

/// # 契約
/// - 前: install の前提
/// - 拒む: install の拒否か最後のエラーを書けないときは End
/// - 後: 新規ならアトムを返す。重複なら 0 と ERROR_CLASS_ALREADY_EXISTS @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: win, env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる。クラスの表は変えない
fn register(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, class: Class) -> Result<Reply, End> {
    match install(&mut win.user32, api, class)? {
        Some(atom) => Ok(Reply::Return(u32::from(atom))),
        None => win.fail(env, at.thread, WinError::CLASS_ALREADY_EXISTS, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: W で登録した手続きなら End。A からの検索の成功だけでは A 用の手続きは分からない
/// - 後: A のクラスだけを通す @test(sake::classexw unsupported_crossings_stop_by_name_and_atom)
pub(super) fn require_ansi(api: &'static str, encoding: ClassEncoding) -> Result<(), End> {
    match encoding {
        ClassEncoding::Ansi => Ok(()),
        ClassEncoding::Wide => Err(unsupported(api, "W で登録したクラス")),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_registration_keeps_one_owner_procedure_and_encoding() {
        let mut user = User::default();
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
            encoding: ClassEncoding::Wide, key: key.clone(), atom, instance: owner, proc_addr: proc,
            style: 0, window_extra: 0, icon: 0, icon_replaced: false, background: 0, cursor: 0, windows: 0,
        };
        for (api, encoding) in [("RegisterClassExW", ClassEncoding::Wide), ("RegisterClassA", ClassEncoding::Ansi)] {
            let duplicate = Class { encoding, atom: 0, proc_addr: 0x0040_1080, ..expected.clone() };
            assert_eq!(install(&mut user, api, duplicate), Ok(None));
        }
        let mut short = fields;
        short[0] = 44;
        assert_eq!(wide_input(short, owner, Some(owner)).unwrap().into_class(key), Err(WinError(87)));
        assert_eq!(user.classes.len(), 1);
        assert_eq!(user.classes.get(&atom), Some(&expected));
        assert_eq!(user.take_atom(), atom.checked_add(1));
        assert!(user.windows.is_empty() && user.creating.is_empty());
        assert_eq!(user.metrics, super::super::frame::MetricsOnce::default());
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
