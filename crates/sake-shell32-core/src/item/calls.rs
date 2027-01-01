//! 道筋から作る項目 (`SHCreateItemFromParsingName` と、その `IShellItem`) の処理。中身と規則は [`super`] (guest/shellitem.golden)。

#[cfg(test)]
mod tests;

use sake_host::fold_unit;
use sake_num::guid;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::path::terminated;

use super::errors::NO_MORE_ITEMS;
use super::found::{Sought, desktop, facts, seek};
use super::{CO_E_NOTINITIALIZED, E_FAIL, E_FILE_NOT_FOUND, E_INVALIDARG, E_NO_DRIVE, E_NOINTERFACE, Form, Hint, Item, Kind, MK_E_NOOBJECT, Mask, NameError, S_OK, answer, attributes, display_name, order};
use crate::cases::Shell32Case;
use crate::com::{Class, Face, IID_IUNKNOWN, Interface, object, open, pointer};
use crate::objects::Objects;
use crate::shell::{Known, Shell, guest, heap_copy, refused};

/// IID_IShellItem。
const IID_ISHELLITEM: [u8; 16] = guid(0x43826D1E_E718_42EE_BC55_A1E261C37BFE);
/// IID_IShellFolder (BHID_SFObject で測った IID)。
const IID_ISHELLFOLDER: [u8; 16] = guid(0x000214E6_0000_0000_C000_000000000046);
/// IID_IStream (BHID_Stream で測った IID)。
const IID_ISTREAM: [u8; 16] = guid(0x0000000C_0000_0000_C000_000000000046);
/// IID_IDataObject (項目が答えないと測った IID)。
const IID_IDATAOBJECT: [u8; 16] = guid(0x0000010E_0000_0000_C000_000000000046);
/// BHID_SFObject。
const BHID_SFOBJECT: [u8; 16] = guid(0x3981E224_F559_11D3_8E3A_00C04F6837D5);
/// BHID_Stream。
const BHID_STREAM: [u8; 16] = guid(0x1CEBB3AB_7C10_499A_A417_92CA16C4CB83);

/// 項目のオブジェクトの種類。
pub struct Items;

impl Class for Items {
    type Value = Item;
    const MAIN: Interface = Interface::Item;
    const UNKNOWN: Interface = Interface::ItemUnknown;
    const MISSING: Shell32Case = Shell32Case::NotShellItem;

    fn table(known: &mut Known) -> &mut Objects<Item> {
        &mut known.items
    }

    fn wanted(iid: [u8; 16]) -> Result<Option<Face>, Shell32Case> {
        match iid {
            IID_IUNKNOWN => Ok(Some(Face::Unknown)),
            IID_ISHELLITEM => Ok(Some(Face::Main)),
            IID_IDATAOBJECT => Ok(None),
            _ => Err(Shell32Case::ItemInterface),
        }
    }
}

/// 語 `value` を `out` に書いて `answer` を返す。
fn put(state: &mut dyn Shell, out: Va, value: u32, answer: Answer) -> Result<Answer, Halt> {
    guest(state).write_words(out, &[value])?;
    Ok(answer)
}

/// ポインタ `value` を `out` に書いて `answer` を返す。
fn put_pointer(state: &mut dyn Shell, out: WordOut, value: u32, answer: Answer) -> Result<Answer, Halt> {
    guest(state).write(out.at(), &out.encoded(value))?;
    Ok(answer)
}

/// `SHCreateItemFromParsingName(名前, 結合の文脈, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 結合の文脈、NULL の出力先、測っていない IID と名前
/// - 後: COM を初期化していなければ CO_E_NOTINITIALIZED。NULL の名前は E_INVALIDARG。名前の誤りと無い項目は測った HRESULT と
///   最後のエラーで、出力先は NULL。有れば新しい項目を書いて S_OK @test(an_item_knows_its_parent_and_itself) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn sh_create_item_from_parsing_name(state: &mut dyn Shell, (name, context, iid, out): (Va, Va, Va, WordOut)) -> Result<Answer, Halt> {
    if context.get() != 0 {
        return Err(refused(Shell32Case::ItemBindContext));
    }
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullItemOutput));
    }
    if !state.com_ready() {
        return put_pointer(state, out, 0, Answer::fail(WinError::SUCCESS, CO_E_NOTINITIALIZED));
    }
    if name.get() == 0 {
        return put_pointer(state, out, 0, Answer::new(E_INVALIDARG));
    }
    let iid = guest(state).read(iid)?;
    let failed = match seek(state, name)? {
        Sought::Found(item) => return create(state, item, iid, out),
        Sought::Missing { nested } => Answer::fail(if nested { WinError::PATH_NOT_FOUND } else { WinError::FILE_NOT_FOUND }, E_FILE_NOT_FOUND),
        Sought::NoDrive => Answer::fail(NO_MORE_ITEMS, E_NO_DRIVE),
        Sought::Malformed(error) => Answer::fail(error, E_INVALIDARG),
    };
    put_pointer(state, out, 0, failed)
}

/// 有った項目 `item` のオブジェクトを作り、IID `iid` のポインタを書く。
fn create(state: &mut dyn Shell, item: Item, iid: [u8; 16], out: WordOut) -> Result<Answer, Halt> {
    // PC の他の項目を作ると、32 ビットの最後のエラーは ERROR_MORE_DATA になる (IID を断るときも)。x64 では 0。
    let error = if item == Item::Computer || state.word() == Word::Wide { WinError::SUCCESS } else { WinError::MORE_DATA };
    let Some(face) = Items::wanted(iid).map_err(refused)? else {
        return put_pointer(state, out, 0, Answer::fail(error, E_NOINTERFACE));
    };
    let created = open::<Items>(state, item)?;
    let address = pointer::<Items>(state, created, face)?;
    put_pointer(state, out, address, Answer::fail(error, S_OK))
}

/// ポインタ `this` の項目。
fn item_of(state: &mut dyn Shell, this: ComObject) -> Result<Item, Halt> {
    let object = object::<Items>(state, this)?;
    state.known().items.get(object).cloned().ok_or_else(|| refused(Shell32Case::NotShellItem))
}

/// ポインタ `this` の項目。NULL の出力先 `out` は断る。
fn asked(state: &mut dyn Shell, this: ComObject, out: Va) -> Result<Item, Halt> {
    let item = item_of(state, this)?;
    if out.get() == 0 { Err(refused(Shell32Case::NullItemOutput)) } else { Ok(item) }
}

/// 項目の種類 (ファイルとフォルダーは記憶域を調べる)。
pub(super) fn kind(state: &mut dyn Shell, item: &Item) -> Result<Kind, Halt> {
    Ok(match item {
        Item::Desktop => Kind::Desktop,
        Item::Computer => Kind::Computer,
        Item::Drive => Kind::Drive,
        Item::Node(parts) => Kind::Node(facts(state, parts)?),
    })
}

/// `IShellItem::GetDisplayName(this, 形, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない形と拡張子、NULL の出力先
/// - 後: CoTaskMemFree で返せるブロックに名前を書いて S_OK。無い形は測った HRESULT と NULL @test(a_folder_shows_its_name_and_attributes) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_display_name(state: &mut dyn Shell, (this, form, out): (ComObject, Number, WordOut)) -> Result<Answer, Halt> {
    let item = item_of(state, this)?;
    let form = Form::of(form.0).ok_or_else(|| refused(Shell32Case::UnmeasuredItemForm))?;
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullItemOutput));
    }
    let folder = matches!(kind(state, &item)?, Kind::Node(node) if node.folder);
    let desktop: Vec<u16> = desktop(state).encode_utf16().collect();
    let name = match display_name(&item, folder, &desktop, form) {
        Ok(name) => name,
        Err(NameError::Result(result)) => return put_pointer(state, out, 0, Answer::new(result)),
        Err(NameError::Extension) => return Err(refused(Shell32Case::UnmeasuredExtension)),
        Err(NameError::Unmeasured) => return Err(refused(Shell32Case::UnmeasuredItemForm)),
    };
    let block = heap_copy(state, &terminated(&name))?;
    let editing = matches!(form, Form::RelativeEditing | Form::AbsoluteEditing | Form::AddressBar | Form::Relative | Form::RelativeForUi);
    let clears = form == Form::Normal || (item == Item::Computer && editing);
    put_pointer(state, out, block, if clears { Answer::fail(WinError::SUCCESS, S_OK) } else { Answer::new(S_OK) })
}

/// `IShellItem::GetParent(this, 出力先)`。
///
/// # 契約
/// - 拒む: NULL の出力先
/// - 後: 親の新しい項目を書いて S_OK。デスクトップは NULL で MK_E_NOOBJECT @test(an_item_knows_its_parent_and_itself) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_parent(state: &mut dyn Shell, (this, out): (ComObject, WordOut)) -> Result<Answer, Halt> {
    let Some(parent) = asked(state, this, out.at())?.parent() else {
        return put_pointer(state, out, 0, Answer::new(MK_E_NOOBJECT));
    };
    // x64 の実機は、親がドライブか PC なら最後のエラーを 0 にする。フォルダーの親と、32 ビットでは変えない。
    let answered = match (state.word(), &parent) {
        (Word::Wide, Item::Drive | Item::Computer) => Answer::fail(WinError::SUCCESS, S_OK),
        (Word::Wide, Item::Node(_) | Item::Desktop) | (Word::Narrow, _) => Answer::new(S_OK),
    };
    let created = open::<Items>(state, parent)?;
    put_pointer(state, out, created, answered)
}

/// `IShellItem::GetAttributes(this, 問う印, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない拡張子、NULL の出力先
/// - 後: 問うた印のうち立つものを書き、全て立てば S_OK、他は S_FALSE @test(a_folder_shows_its_name_and_attributes) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_attributes(state: &mut dyn Shell, (this, mask, out): (ComObject, Flags, Va)) -> Result<Answer, Halt> {
    let item = asked(state, this, out)?;
    let kind = kind(state, &item)?;
    let full = attributes(&item, kind).ok_or_else(|| refused(Shell32Case::UnmeasuredExtension))?;
    let (result, found) = answer(full, Mask(mask.0));
    put(state, out, found, Answer::new(result))
}

/// `IShellItem::Compare(this, 相手, 比べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 項目でない相手、測っていない順序、NULL の出力先
/// - 後: 順序を書き、同じ項目は S_OK、他は S_FALSE @test(an_item_knows_its_parent_and_itself) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn compare(state: &mut dyn Shell, (this, other, hint, out): (ComObject, ComObject, Flags, Va)) -> Result<Answer, Halt> {
    let item = item_of(state, this)?;
    let other = asked(state, other, out)?;
    let unmeasured = || refused(Shell32Case::UnmeasuredItemOrder);
    let hint = Hint::of(hint.0).ok_or_else(unmeasured)?;
    let (order, result) = order(&item, &other, hint, fold_unit).ok_or_else(unmeasured)?;
    put(state, out, order.cast_unsigned(), Answer::new(result))
}

/// `IShellItem::BindToHandler(this, 結合の文脈, 扱い手, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 結合の文脈、測っていない組、NULL の出力先
/// - 後: ファイルの BHID_SFObject と IShellFolder、フォルダーの BHID_Stream と IStream は NULL で E_FAIL @test(only_the_measured_handler_is_refused_with_a_result) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn bind_to_handler(state: &mut dyn Shell, (this, context, handler, iid, out): (ComObject, Va, Va, Va, WordOut)) -> Result<Answer, Halt> {
    let item = item_of(state, this)?;
    if context.get() != 0 {
        return Err(refused(Shell32Case::ItemBindContext));
    }
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullItemOutput));
    }
    let handler: [u8; 16] = guest(state).read(handler)?;
    let iid: [u8; 16] = guest(state).read(iid)?;
    let measured = match kind(state, &item)? {
        Kind::Node(node) => (handler, iid) == if node.folder { (BHID_STREAM, IID_ISTREAM) } else { (BHID_SFOBJECT, IID_ISHELLFOLDER) },
        Kind::Desktop | Kind::Computer | Kind::Drive => false,
    };
    if !measured {
        return Err(refused(Shell32Case::ItemHandler));
    }
    // 32 ビットの実機は最後のエラーを 0 にし、x64 では変えない。
    let answered = match state.word() {
        Word::Narrow => Answer::fail(WinError::SUCCESS, E_FAIL),
        Word::Wide => Answer::new(E_FAIL),
    };
    put_pointer(state, out, 0, answered)
}
