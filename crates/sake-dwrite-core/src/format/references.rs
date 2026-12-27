//! 切り方と、集まりと代わりのフォントのポインタを返す方法。参照の足し引きは [`crate::touching`] で頼む。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::Trimming;
use super::calls::{E_INVALIDARG, S_OK, not_object};
use super::memory::{Memory, found};
use crate::touching::{Finish, Lent, Plan, Touch, method};

impl<'a> Lent<'a> for Memory<'a> {
    fn guest(&mut self) -> &mut Guest<'a> {
        &mut self.guest
    }
}

method!(/** IDWriteTextFormat::SetTrimming。 */ SetTrimming<Memory>((ComObject, Va, ComObject)) = set_trimming);
method!(/** IDWriteTextFormat::GetTrimming。 */ GetTrimming<Memory>((ComObject, Va, WordOut)) = get_trimming);
method!(/** IDWriteTextFormat::GetFontCollection。 */ GetFontCollection<Memory>((ComObject, WordOut)) = get_font_collection);

/// 受ける切り方なら印と共に据えて、新しい印の AddRef と前の印の Release を頼む。NULL の切り方と受けない切り方は E_INVALIDARG。
fn set_trimming(memory: &mut Memory<'_>, (this, options, sign): (ComObject, Va, ComObject)) -> Result<Plan, Halt> {
    found(memory.table, this)?;
    if options.get() == 0 {
        return Ok(Plan::answer(E_INVALIDARG));
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l] = memory.guest.read(options)?;
    let trimming = Trimming::of([[a, b, c, d], [e, f, g, h], [i, j, k, l]].map(u32::from_le_bytes));
    if !trimming.accepted() {
        return Ok(Plan::answer(E_INVALIDARG));
    }
    let format = memory.table.format_mut(this).ok_or_else(not_object)?;
    format.trimming = trimming;
    let old = core::mem::replace(&mut format.sign, sign.0);
    let held = (sign.0 != 0).then_some(Touch::AddRef(sign.0));
    let dropped = (old != 0).then_some(Touch::Release(old));
    Ok(Plan::new(held.into_iter().chain(dropped).collect(), Finish::Answer(S_OK)))
}

/// 切り方の三つの語と、切った印 (無ければ NULL) を書いてから、印の参照を増やす。
fn get_trimming(memory: &mut Memory<'_>, (this, options, sign): (ComObject, Va, WordOut)) -> Result<Plan, Halt> {
    let shape = found(memory.table, this)?;
    let (words, object) = (shape.trimming.words(), shape.sign);
    memory.guest.write(options, &words.map(u32::to_le_bytes).concat())?;
    memory.guest.write(sign.at(), &sign.encoded(object))?;
    let touches = if object == 0 { Vec::new() } else { vec![Touch::AddRef(object)] };
    Ok(Plan::new(touches, Finish::Answer(S_OK)))
}

/// 作ったときに持った集まりの参照を一つ増やしてから書く (書けなくても参照は増えたまま)。
fn get_font_collection(memory: &Memory<'_>, (this, out): (ComObject, WordOut)) -> Result<Plan, Halt> {
    let value = found(memory.table, this)?.collection;
    Ok(Plan::new(vec![Touch::Hold(value)], Finish::Written { out, value, range: Va::new(0), extent: [0; 2] }))
}

/// IDWriteTextFormat::GetFontFallback。
///
/// # Errors
/// 形式でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: NULL (機械の代わりのフォント) を書いて S_OK @test(tests::references::a_format_has_no_fallback_of_its_own) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_fallback(mut memory: Memory<'_>, (this, out): (ComObject, WordOut)) -> Result<Answer, Halt> {
    found(memory.table, this)?;
    memory.guest.write(out.at(), &out.encoded(0))?;
    Ok(Answer::new(S_OK))
}
