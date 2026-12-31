//! `IWbemClassObject::Get`。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::text::ascii;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Instruments, WmiAsk, name, put, refused};
use crate::cases::Ole32Case;
use crate::guid::calls::S_OK;
use crate::wmi::Thing;
use crate::wmi::machine::property;

/// VT_BSTR。
const VT_BSTR: u16 = 8;

/// 項目の値の BSTR を置くブロックを待つ取り出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    contents: Vec<u8>,
    value: u32,
}

/// `IWbemClassObject::Get(自分, 項目, 旗, 値の出力先, 型の出力先, 由来の出力先)`。
///
/// # 契約
/// - 拒む: インスタンスでないポインタ、0 でない旗、NULL の値の出力先、NULL でない型と由来の出力先、読めないか答えられない項目、書けない出力先は `Unsupported`
/// - 後: 項目の値の新しい BSTR を VT_BSTR の VARIANT に書いて (他の欄は 0) S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
pub struct Get;

impl Operation for Get {
    type Args = (ComObject, Va, Flags, Va, Va, Va);
    type State<'a> = Instruments<'a>;
    type Ask = WmiAsk;
    type Next = Filling;

    fn start(mut state: Self::State<'_>, (this, item, flags, value, kind, flavor): Self::Args) -> Result<Step<WmiAsk, Filling>, Halt> {
        let Thing::Row(class) = state.wmi.thing(this.0).map_err(refused)? else { return Err(refused(Ole32Case::WmiNotObject)) };
        if flags.0 != 0 || value.get() == 0 || kind.get() != 0 || flavor.get() != 0 {
            return Err(refused(Ole32Case::WmiGetForm));
        }
        let text = ascii(&name(&mut state.guest, item)?).and_then(|item| property(class, &item)).ok_or(refused(Ole32Case::WmiProperty))?;
        let contents: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let size = sake_num::len32(contents.len()).and_then(sake_winapi::bstr::byte_room).ok_or(refused(Ole32Case::HeapExhausted))?;
        Ok(Step::Ask(WmiAsk::Block(size), Filling { contents, value: value.get() }))
    }

    fn resume(mut state: Self::State<'_>, next: Filling, block: Option<u32>) -> Result<Step<WmiAsk, Filling>, Halt> {
        let block = block.ok_or(refused(Ole32Case::HeapExhausted))?;
        let len = sake_num::len32(next.contents.len()).ok_or(refused(Ole32Case::HeapExhausted))?;
        let string = sake_winapi::bstr::write(&mut state.guest, sake_geom::Span { start: block, len }, Some(&next.contents))?;
        let mut variant = [0; 16];
        let [kind0, kind1, _, _, _, _, _, _, text0, text1, text2, text3, ..] = &mut variant;
        [*kind0, *kind1] = VT_BSTR.to_le_bytes();
        [*text0, *text1, *text2, *text3] = string.to_le_bytes();
        put(&mut state.guest, Va::new(next.value), &variant)?;
        Ok(Step::Done(Answer::fail(WinError::SUCCESS, S_OK)))
    }
}
