//! W のクラスの照会 (GetClassInfoW と GetClassInfoExW)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::Hinstance;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use super::{WNDCLASSEX_LEN, class_key, class_name as read_class_name};
use crate::api::SYSTEM_CLASSES;
use crate::cases::User32Case;
use crate::derived::class::Known;
use sake_user32_core::classes::{ClassIcons, Small};
use crate::{Class, Encoding, User, richedit, sysclass};

/// # 契約
/// - 前: class は同じ実行ファイルが登録した、通常の W のクラス。name は照会した名前のポインタ
/// - 後: i386 の WNDCLASSEXW の 12 語。元の W の手続きと問うたモジュール `asking`、クラスの追加のバイト数 `extra`、照会した名前を返し、メニュー・小アイコンは 0 @test(sake::classexw measured_registration_rows_match_windows)
pub(super) const fn wide_info(class: &Class, asking: Hinstance, extra: u32, name: u32) -> [u32; 12] {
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
    matches!(class.encoding, Encoding::Wide) && matches!(class.icons, ClassIcons { big: 0, small: Small::Missing, replaced: false }) && class.menu_name.is_none()
}

/// 実行ファイルのクラスに名前 `key` が無いときの答え。
///
/// # 契約
/// - 拒む: コモンコントロールとシステムと RichEdit のクラスの名前は `OtherClassForm` の End
/// - 後: どの DLL も持たない名前は、書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(sake::guests noclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。クラスの表は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, &[u8], (Hinstance, Va)) -> Result<Reply, End>)]
fn unfound(ctx: &mut Ctx<'_, '_, User>, api: &'static str, key: &[u8], (instance, class_name): (Hinstance, Va)) -> Result<Reply, End> {
    let owned = Known::named(key).is_some()
        || richedit::present(ctx, key).is_some()
        || sysclass::fields(ctx, api, key, instance.0, class_name.get())?.is_some();
    if owned {
        return Err(unsupported(api, User32Case::OtherClassForm));
    }
    ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0)
}

/// GetClassInfoW と GetClassInfoExW が照会する W のクラス: アトムと WNDCLASSEXW の 12 語。
///
/// # 契約
/// - 拒む: [`unfound`] の拒むものと、名前は持つが実行ファイルの通常の W のクラス ([`wide_info_measured`]) でないものは End
/// - 後: 見つけたクラスのアトムと [`wide_info`]。名前を読めなければ access violation の答え @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hinstance, Va) -> Result<Result<(u16, [u32; 12]), Reply>, End>)]
fn wide_class(ctx: &mut Ctx<'_, '_, User>, api: &'static str, instance: Hinstance, class_name: Va) -> Result<Result<(u16, [u32; 12]), Reply>, End> {
    if instance.0 == 0 || instance.0 != ctx.core().image_base || sake_user32_core::control::calc::high_word(class_name.get()) == 0 {
        return Err(unsupported(api, User32Case::OtherClassQuery));
    }
    let key = match read_class_name(ctx, api, Encoding::Wide, class_name.get())? {
        Ok(Ok(text)) => class_key(text),
        Ok(Err(_)) => return Err(unsupported(api, User32Case::OtherClassQuery)),
        Err(reply) => return Ok(Err(reply)),
    };
    if key.is_empty() || SYSTEM_CLASSES.contains(&key.as_slice()) {
        return Err(unsupported(api, User32Case::EmptyNameOrSystemClass));
    }
    let Some(atom) = ctx.dll().find_class(&key, instance.0) else {
        return unfound(ctx, api, &key, (instance, class_name)).map(Err);
    };
    let class = ctx.dll().local.classes.get(&atom).filter(|class| wide_info_measured(class))
        .ok_or(unsupported(api, User32Case::OtherClassForm))?;
    Ok(Ok((atom, wide_info(class, instance, ctx.dll().local.class_extra(atom), class_name.get()))))
}

/// # 契約
/// - 拒む: [`wide_class`] の拒むものと、書けない WNDCLASSW は End
/// - 後: WNDCLASSW の 10 語を書きクラスのアトムを返す。最後のエラーは変えない (guest/wideclass.golden の info) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_class_info_w(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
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
/// - 失敗: 変えうる ctx — 名前・出力先を確かめる。最後のエラーとクラスの表は変えない
/// - 順序: 所有者・名前・文字種・出力先のサイズを確かめてからまとめて書く
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_class_info_ex_w(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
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
