//! IShellItem の方法。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{S_OK, guid};
use sake_shell32_core::item::{self as core, Form, Hint, Item, Kind, NameError};

use super::{facts, object, open, put};
use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// BHID_SFObject。
const BHID_SFOBJECT: [u8; 16] = guid(0x3981E224_F559_11D3_8E3A_00C04F6837D5);
/// BHID_Stream。
const BHID_STREAM: [u8; 16] = guid(0x1CEBB3AB_7C10_499A_A417_92CA16C4CB83);

/// ポインタ `this` の項目。
#[flux_rs::spec(fn(&Ctx<Shell32>, &str, u32) -> Result<Item, End>)]
fn item_of(ctx: &Ctx<'_, '_, Shell32>, api: &'static str, this: u32) -> Result<Item, End> {
    let object = object(ctx, api, this)?;
    ctx.dll().items.item(object).cloned().ok_or(unsupported(api, Shell32Case::NotShellItem))
}

/// 項目の種類 (ファイルとフォルダーは記憶域を調べる)。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &Item) -> Result<Kind, End>)]
fn kind(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, item: &Item) -> Result<Kind, End> {
    Ok(match item {
        Item::Desktop => Kind::Desktop,
        Item::Computer => Kind::Computer,
        Item::Drive => Kind::Drive,
        Item::Node(parts) => Kind::Node(facts::facts(ctx, api, parts)?),
    })
}

/// IShellItem::GetDisplayName。
///
/// # 契約
/// - 拒む: 測っていない形と拡張子、NULL の出力先は `Unsupported`
/// - 後: CoTaskMemFree で返せるブロックに名前を書いて S_OK。無い形は測った HRESULT と NULL @test(sake::guests shellitem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_display_name(ctx: &mut Ctx<'_, '_, Shell32>, (this, form, out): (ComObject, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::GetDisplayName";
    let item = item_of(ctx, API, this.0)?;
    let form = Form::of(form.0).ok_or(unsupported(API, Shell32Case::UnmeasuredItemForm))?;
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let folder = matches!(kind(ctx, API, &item)?, Kind::Node(node) if node.folder);
    let desktop: Vec<u16> = facts::desktop(ctx).encode_utf16().collect();
    let name = match core::display_name(&item, folder, &desktop, form) {
        Ok(name) => name,
        Err(NameError::Result(result)) => return put(ctx, out, &0_u32.to_le_bytes(), Reply::Return(result)),
        Err(NameError::Extension) => return Err(unsupported(API, Shell32Case::UnmeasuredExtension)),
        Err(NameError::Unmeasured) => return Err(unsupported(API, Shell32Case::UnmeasuredItemForm)),
    };
    let bytes: Vec<u8> = name.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
    let length = u32::try_from(bytes.len()).map_err(|_| unsupported(API, Shell32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(length)?.ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
    let editing = matches!(form, Form::RelativeEditing | Form::AbsoluteEditing | Form::AddressBar | Form::Relative | Form::RelativeForUi);
    if form == Form::Normal || (item == Item::Computer && editing) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    put(ctx, out, &block.to_le_bytes(), Reply::Return(S_OK))
}

/// IShellItem::GetParent。
///
/// # 契約
/// - 拒む: NULL の出力先は `Unsupported`
/// - 後: 親の新しい項目を書いて S_OK。デスクトップは NULL で MK_E_NOOBJECT @test(sake::guests shellitem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 項目を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_parent(ctx: &mut Ctx<'_, '_, Shell32>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::GetParent";
    let item = item_of(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let Some(parent) = item.parent() else {
        return put(ctx, out, &0_u32.to_le_bytes(), Reply::Return(core::MK_E_NOOBJECT));
    };
    let source = object(ctx, API, this.0)?;
    let inherits = ctx.dll().items.hidden_below(source) || matches!(kind(ctx, API, &item)?, Kind::Node(node) if node.folder && node.hidden);
    let created = open(ctx, parent)?;
    if inherits {
        ctx.dll_mut().items.inherit_hidden(created).ok_or(unsupported(API, Shell32Case::NotShellItem))?;
    }
    put(ctx, out, &created.to_le_bytes(), Reply::Return(S_OK))
}

/// IShellItem::GetAttributes。
///
/// # 契約
/// - 拒む: 測っていない拡張子、NULL の出力先は `Unsupported`
/// - 後: 問うた印のうち立つものを書き、全て立てば S_OK、他は S_FALSE @test(sake::guests shellitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_attributes(ctx: &mut Ctx<'_, '_, Shell32>, (this, mask, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::GetAttributes";
    let item = item_of(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let mut kind = kind(ctx, API, &item)?;
    let source = object(ctx, API, this.0)?;
    if let Kind::Node(node) = &mut kind {
        node.hidden |= ctx.dll().items.hidden_below(source);
    }
    let full = core::attributes(&item, kind).ok_or(unsupported(API, Shell32Case::UnmeasuredExtension))?;
    let (result, found) = core::answer(full, mask.0);
    put(ctx, out, &found.to_le_bytes(), Reply::Return(result))
}

/// IShellItem::Compare。
///
/// # 契約
/// - 拒む: 項目でない相手、測っていない順序、NULL の出力先は `Unsupported`
/// - 後: 順序を書き、同じ項目は S_OK、他は S_FALSE @test(sake::guests shellitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn compare(ctx: &mut Ctx<'_, '_, Shell32>, (this, other, hint, out): (ComObject, ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::Compare";
    let item = item_of(ctx, API, this.0)?;
    let other = item_of(ctx, API, other.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let hint = Hint::of(hint.0).ok_or(unsupported(API, Shell32Case::UnmeasuredItemOrder))?;
    let (order, result) = core::order(&item, &other, hint, sake::host::fold_unit).ok_or(unsupported(API, Shell32Case::UnmeasuredItemOrder))?;
    put(ctx, out, &order.to_le_bytes(), Reply::Return(result))
}

/// IShellItem::BindToHandler。
///
/// # 契約
/// - 拒む: 結合の文脈、測っていない組、NULL の出力先は `Unsupported`
/// - 後: ファイルの BHID_SFObject とフォルダーの BHID_Stream は NULL で E_FAIL @test(sake::guests shellitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn bind_to_handler(ctx: &mut Ctx<'_, '_, Shell32>, (this, context, handler, _iid, out): (ComObject, Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::BindToHandler";
    let item = item_of(ctx, API, this.0)?;
    if context.get() != 0 {
        return Err(unsupported(API, Shell32Case::ItemBindContext));
    }
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let handler = match ctx.read_or_raise::<[u8; 16]>(handler)? {
        Ok(handler) => handler,
        Err(reply) => return Ok(reply),
    };
    let Kind::Node(node) = kind(ctx, API, &item)? else {
        return Err(unsupported(API, Shell32Case::ItemHandler));
    };
    let measured = (handler == BHID_SFOBJECT && !node.folder) || (handler == BHID_STREAM && node.folder);
    if !measured {
        return Err(unsupported(API, Shell32Case::ItemHandler));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    put(ctx, out, &0_u32.to_le_bytes(), Reply::Return(core::E_FAIL))
}
