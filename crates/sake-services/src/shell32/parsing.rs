//! 道筋から ITEMIDLIST を作る `SHParseDisplayName` と `ILCreateFromPathW`。名前の読み方は
//! [`sake_shell32_core::item`]、最後のエラーは [`sake_shell32_core::item::last_error`] (guest/parsename.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::ctx::DllState as _;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake_shell32_core::item::{self as core, Call, Item, Kind, Left, Parsed, Read};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;
use crate::shell32::item::facts;
use crate::shell32::itemlist::give;

/// ITEMIDLIST を作る関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHParseDisplayName", sh_parse_display_name, loads Unmeasured),
    api!(Shell32, "ILCreateFromPathW", il_create_from_path_w, loads Unmeasured),
];

/// 名前の長さの上限。
const MAX_NAME: usize = 32_767;

/// 名前を読んで記憶域を引いた結果。
struct Named {
    /// 有れば項目と、その属性。
    item: Option<Item>,
    /// 失敗の HRESULT (有れば S_OK)。
    result: u32,
    /// 最後のエラーを決める結末。
    read: Read,
}

impl Named {
    const fn found(item: Item, read: Read) -> Self {
        Self { item: Some(item), result: S_OK, read }
    }

    const fn missing(result: u32, read: Read) -> Self {
        Self { item: None, result, read }
    }
}

/// 名前 `name` の項目を引く。
///
/// # 契約
/// - 拒む: 読めない名前と、測っていない形の名前は `Unsupported`
/// - 後: 項目か、測った HRESULT と結末 @test(sake::guests parsename::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Va) -> Result<Named, End>)]
fn named(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: Va) -> Result<Named, End> {
    let units = abi::read_wide(ctx.process(), ctx.env(), name, MAX_NAME).ok().flatten().ok_or(unsupported(api, Shell32Case::UnreadableItemName))?;
    let units = units.units().to_vec();
    Ok(match core::parse(&units) {
        Parsed::Computer => Named::found(Item::Computer, Read::Computer),
        Parsed::Drive => Named::found(Item::Drive, Read::Drive),
        Parsed::Below(parts) => match facts::locate(ctx, api, &parts)? {
            Ok(item) => Named::found(item, Read::Node),
            Err((core::E_FILE_NOT_FOUND, error)) => Named::missing(core::E_FILE_NOT_FOUND, Read::Missing { nested: error == WinError::PATH_NOT_FOUND }),
            Err((result, _)) => Named::missing(result, Read::Malformed(Left::MoreData)),
        },
        Parsed::Relative { nested, parts } => {
            facts::absent_from_desktop(ctx, api, &parts)?;
            Named::missing(core::E_FILE_NOT_FOUND, Read::Missing { nested })
        }
        Parsed::NoDrive => Named::missing(core::E_NO_DRIVE, Read::NoDrive { first: !std::mem::replace(&mut ctx.dll_mut().drive_missed, true) }),
        Parsed::Malformed(malformed) => {
            let left = if malformed.error == Some(1008) { Left::NoToken } else { Left::MoreData };
            Named::missing(malformed.result, Read::Malformed(left))
        }
        Parsed::Unmeasured => return Err(unsupported(api, Shell32Case::UnmeasuredItemName)),
    })
}

/// 残る最後のエラーの番号。
const fn win_error(left: Left) -> WinError {
    match left {
        Left::Success => WinError::SUCCESS,
        Left::FileNotFound => WinError::FILE_NOT_FOUND,
        Left::PathNotFound => WinError::PATH_NOT_FOUND,
        Left::InvalidParameter => WinError::INVALID_PARAMETER,
        Left::MoreData => WinError::MORE_DATA,
        Left::NoMoreItems => WinError::code::<259>(),
        Left::NoToken => WinError::NO_TOKEN,
    }
}

/// 結末の最後のエラーを置く。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Call, Read) -> Result<(), End>)]
fn leave_error(ctx: &mut Ctx<'_, '_, Shell32>, call: Call, read: Read) -> Result<(), End> {
    let com = super::needs::com_initialized(ctx);
    if let Some(left) = core::last_error(call, read, com) {
        ctx.set_last_error(win_error(left))?;
    }
    Ok(())
}

/// 項目の ITEMIDLIST を IMalloc で返せるブロックにして `out` に置く。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &Item, sake::win::portable::WordOut) -> Result<(), End>)]
fn hand_over(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, item: &Item, out: sake::win::portable::WordOut) -> Result<(), End> {
    let bytes = item.id_list().ok_or(unsupported(api, Shell32Case::UnmeasuredItemName))?;
    give(ctx, api, &bytes, out)
}

/// 項目の属性の全ての印。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &Item) -> Result<u32, End>)]
fn all_attributes(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, item: &Item) -> Result<u32, End> {
    let kind = match item {
        Item::Drive => Kind::Drive,
        Item::Node(parts) => Kind::Node(facts::facts(ctx, api, parts)?),
        Item::Computer | Item::Desktop => return Err(unsupported(api, Shell32Case::UnmeasuredItemForm)),
    };
    core::attributes(item, kind).ok_or(unsupported(api, Shell32Case::UnmeasuredExtension))
}

/// `SHParseDisplayName(名前, 結合の文脈, 出力先, 問う属性, 属性の出力先)`。
///
/// # 契約
/// - 拒む: 結合の文脈、NULL の名前か出力先、PC の属性の問い、測っていない名前は `Unsupported`
/// - 後: 有れば ITEMIDLIST と問うた属性で S_OK、無ければ出力先は NULL で属性は 0 @test(sake::guests parsename::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Va, sake::win::portable::WordOut, Number, Va)) -> Result<Reply, End>)]
fn sh_parse_display_name(ctx: &mut Ctx<'_, '_, Shell32>, (name, context, out, mask, found): (Va, Va, sake::win::portable::WordOut, Number, Va)) -> Result<Reply, End> {
    const API: &str = "SHParseDisplayName";
    if context.get() != 0 {
        return Err(unsupported(API, Shell32Case::ItemBindContext));
    }
    if name.get() == 0 || out.at().get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let answered = named(ctx, API, name)?;
    let mut attributes = 0;
    match &answered.item {
        Some(item) => {
            if mask.0 != 0 {
                attributes = core::answer(all_attributes(ctx, API, item)?, core::Mask(mask.0)).1;
            }
            hand_over(ctx, API, item, out)?;
        }
        None => abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(0)).or_unsupported(API, Shell32Case::UnwritableOut)?,
    }
    if found.get() != 0 {
        abi::write_bytes(ctx.process(), ctx.env(), found, &attributes.to_le_bytes()).or_unsupported(API, Shell32Case::UnwritableOut)?;
    }
    leave_error(ctx, Call::Parse, answered.read)?;
    Ok(Reply::Return(answered.result))
}

/// `ILCreateFromPathW(名前)`。
///
/// # 契約
/// - 拒む: NULL の名前と、測っていない名前は `Unsupported`
/// - 後: 有れば ITEMIDLIST の番地、無ければ NULL @test(sake::guests parsename::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn il_create_from_path_w(ctx: &mut Ctx<'_, '_, Shell32>, (name,): (Va,)) -> Result<Reply, End> {
    const API: &str = "ILCreateFromPathW";
    if name.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    let answered = named(ctx, API, name)?;
    let block = match &answered.item {
        Some(item) => {
            let bytes = item.id_list().ok_or(unsupported(API, Shell32Case::UnmeasuredItemName))?;
            let len = u32::try_from(bytes.len()).map_err(|_| unsupported(API, Shell32Case::HeapExhausted))?;
            let block = ctx.heap_alloc(len)?.ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
            block
        }
        None => 0,
    };
    leave_error(ctx, Call::Create, answered.read)?;
    Ok(Reply::Return(block))
}
