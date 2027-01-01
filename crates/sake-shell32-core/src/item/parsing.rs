//! 道筋から ITEMIDLIST を作る `SHParseDisplayName` と `ILCreateFromPathW` の処理。名前の読み方は [`super`]、最後のエラーは
//! [`last_error`] (guest/parsename.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::calls::kind;
use super::found::{Sought, seek};
use super::{Call, E_FILE_NOT_FOUND, E_INVALIDARG, E_NO_DRIVE, Item, Mask, Read, S_OK, answer, attributes, last_error};
use crate::cases::Shell32Case;
use crate::shell::{Shell, give, guest, heap_copy, refused};

/// 名前の項目 (無ければ HRESULT) と、最後のエラーを決める結末。
fn named(state: &mut dyn Shell, name: Va) -> Result<(Result<Item, u32>, Read), Halt> {
    if name.get() == 0 {
        return Err(refused(Shell32Case::NullItemOutput));
    }
    Ok(match seek(state, name)? {
        Sought::Found(item) => {
            let read = match item {
                Item::Computer | Item::Desktop => Read::Computer,
                Item::Drive => Read::Drive,
                Item::Node(_) => Read::Node,
            };
            (Ok(item), read)
        }
        Sought::Missing { nested } => (Err(E_FILE_NOT_FOUND), Read::Missing { nested }),
        Sought::NoDrive => {
            let first = !core::mem::replace(&mut state.known().drive_missed, true);
            (Err(E_NO_DRIVE), Read::NoDrive { first })
        }
        Sought::Malformed(error) => (Err(E_INVALIDARG), Read::Malformed(error)),
    })
}

/// `call` が `read` の後に残す最後のエラーと、値 `value` の答え。
fn told(state: &mut dyn Shell, (call, read): (Call, Read), value: u32) -> Answer {
    let error: Option<WinError> = last_error(call, read, state.com_ready());
    // 32 ビットで ERROR_MORE_DATA が残る読み方では、x64 の実機は 0 を残す。
    let error = match (state.word(), error) {
        (Word::Wide, Some(WinError::MORE_DATA)) => Some(WinError::SUCCESS),
        (Word::Narrow | Word::Wide, error) => error,
    };
    Answer { error, ..Answer::new(value) }
}

/// 項目の ITEMIDLIST のバイト列。
fn listed(item: &Item) -> Result<Vec<u8>, Halt> {
    item.id_list().ok_or_else(|| refused(Shell32Case::UnmeasuredItemName))
}

/// 項目の属性の、問うた印 `mask` のうち立つもの。
fn asked_attributes(state: &mut dyn Shell, item: &Item, mask: Number) -> Result<u32, Halt> {
    if mask.0 == 0 {
        return Ok(0);
    }
    if matches!(item, Item::Computer | Item::Desktop) {
        return Err(refused(Shell32Case::UnmeasuredItemForm));
    }
    let kind = kind(state, item)?;
    let full = attributes(item, kind).ok_or_else(|| refused(Shell32Case::UnmeasuredExtension))?;
    Ok(answer(full, Mask(mask.0)).1)
}

/// `SHParseDisplayName(名前, 結合の文脈, 出力先, 問う属性, 属性の出力先)`。
///
/// # 契約
/// - 拒む: 結合の文脈、NULL の名前か出力先、PC の属性の問い、測っていない名前
/// - 後: 有れば ITEMIDLIST と問うた属性で S_OK、無ければ出力先は NULL で属性は 0 @test(a_parsed_name_reads_back_as_its_path) @test(sake::guests parsename::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、書けない出力先。
pub fn sh_parse_display_name(state: &mut dyn Shell, (name, context, out, mask, found): (Va, Va, WordOut, Number, Va)) -> Result<Answer, Halt> {
    if context.get() != 0 {
        return Err(refused(Shell32Case::ItemBindContext));
    }
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullItemOutput));
    }
    let (item, read) = named(state, name)?;
    let (result, attributes) = match item {
        Ok(item) => {
            let attributes = asked_attributes(state, &item, mask)?;
            give(state, &listed(&item)?, out)?;
            (S_OK, attributes)
        }
        Err(result) => {
            refuse_fault(guest(state).write(out.at(), &out.encoded(0)), Shell32Case::UnwritableOut)?;
            (result, 0)
        }
    };
    refuse_fault(guest(state).write_optional_words(found, &[attributes]), Shell32Case::UnwritableOut)?;
    Ok(told(state, (Call::Parse, read), result))
}

/// `ILCreateFromPathW(名前)`。
///
/// # 契約
/// - 拒む: NULL の名前と、測っていない名前
/// - 後: 有れば ITEMIDLIST の番地、無ければ NULL @test(a_parsed_name_reads_back_as_its_path) @test(sake::guests parsename::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn il_create_from_path_w(state: &mut dyn Shell, (name,): (Va,)) -> Result<Answer, Halt> {
    let (item, read) = named(state, name)?;
    let block = match item {
        Ok(item) => heap_copy(state, &listed(&item)?)?,
        Err(_) => 0,
    };
    Ok(told(state, (Call::Create, read), block))
}
