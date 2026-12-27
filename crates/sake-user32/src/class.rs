//! ゲストのクラスの登録と W の照会。A と W は同じ名前とアトムの表を使う。
//! 手続きは登録した文字種でだけ返す。文字種をまたぐ手続きや CREATESTRUCT は作らない。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::Hinstance;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use super::api::{NAME_LIMIT, SYSTEM_CLASSES, name};
use super::usage::Usage;
use super::{Class, Encoding, User};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::error::WinError;

/// クラスの名前を比べるための形 (ASCII の大文字)。渡した名前の領域をそのまま使い、写さない。元の綴りも要るなら、呼ぶ側が写しを渡す。
///
/// # 契約
/// - 後: ASCII の大文字にした名前 (冪等) @test(class_names_compare_in_ascii_upper_case)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn class_key(mut name: Vec<u8>) -> Vec<u8> {
    name.make_ascii_uppercase();
    name
}
use sake::win::{Reply, access_violation};

/// CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC・CS_CLASSDC・CS_SAVEBITS・CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW・CS_GLOBALCLASS。二つのバイトの境に
/// 揃える様式は、Windows 実機 (guest/bytealign.golden) でポップアップと題名の欄のあるウィンドウの長方形を変えない。CS_SAVEBITS は、
/// Windows 実機 (guest/savebits.golden) で作る間と壊す間のメッセージと長方形を変えない。
const CS_KNOWN: u32 = STYLES_WITHOUT_DC | super::paint::CS_OWNDC | super::paint::CS_CLASSDC | CS_GLOBALCLASS;
/// CS_GLOBALCLASS。どのモジュールからも引けるクラス (guest/globalclass.golden)。登録した後に SetClassLong で替える値は測っていない。
const CS_GLOBALCLASS: u32 = 0x4000;
/// [`CS_KNOWN`] から DC の持ち方を決める CS_OWNDC・CS_CLASSDC を除いた様式。登録した後も SetClassLong で替えられる (guest/classlong.golden)。
pub(super) const STYLES_WITHOUT_DC: u32 = 0x0001 | 0x0002 | 0x0008 | CS_SAVEBITS | CS_BYTEALIGNCLIENT | CS_BYTEALIGNWINDOW;
/// CS_SAVEBITS。
const CS_SAVEBITS: u32 = 0x0800;
/// CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW。
const CS_BYTEALIGNCLIENT: u32 = 0x1000;
const CS_BYTEALIGNWINDOW: u32 = 0x2000;
/// WNDCLASSA の大きさ。
/// WNDCLASSA・WNDCLASSW の語の数。
const WNDCLASSA_WORDS: usize = 10;
/// i386 の WNDCLASSEXA・WNDCLASSEXW の大きさ。
const WNDCLASSEX_LEN: u32 = 48;
/// ERROR_INVALID_PARAMETER になると測った、hIconSm の無い WNDCLASSEXW の大きさ。
const WNDCLASSEX_SHORT: u32 = 44;
/// ウィンドウごとの追加のバイト数の上限。
pub(super) const EXTRA_LIMIT: u32 = 1024;
/// 登録を測ったクラスの追加のバイト数の上限 (guest/classlong.golden の limit)。
const CLASS_EXTRA_LIMIT: u32 = 0x1_0000;

/// # 契約
/// - 拒む: [`register_class`] と同じ。読めなければ access violation
/// - 後: [`register_class`] と同じ @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests bytealign::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WNDCLASSA と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
pub(super) fn register_class_a(ctx: &mut Ctx<'_, '_, User>, (wc,): (Va,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassA";
    let fields = match ctx.read_or_raise::<[u32; WNDCLASSA_WORDS]>(wc)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    register_class(ctx, API, Encoding::Ansi, fields, 0)
}

/// # 契約
/// - 拒む: [`register_class`] と同じ。読めなければ access violation
/// - 後: W のクラスとして [`register_class`] と同じ @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WNDCLASSW と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
pub(super) fn register_class_w(ctx: &mut Ctx<'_, '_, User>, (wc,): (Va,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassW";
    let fields = match ctx.read_or_raise::<[u32; WNDCLASSA_WORDS]>(wc)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    register_class(ctx, API, Encoding::Wide, fields, 0)
}

/// # 契約
/// - 拒む: [`register_class`] と同じ。読めなければ access violation
/// - 後: cbSize が 48 でなければ (guest/classexa.golden の reg.44・reg.0・reg.52) ERROR_INVALID_PARAMETER で 0。48 なら WNDCLASSEXA の WNDCLASSA の欄と小さいアイコンで [`register_class`] と同じ @test(sake::guests classexa::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WNDCLASSEXA と名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
pub(super) fn register_class_ex_a(ctx: &mut Ctx<'_, '_, User>, (wc,): (Va,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassExA";
    let fields = match read_class_ex(ctx, wc.get())? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    register_class_ex(ctx, API, Encoding::Ansi, fields)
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

/// 読んだ WNDCLASSEXA・WNDCLASSEXW の 12 語を登録する。
///
/// # 契約
/// - 拒む: [`class_ex_fields`] と [`register_class`] の拒むもの
/// - 後: [`class_ex_fields`] が cbSize を認めなければ ERROR_INVALID_PARAMETER で 0、認めれば [`register_class`] と同じ @test(sake::guests classexa::the_default_host_matches_windows) @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, [u32; 12]) -> Result<Reply, End>)]
fn register_class_ex(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, fields: [u32; 12]) -> Result<Reply, End> {
    match class_ex_fields(encoding, fields).map_err(|case| unsupported(api, case))? {
        Some((fields, small)) => register_class(ctx, api, encoding, fields, small),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// WNDCLASSEXA・WNDCLASSEXW の 12 語を、WNDCLASSA の 10 語と小さいアイコンに分ける。ERROR_INVALID_PARAMETER になる
/// cbSize なら `None`。
///
/// # 契約
/// - 拒む: W 版で、cbSize が 44 と 48 のどちらでもないか、cbSize が 48 でモジュールが NULL なら、その場合 (Windows で測っていない)
/// - 後: cbSize が 48 なら cbSize と hIconSm を除いた欄を WNDCLASSA の順に並べたものと hIconSm、他は `None` @test(sake::guests classexa::the_default_host_matches_windows) @test(sake::classexw measured_registration_rows_match_windows) @kani(user_ansi_class_ex_words) @kani(user_ordinary_wide_class_layout)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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

/// # 契約
/// - 拒む: CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC・CS_CLASSDC・CS_SAVEBITS・CS_BYTEALIGNCLIENT・CS_BYTEALIGNWINDOW 以外の様式、CS_OWNDC と CS_CLASSDC の両方、65536 バイトを超えるクラスの追加のバイト、1024 バイトを超えるウィンドウの追加のバイト、[`super::rescursor::menu_name`]・[`super::rescursor::wide_menu_name`] の拒むメニューの名前、[`icon::registrable`] の拒むアイコン、アトムで指定した名前、[`class_name`] の拒む名前、W 版の空の名前とシステムのクラスの名前なら `End`。アトムが尽きれば `Limit`。読めなければ access violation
/// - 後: クラスの追加のバイト数が負なら ERROR_INVALID_PARAMETER で 0 (guest/classlong.golden)。A 版の空の名前なら ERROR_INVALID_NAME で 0 (Windows 実機 guest/ownedpop.golden)。アイコンでない hIcon は ERROR_INVALID_PARAMETER で 0 @test(sake::guests iconclass::the_default_host_matches_windows)。同じモジュールに同じ名前 (大文字と小文字を区別しない) があれば ERROR_CLASS_ALREADY_EXISTS で 0。他は新しいアトムでクラスを登録してアトムを返す (バイトの境に揃える様式はウィンドウの長方形を、CS_SAVEBITS は作る間と壊す間のメッセージも変えない。メニューの名前は資源の名前か ASCII でない名前のバイトとして覚える) @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests bytealign::the_default_host_matches_windows) @test(sake::guests savebits::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メニューの名前・名前を読むか最後のエラーを書く途中で止まる。アトムや登録済みのクラスは変えない
/// - 順序: メニューの名前と名前を確かめてからアトムを取り、クラスを登録する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, [u32; 10], u32) -> Result<Reply, End>)]
fn register_class(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, fields: [u32; 10], small: u32) -> Result<Reply, End> {
    let [style, proc_addr, class_extra, window_extra, instance, big, cursor, background, menu_name, class_name] = fields;
    if style & !CS_KNOWN != 0 {
        return Err(unsupported(api, User32Case::OtherClassStyle));
    }
    if style & (super::paint::CS_OWNDC | super::paint::CS_CLASSDC) == super::paint::CS_OWNDC | super::paint::CS_CLASSDC {
        return Err(unsupported(api, User32Case::OwnAndClassDc));
    }
    if class_extra.cast_signed() < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if class_extra > CLASS_EXTRA_LIMIT {
        return Err(unsupported(api, User32Case::ClassExtraOver65536));
    }
    if window_extra > EXTRA_LIMIT {
        return Err(unsupported(api, User32Case::WindowExtraOver1024));
    }
    let menu_name = if menu_name == 0 {
        None
    } else {
        let at = ctx.at();
        let read = match encoding {
            Encoding::Ansi => super::rescursor::menu_name(ctx.process(), ctx.env(), at, api, menu_name)?,
            Encoding::Wide => super::rescursor::wide_menu_name(ctx.process(), ctx.env(), at, api, menu_name)?,
        };
        match read {
            Ok(name) => Some(name),
            Err(reply) => return Ok(reply),
        }
    };
    let text = match self::class_name(ctx, api, encoding, class_name)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(api, User32Case::ClassNameByAtom)),
        Err(reply) => return Ok(reply),
    };
    if encoding == Encoding::Ansi && text.is_empty() {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    if !icon::registrable(ctx.dll(), big, small).map_err(|case| unsupported(api, case))? {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let key = class_key(text.clone());
    if encoding == Encoding::Wide && (key.is_empty() || SYSTEM_CLASSES.contains(&key.as_slice())) {
        return Err(unsupported(api, User32Case::EmptyNameOrSystemClass));
    }
    let class = Class {
        encoding, key: key.into_boxed_slice(), name: text, atom: 0, instance, proc_addr, style, window_extra,
        icons: icon::ClassIcons::registered(big, small), background, cursor, menu_name, windows: Usage::default(),
    };
    register(ctx, api, class, class_extra)
}

/// 関数の文字種 `encoding` のクラスの名前の引数 (綴りのままの ASCII か ANSI のバイト)。HIWORD が 0 ならアトムとして `Err(atom)`。
///
/// # 契約
/// - 拒む: A 版は [`name`] の拒むもの、W 版は ASCII でない名前か終わりの 0 を含めて 256 語を超える名前なら `End`
/// - 後: HIWORD が 0 ならアトム、他は終わりの 0 の前までの名前。読めなければ access violation の答え @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(super) fn class_name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if encoding == Encoding::Ansi || addr >> 16 == 0 {
        return name(ctx, api, addr);
    }
    let at = ctx.at();
    let text = match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), NAME_LIMIT).or_raise(at)? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, User32Case::ClassNameOver256Words)),
        Err(reply) => return Ok(Err(reply)),
    };
    text.ascii().map(|text| Ok(Ok(text))).ok_or(unsupported(api, User32Case::NonAsciiClassName))
}

/// # 契約
/// - 拒む: [`register_class_ex`] の拒むもの。読めなければアクセス違反
/// - 後: 成功は W のクラスを登録してアトムを返し、最後のエラーは変えない。同名の重複は 0 と ERROR_CLASS_ALREADY_EXISTS、cbSize 44 は 0 と ERROR_INVALID_PARAMETER @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入力の読み取りか最後のエラーの書き込み。アトムや登録済みのクラスは変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
pub(super) fn register_class_ex_w(ctx: &mut Ctx<'_, '_, User>, (wc,): (Va,)) -> Result<Reply, End> {
    const API: &str = "RegisterClassExW";
    let fields = match read_class_ex(ctx, wc.get())? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    register_class_ex(ctx, API, Encoding::Wide, fields)
}

/// # 契約
/// - 前: class は同じ実行ファイルが登録した、通常の W のクラス。name は照会した名前のポインタ
/// - 後: i386 の WNDCLASSEXW の 12 語。元の W の手続きと問うたモジュール `asking`、クラスの追加のバイト数 `extra`、照会した名前を返し、メニュー・小アイコンは 0 @test(sake::classexw measured_registration_rows_match_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn wide_info(class: &Class, asking: Hinstance, extra: u32, name: u32) -> [u32; 12] {
    [
        WNDCLASSEX_LEN, class.style, class.proc_addr, extra, class.window_extra, asking.0,
        class.icons.big, class.cursor, class.background, 0, name, 0,
    ]
}

/// GetClassInfoExW の答えを測ったクラスか: アイコンとメニューの無い W のクラス。
///
/// # 契約
/// - 後: W で登録し、アイコンもメニューの名前も無ければ真 @test(sake::classexw wide_query_checks_descriptor_bounds_and_class_scope)
const fn wide_info_measured(class: &Class) -> bool {
    matches!(class.encoding, Encoding::Wide) && matches!(class.icons, icon::ClassIcons { big: 0, small: icon::Small::Missing, replaced: false }) && class.menu_name.is_none()
}

/// GetClassInfoW と GetClassInfoExW が照会する W のクラス: アトムと WNDCLASSEXW の 12 語。
///
/// # 契約
/// - 拒む: 実行ファイルの通常の W のクラス ([`wide_info_measured`]) を名前で見つけた場合以外は End
/// - 後: 見つけたクラスのアトムと [`wide_info`]。名前を読めなければ access violation の答え @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hinstance, Va) -> Result<Result<(u16, [u32; 12]), Reply>, End>)]
fn wide_class(ctx: &mut Ctx<'_, '_, User>, api: &'static str, instance: Hinstance, class_name: Va) -> Result<Result<(u16, [u32; 12]), Reply>, End> {
    if instance.0 == 0 || instance.0 != ctx.core().image_base || class_name.get() >> 16 == 0 {
        return Err(unsupported(api, User32Case::OtherClassQuery));
    }
    let key = match self::class_name(ctx, api, Encoding::Wide, class_name.get())? {
        Ok(Ok(text)) => class_key(text),
        Ok(Err(_)) => return Err(unsupported(api, User32Case::OtherClassQuery)),
        Err(reply) => return Ok(Err(reply)),
    };
    if key.is_empty() || SYSTEM_CLASSES.contains(&key.as_slice()) {
        return Err(unsupported(api, User32Case::EmptyNameOrSystemClass));
    }
    let atom = ctx.dll().find_class(&key, instance.0).ok_or(unsupported(api, User32Case::OtherClassForm))?;
    let class = ctx.dll().local.classes.get(&atom).filter(|class| wide_info_measured(class))
        .ok_or(unsupported(api, User32Case::OtherClassForm))?;
    Ok(Ok((atom, wide_info(class, instance, ctx.dll().local.class_extra(atom), class_name.get()))))
}

/// # 契約
/// - 拒む: [`wide_class`] の拒むものと、書けない WNDCLASSW は End
/// - 後: WNDCLASSW の 10 語を書きクラスのアトムを返す。最後のエラーは変えない (guest/wideclass.golden の info) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_class_info_w(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoW";
    let (atom, fields) = match wide_class(ctx, API, instance, class_name)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let [_, style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name, _] = fields;
    let bytes: Vec<u8> = sake::guest::le_bytes(&[style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name]);
    if abi::write_bytes(ctx.core().process, ctx.env(), wc, &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableWndClassA));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// # 契約
/// - 拒む: 実行ファイルの通常の W のクラス ([`wide_info_measured`]) を名前で見つけた場合以外、書けない WNDCLASSEXW と cbSize 48 以外は End
/// - 後: cbSize はそのまま、残りの WNDCLASSEXW を書きクラスのアトムを返す。最後のエラーとクラスの表は変えない @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
/// - 順序: 所有者・名前・文字種・出力先のサイズを確かめてからまとめて書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_class_info_ex_w(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoExW";
    let (atom, fields) = match wide_class(ctx, API, instance, class_name)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    if !matches!(abi::read_value::<[u32; 1]>(ctx.core().process, ctx.env(), wc).or_fault()?, Ok([WNDCLASSEX_LEN])) {
        return Err(unsupported(API, User32Case::UnreadableOrWrongCbSize));
    }
    let body = wc.checked_add(4).ok_or(unsupported(API, User32Case::UnwritableWndClassExW))?;
    let mut bytes = [0; core::mem::size_of::<[u32; 11]>()];
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (field, slot) in fields.into_iter().skip(1).zip(slots) {
        *slot = field.to_le_bytes();
    }
    if abi::write_bytes(ctx.core().process, ctx.env(), body, &bytes).or_fault()?.is_err() {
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
    if user.messages.contains_key(&*class.key) {
        return Err(unsupported(api, User32Case::NameOfRegisteredMessage));
    }
    let new = class.registration();
    if user.local.classes.values().any(|old| *old.key == *class.key && old.registration().blocks(new)) {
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
/// - 後: 新規なら 0 の追加のバイト `extra` を付けてアトムを返す。重複なら 0 と ERROR_CLASS_ALREADY_EXISTS @test(sake::classexw measured_registration_rows_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。クラスの表は変えない
///
/// 篩型で絞らない: 追加のバイト数は呼び手が確かめる (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Class, u32) -> Result<Reply, End>)]
fn register(ctx: &mut Ctx<'_, '_, User>, api: &'static str, class: Class, extra: u32) -> Result<Reply, End> {
    match install(ctx.dll_mut(), api, class)? {
        Some(atom) => {
            if extra != 0 {
                ctx.dll_mut().local.class_bytes.insert(atom, ClassExtra::zeroed(extra));
            }
            Ok(Reply::Return(u32::from(atom)))
        }
        None => ctx.fail(WinError::CLASS_ALREADY_EXISTS, 0),
    }
}

/// 文字種 `encoding` の関数 `api` が使うクラスの文字種を確かめる。
///
/// # 契約
/// - 拒む: 関数と文字種の違うクラスなら、W で登録したクラスは `WideClass`、A で登録したクラスは `OtherEncodingClass` (手続きの引数の変換を測っていない) @kani(user_ansi_class_gate)
/// - 後: 文字種の同じクラスだけを通す @test(sake::classexw unsupported_crossings_stop_by_name_and_atom)
pub(super) fn require_encoding(api: &'static str, encoding: Encoding, class: Encoding) -> Result<(), End> {
    match (encoding, class) {
        (Encoding::Ansi, Encoding::Ansi) | (Encoding::Wide, Encoding::Wide) => Ok(()),
        (Encoding::Ansi, Encoding::Wide) => Err(unsupported(api, User32Case::WideClass)),
        (Encoding::Wide, Encoding::Ansi) => Err(unsupported(api, User32Case::OtherEncodingClass)),
    }
}

pub(crate) mod icon;

/// クラスの追加のバイト (cbClsExtra)。長さは登録したときの数のまま。
#[derive(Clone, Debug, Default, Save)]
pub struct ClassExtra {
    /// 登録した数。
    #[save(1)]
    length: u32,
    /// 中身。
    #[save(2)]
    bytes: Box<[u8]>,
}

impl ClassExtra {
    /// 0 の `length` バイト。
    ///
    /// # 契約
    /// - 後: 長さが `length` で、中身は 0 @test(sake::guests classlong::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さは登録が確かめる (確保するだけ)
    fn zeroed(length: u32) -> ClassExtra {
        ClassExtra { length, bytes: vec![0; sake::guest::host_len(length)].into() }
    }

    /// 登録した数。
    ///
    /// # 契約
    /// - 後: 登録した数 @test(sake::guests classlong::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも (写すだけ)
    pub(super) const fn length(&self) -> u32 {
        self.length
    }

    /// `offset` からの 4 バイトを `value` にする。
    ///
    /// # 契約
    /// - 後: 4 バイトが収まればその値になり、収まらなければ何も変えない @test(sake::guests classlong::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外は何も変えない)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    pub(super) fn set_long(&mut self, offset: u32, value: u32) {
        if let Some(bytes) = super::words::piece_at(&mut self.bytes, offset) {
            *bytes = value.to_le_bytes();
        }
    }

    /// `offset` からの 2 バイトを読み、`new` があれば替える ([`super::words::exchanged`])。
    ///
    /// # 契約
    /// - 拒む: 2 バイトが中身の外なら `None`
    /// - 後: 前の値 @test(sake::guests classlong::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外は `None`)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u16>) -> Option<u32>)]
    pub(super) fn word(&mut self, offset: u32, new: Option<u16>) -> Option<u32> {
        super::words::exchanged(&mut self.bytes, offset, new)
    }

    /// `offset` からの 4 バイト。
    ///
    /// # 契約
    /// - 拒む: 4 バイトが中身の外なら `None`
    /// - 後: その 4 バイト @test(sake::guests classlong::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外は `None`)
    pub(super) fn long(&self, offset: u32) -> Option<[u8; 4]> {
        self.bytes.get(usize::try_from(offset).ok()?..)?.first_chunk().copied()
    }
}

impl super::Local {
    /// クラス `atom` の追加のバイト数。
    ///
    /// # 契約
    /// - 後: 登録した追加のバイト数 (無ければ 0) @test(sake::guests classlong::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: アトムはどの値でも (表を引くだけ)
    pub(super) fn class_extra(&self, atom: u16) -> u32 {
        self.class_bytes.get(&atom).map(ClassExtra::length).absent(Absent::NotFound, 0)
    }

    /// クラス `atom` を追加のバイトと共に消す。
    ///
    /// # 契約
    /// - 後: クラスも追加のバイトも無い @test(sake::guests classlong::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: アトムはどの値でも (表から消すだけ)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub(super) fn drop_class(&mut self, atom: u16) {
        self.classes.remove(&atom);
        self.class_bytes.remove(&atom);
    }
}

impl Class {
    /// 名前の見える範囲を決める登録。互換層のシステムのクラス (モジュールが 0) は全体の登録にしない。
    const fn registration(&self) -> sake_user32_core::classscope::Registration {
        sake_user32_core::classscope::Registration { instance: self.instance, global: self.instance != 0 && self.style & CS_GLOBALCLASS != 0 }
    }
}

impl User {
    /// アトム `atom` のクラスがモジュール `instance` から引けるならそのアトム (全体のクラスはどのモジュールからも。guest/globalclass.golden)。
    #[must_use]
    pub fn atom_class(&self, atom: u16, instance: u32) -> Option<u16> {
        self.local.classes.get(&atom).filter(|class| class.registration().rank(instance).is_some()).map(|class| class.atom)
    }

    /// 名前とモジュールでクラスを探す。そのモジュールの全体でないクラスが先で、無ければ全体のクラス (guest/globalclass.golden)。
    ///
    /// # 契約
    /// - 拒む: その名前とモジュールのクラスが無ければ `None`
    /// - 後: そのクラスのアトム @test(the_gui_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    pub fn find_class(&self, key: &[u8], instance: u32) -> Option<u16> {
        let named = self.local.classes.values().filter(|class| *class.key == *key);
        sake_user32_core::classscope::found(named.map(|class| (class.registration(), class.atom)), instance)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_registration_keeps_one_owner_procedure_and_encoding() {
        let mut user = User::new(sake::run::Screen::Xga);
        let owner = 0x0040_0000;
        let proc_addr = 0x0040_1040;
        let key = class_key(b"SakeObserveWideClass".to_vec());
        let class = |encoding, proc_addr| Class {
            encoding, key: key.clone().into_boxed_slice(), name: b"SakeObserveWideClass".to_vec(), atom: 0, instance: owner, proc_addr,
            style: 0, window_extra: 0, icons: icon::ClassIcons::NONE, background: 0, cursor: 0, menu_name: None, windows: Usage::default(),
        };
        let atom = install(&mut user, "RegisterClassExW", class(Encoding::Wide, proc_addr)).unwrap().unwrap();
        assert_eq!(user.find_class(&class_key(b"sakeobservewideclass".to_vec()), owner), Some(atom));
        assert_eq!(user.find_class(&key, 0x0050_0000), None);
        for (api, encoding) in [("RegisterClassExW", Encoding::Wide), ("RegisterClassA", Encoding::Ansi)] {
            assert_eq!(install(&mut user, api, class(encoding, 0x0040_1080)), Ok(None));
        }
        assert_eq!(user.local.classes.len(), 1);
        assert_eq!(user.local.classes.get(&atom), Some(&Class { atom, ..class(Encoding::Wide, proc_addr) }));
        assert_eq!(user.take_atom(), atom.checked_add(1));
        assert!(user.windows.is_empty() && user.creating.is_empty());
        assert_eq!(user.local.metrics, super::super::frame::MetricsOnce::default());
    }

    #[test]
    fn unmeasured_first_calls_stop_window_creation() {
        let mut metrics = super::super::frame::MetricsOnce::default();
        metrics.saw(super::super::frame::FirstUse::UNMEASURED);
        assert!(metrics.first("CreateWindowExA").is_err());
    }
}
