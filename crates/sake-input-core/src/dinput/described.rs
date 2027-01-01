//! SetDataFormat が受け取った形式の中身を読んで、据える形を決める。

use super::custom::{self, Assignment, Custom, Kind, Part};
use super::guids::KEY;
use super::keyboard::{self, Header, Sizes, header, is_key};
use super::layout::Layout;
use super::mouse;

#[cfg(test)]
mod tests;

/// これより大きい状態は測っていない。
const MEASURED_STATE: u32 = 0x1_0000;
/// これ以上の大きさの状態は、割り当ての前に桁あふれの HRESULT になる。
const OVERFLOWING_STATE: u32 = 0x7FFF_FFFC;

/// 形式の中身の答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Described {
    /// 決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) そのもの。
    Standard(Layout),
    /// 自作の形式。
    Assigned(Box<Custom>),
    /// 頭の受けない旗 (DIERR_INVALIDPARAM、装置は変えない)。
    Refused,
    /// 数があって表が NULL (E_POINTER、装置は変えない)。
    NullTable,
    /// 割り当てられない (DIERR_INVALIDPARAM、前の形式を忘れる)。
    Unassignable,
    /// 状態が大きすぎる (ERROR_ARITHMETIC_OVERFLOW の HRESULT、前の形式を忘れる)。
    Overflow,
    /// Windows で測っていない形式。
    Unmeasured,
}

/// 頭 `words` の形式を、種類 `kind` の装置に据える形。`read` は番地の DIOBJECTDATAFORMAT を読む。
///
/// # 契約
/// - 拒む: `read` の失敗はそのまま返す
/// - 後: 決まった形式と同じ頭とオブジェクトは `Standard`、他は DIOBJECTDATAFORMAT の大きさ・状態の大きさ・表を確かめてから順に割り当てる @test(prop_a_standard_format_reads_every_object) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub fn describe<E>((words, sizes): ([u32; 6], Sizes), kind: Kind, mut read: impl FnMut(u32) -> Result<Part, E>) -> Result<Described, E> {
    if let Some(layout) = standard((words, sizes), kind, &mut read)? {
        return Ok(Described::Standard(layout));
    }
    let [_, object_size, flags, data_size, count, table] = words;
    if object_size != sizes.object || (MEASURED_STATE < data_size && data_size < OVERFLOWING_STATE) {
        return Ok(Described::Unmeasured);
    }
    if data_size >= OVERFLOWING_STATE {
        return Ok(Described::Overflow);
    }
    if table == 0 && count != 0 {
        return Ok(Described::NullTable);
    }
    let Some(mut assignment) = Assignment::new(kind, custom::Header { flags, size: data_size }) else { return Ok(Described::Refused) };
    for index in 0..count {
        let Some(next) = assignment.take(read(object_at(table, index, sizes))?) else { return Ok(Described::Unassignable) };
        assignment = next;
    }
    Ok(Described::Assigned(Box::new(assignment.finish())))
}

/// 表 `table` の `index` 番目のオブジェクトの番地 (ゲストの番地は 32 ビットで回る)。
const fn object_at(table: u32, index: u32, sizes: Sizes) -> u32 {
    table.wrapping_add(index.wrapping_mul(sizes.object))
}

/// 決まった形式そのものなら、その形。
fn standard<E>((words, sizes): ([u32; 6], Sizes), kind: Kind, read: &mut impl FnMut(u32) -> Result<Part, E>) -> Result<Option<Layout>, E> {
    let (table, count, layout) = match (header(words, sizes), kind) {
        (Header::Keyboard(table), Kind::Keyboard) => (table, keyboard::STATE_LEN, Layout::Keyboard),
        (Header::Unmeasured, Kind::Mouse) if mouse::is_mouse(words, sizes) => {
            let [_, _, _, _, count, table] = words;
            (table, count, Layout::Mouse)
        }
        (Header::Keyboard(_) | Header::Invalid | Header::Unmeasured, _) => return Ok(None),
    };
    for index in 0..count {
        let part = read(object_at(table, index, sizes))?;
        let words = [part.offset, part.kind, part.flags];
        let known = match kind {
            Kind::Keyboard => part.guid == Some(KEY) && u8::try_from(index).is_ok_and(|index| is_key(index, words)),
            Kind::Mouse => mouse::is_part(index, part.guid, words),
        };
        if !known {
            return Ok(None);
        }
    }
    Ok(Some(layout))
}
