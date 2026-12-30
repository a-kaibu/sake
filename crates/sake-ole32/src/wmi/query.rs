//! WMI への接続・問い合わせ・値の取り出し。

use sake::win::args::{ComObject, Flags, Millis, Number};
use sake::win::ole32::wmi::Thing;
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::cases::Ole32Case;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::{Ole32, bstr};
use super::machine::{self, named, property as value_of};
use sake::win::ole32::com::{S_OK, com_out};
use super::{FOREVER, FORWARD, WBEM_S_FALSE, make, name, thing};

/// IWbemLocator::ConnectServer。
///
/// # 契約
/// - 拒む: 場所を探す物でないポインタ、0 でない利用者・パスワード・地域・旗・権限・文脈、読めない道、この機械の root\cimv2 でない道、書けない出力先なら `End`
/// - 後: 新しい接続を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va, Va, Va, Flags, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn connect_server(ctx: &mut Ctx<'_, '_, Ole32>, (this, path, user, password, locale, flags, authority, context, out): (ComObject, Va, Va, Va, Va, Flags, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemLocator::ConnectServer";
    if thing(ctx, API, this.0)? != Thing::Locator {
        return Err(unsupported(API, Ole32Case::WmiNotObject));
    }
    if [user.get(), password.get(), locale.get(), flags.0, authority.get(), context.get()] != [0; 6] {
        return Err(unsupported(API, Ole32Case::WmiCredentials));
    }
    if !machine::is_namespace(&name(ctx, API, path.get())?) {
        return Err(unsupported(API, Ole32Case::WmiNamespace));
    }
    ctx.parts().1.deeds.mark(Deed::Antimalware);
    hand_out(ctx, API, Thing::Services, out)
}

/// `thing` を新しく作って `out` に書き、最後のエラーを 0 にして S_OK を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, Thing, Va) -> Result<Reply, End>)]
pub(super) fn hand_out(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, thing: Thing, out: Va) -> Result<Reply, End> {
    let made = make(ctx, thing)?;
    com_out(ctx.process(), ctx.env(), api, out.get(), &made.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// 代理の権利を CoSetProxyBlanket で置けるか。
///
/// # 契約
/// - 後: `proxy` が WMI の接続なら真 @test(sake::guests wmi::the_default_host_matches_windows)
pub(crate) fn is_connection(ctx: &Ctx<'_, '_, Ole32>, proxy: u32) -> bool {
    ctx.dll().wmi.things.counted_value(proxy) == Some(Thing::Services)
}

/// IWbemServices::CreateInstanceEnum。
///
/// # 契約
/// - 拒む: 接続でないポインタ、0 と 0x30 の他の旗、NULL でない文脈、読めないか答えられないクラス ([`Class::named`])、書けない出力先なら `End`
/// - 後: クラスのインスタンスの新しい列挙を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_instance_enum(ctx: &mut Ctx<'_, '_, Ole32>, (this, class, flags, context, out): (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemServices::CreateInstanceEnum";
    if thing(ctx, API, this.0)? != Thing::Services {
        return Err(unsupported(API, Ole32Case::WmiNotObject));
    }
    if !matches!(flags.0, 0 | FORWARD) || context.get() != 0 {
        return Err(unsupported(API, Ole32Case::WmiEnumerationForm));
    }
    let class = named(&name(ctx, API, class.get())?).ok_or(unsupported(API, Ole32Case::WmiClass))?;
    hand_out(ctx, API, Thing::Rows { class, passed: false }, out)
}

/// IEnumWbemClassObject::Next。
///
/// # 契約
/// - 拒む: 列挙でないポインタ、限りなく待って一つ受け取る形 (-1 と 1) の他、書けない出力先なら `End`
/// - 後: 残っていればインスタンスと数 1 を書いて S_OK (プロセスで最初のインスタンスなら最後のエラーは ERROR_SXS_KEY_NOT_FOUND)、
///   終わりなら数 0 だけを書いて WBEM_S_FALSE @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Millis, Number, Va, Va)) -> Result<Reply, End>)]
pub(super) fn next(ctx: &mut Ctx<'_, '_, Ole32>, (this, timeout, many, out, returned): (ComObject, Millis, Number, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IEnumWbemClassObject::Next";
    let Thing::Rows { class, passed } = thing(ctx, API, this.0)? else { return Err(unsupported(API, Ole32Case::WmiNotObject)) };
    if timeout.0 != FOREVER || many.0 != 1 {
        return Err(unsupported(API, Ole32Case::WmiNextForm));
    }
    if passed {
        com_out(ctx.process(), ctx.env(), API, returned.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(WBEM_S_FALSE));
    }
    let made = make(ctx, Thing::Row(class))?;
    com_out(ctx.process(), ctx.env(), API, out.get(), &made.to_le_bytes())?;
    com_out(ctx.process(), ctx.env(), API, returned.get(), &1u32.to_le_bytes())?;
    let wmi = &mut ctx.dll_mut().wmi;
    wmi.things.counted_put(this.0, Thing::Rows { class, passed: true })?;
    if !core::mem::replace(&mut wmi.passed_any, true) {
        ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    }
    Ok(Reply::Return(S_OK))
}

/// `text` の新しい BSTR。
///
/// # 契約
/// - 拒む: ヒープから取れないか書けなければ `api` の `End`
/// - 後: `text` を UTF-16 で持つ BSTR の番地 @test(sake::guests wmi::the_default_host_matches_windows)
pub(super) fn string(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, text: &str) -> Result<u32, End> {
    let refused = || unsupported(api, Ole32Case::HeapExhausted);
    let contents: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let bytes = len32(contents.len()).ok_or(refused())?;
    let size = bstr::byte_room(bytes).ok_or(refused())?;
    let block = ctx.heap_alloc(size)?.ok_or(refused())?;
    bstr::fill(ctx, api, sake_geom::Span { start: block, len: bytes }, Some(contents))?.ok_or(state("取ったブロックに書けない"))
}

/// VT_BSTR。
pub(super) const VT_BSTR: u16 = 8;

/// IWbemClassObject::Get。
///
/// # 契約
/// - 拒む: インスタンスでないポインタ、0 でない旗、NULL の値の出力先、NULL でない型と由来の出力先、読めないか答えられない項目 ([`Class::property`])、書けない出力先なら `End`
/// - 後: 項目の値の新しい BSTR を VT_BSTR の VARIANT に書いて (他の欄は 0) S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get(ctx: &mut Ctx<'_, '_, Ole32>, (this, property, flags, value, kind, flavor): (ComObject, Va, Flags, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemClassObject::Get";
    let Thing::Row(class) = thing(ctx, API, this.0)? else { return Err(unsupported(API, Ole32Case::WmiNotObject)) };
    if flags.0 != 0 || value.get() == 0 || kind.get() != 0 || flavor.get() != 0 {
        return Err(unsupported(API, Ole32Case::WmiGetForm));
    }
    let text = value_of(class, &name(ctx, API, property.get())?).ok_or(unsupported(API, Ole32Case::WmiProperty))?;
    let string = string(ctx, API, text)?;
    let mut variant = [0; 16];
    let [kind0, kind1, _, _, _, _, _, _, text0, text1, text2, text3, ..] = &mut variant;
    [*kind0, *kind1] = VT_BSTR.to_le_bytes();
    [*text0, *text1, *text2, *text3] = string.to_le_bytes();
    com_out(ctx.process(), ctx.env(), API, value.get(), &variant)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}
