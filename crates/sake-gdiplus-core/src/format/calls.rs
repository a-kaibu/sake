//! 文字の並べ方の 22 個の関数。

use sake_gdiplus_rules::format::{Format, Generic};
use sake_gdiplus_rules::status::Status;
use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags, GpFormat, LocaleNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held, held_mut, refused, rows, upcoming};

mod get;
mod set;
#[cfg(test)]
mod tests;

pub use get::{
    get_string_format_align, get_string_format_digit_substitution, get_string_format_flags, get_string_format_hotkey_prefix,
    get_string_format_line_align, get_string_format_measurable_character_range_count, get_string_format_tab_stop_count,
    get_string_format_tab_stops, get_string_format_trimming,
};
pub use set::{
    set_string_format_align, set_string_format_digit_substitution, set_string_format_flags, set_string_format_hotkey_prefix,
    set_string_format_line_align, set_string_format_measurable_character_ranges, set_string_format_tab_stops,
    set_string_format_trimming,
};

/// 文字の並べ方の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 並べ方の表。
    pub formats: &'a mut BTreeMap<u32, Format>,
    /// 渡した共有の並べ方のポインタ。
    pub generics: &'a mut BTreeMap<Generic, u32>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 並べ方の数の引数 (INT)。負の数は 0。
#[must_use]
pub fn counted(count: DataLength) -> usize {
    host_len(count.0.cast_signed().max(0).cast_unsigned())
}

fn null_format() -> Halt {
    Halt::Refused(GdiplusCase::NullFormat.into())
}

impl State<'_> {
    /// ポインタ `handle` の並べ方。NULL は `NullFormat`。
    fn format(&self, handle: GpFormat) -> Result<&Format, Halt> {
        held(self.formats, handle.0)?.map_err(|_| null_format())
    }

    /// 並べ方を渡す。
    fn give(&mut self, format: Format, out: HandleOut) -> Result<Answer, Halt> {
        give_to(Shelf { made: &mut *self.made, table: &mut *self.formats }, &mut self.guest, format, out)
    }

    /// ポインタ `handle` の並べ方を `change` で変える。
    fn change(&mut self, handle: GpFormat, change: impl FnOnce(&mut Format) -> Result<(), Status>) -> Result<Answer, Halt> {
        match held_mut(self.formats, handle.0)? {
            Ok(format) => match change(format) {
                Ok(()) => Ok(answer(Status::Ok)),
                Err(status) => Ok(answer(status)),
            },
            Err(_) => Err(null_format()),
        }
    }

    /// 並べ方についての 32 ビットの答え `ask` を `out` へ書く。
    fn tell(&mut self, handle: GpFormat, out: Va, ask: impl FnOnce(&Format) -> Result<u32, Halt>) -> Result<Answer, Halt> {
        if handle.0 == 0 && out.get() != 0 {
            return Err(null_format());
        }
        if out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let word = match held(self.formats, handle.0)? {
            Ok(format) => ask(format)?,
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, &word.to_le_bytes())?;
        Ok(answer(Status::Ok))
    }

    /// 共有の並べ方のポインタを `out` へ書く。
    fn give_generic(&mut self, which: Generic, out: HandleOut) -> Result<Answer, Halt> {
        if out.at().get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        if !self.running {
            return Err(Halt::Refused(GdiplusCase::StoppedGeneric.into()));
        }
        let handle = if let Some(&handle) = self.generics.get(&which) {
            handle
        } else {
            let (handle, next) = upcoming(*self.made).ok_or(Halt::Refused(GdiplusCase::ObjectsRunOut.into()))?;
            *self.made = next;
            self.formats.insert(handle, Format::shared(which));
            self.generics.insert(which, handle);
            handle
        };
        self.guest.write(out.at(), &out.encoded(handle))?;
        Ok(answer(Status::Ok))
    }
}

/// `GdipCloneStringFormat(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: NULL の並べ方なら `NullFormat`、表に無いポインタなら `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 出力先が NULL なら InvalidParameter、他は同じ値の新しい並べ方のポインタを書いて Ok。共有の並べ方の写しは共有でない @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn clone_string_format(mut state: State<'_>, (format, out): (GpFormat, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let copy = state.format(format)?.clone();
    state.give(copy, out)
}

/// `GdipCreateStringFormat(旗, 言語, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は旗をそのまま持つ [`Format::new`] のポインタを書いて Ok。言語はどの値も読み返せない @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn create_string_format(mut state: State<'_>, (flags, _, out): (Flags, LocaleNumber, HandleOut)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Format::new(flags.0), out),
    }
}

/// `GdipDeleteStringFormat(並べ方)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: NULL なら InvalidParameter、共有の並べ方なら何もせずに Ok、他は消して Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn delete_string_format(state: State<'_>, (format,): (GpFormat,)) -> Result<Answer, Halt> {
    if state.generics.values().any(|generic| *generic == format.0) {
        return Ok(answer(Status::Ok));
    }
    if let Err(status) = held(state.formats, format.0)? {
        return Ok(answer(status));
    }
    state.formats.remove(&format.0);
    Ok(answer(Status::Ok))
}

/// `GdipStringFormatGetGenericDefault(出力先)`。
///
/// # 契約
/// - 拒む: 起きていなければ `StoppedGeneric`、番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなくても出力先が NULL なら InvalidParameter、他はいつも同じポインタを書いて Ok。変えた値は GDI+ が終わるまで残る @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn string_format_get_generic_default(mut state: State<'_>, (out,): (HandleOut,)) -> Result<Answer, Halt> {
    state.give_generic(Generic::Default, out)
}

/// `GdipStringFormatGetGenericTypographic(出力先)`。
///
/// # 契約
/// - 拒む: [`string_format_get_generic_default`] と同じ
/// - 後: [`string_format_get_generic_default`] と同じで、活字の共有の並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn string_format_get_generic_typographic(mut state: State<'_>, (out,): (HandleOut,)) -> Result<Answer, Halt> {
    state.give_generic(Generic::Typographic, out)
}
