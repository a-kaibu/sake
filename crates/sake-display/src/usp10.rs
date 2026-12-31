//! usp10 (Uniscribe) の関数の表と、処理の関数 (`sake-usp10-calls`) の借りるもの。

use sake::guest::PageLen;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::vm::Origin;
use sake::win::step::{Blocks as _, Guest, guest};
use sake_gdi32::Gdi;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::lettering::Lettering;
use sake_gdi32_core::textdraw::{Writing, glyph_run};
use sake_save::Save;
use sake_user32::syscolor::system_color;
use sake_usp10_calls::{Line, Selected, Uniscribe, Usp10State, cache, digits, itemize, justify, output, position, script, shape, strings};
use sake_winapi::args::Hdc;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

/// 選んだ文字の背景の色 (COLOR_HIGHLIGHT)。
const HIGHLIGHT: u8 = 13;
/// 選んだ文字の色 (COLOR_HIGHLIGHTTEXT)。
const HIGHLIGHT_TEXT: u8 = 14;

/// usp10 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Usp10 {
    /// 処理の関数の状態。
    state: Usp10State,
}

sake::win::leaf::leaf!(Usp10, Usp10, over Gdi);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

impl sake::win::ctx::SetsLastError for Usp10 {}

/// 実装している関数。
pub static APIS: [Api; 22] = [
    api!(Usp10, "ScriptApplyDigitSubstitution", pure(mut lent) digits::script_apply_digit_substitution),
    api!(Usp10, "ScriptBreak", pure(mut lent) itemize::script_break),
    api!(Usp10, "ScriptCPtoX", pure(mut lent) position::script_cp_to_x),
    api!(Usp10, "ScriptFreeCache", pure(mut lent) cache::script_free_cache),
    api!(Usp10, "ScriptGetFontProperties", pure(mut lent) cache::script_get_font_properties),
    api!(Usp10, "ScriptGetProperties", pure(mut lent) script::script_get_properties),
    api!(Usp10, "ScriptItemize", pure(mut lent) itemize::script_itemize),
    api!(Usp10, "ScriptJustify", pure(mut lent) justify::script_justify),
    api!(Usp10, "ScriptPlace", pure(mut lent) shape::script_place),
    api!(Usp10, "ScriptRecordDigitSubstitution", pure(mut lent) script::script_record_digit_substitution),
    api!(Usp10, "ScriptShape", pure(mut lent) shape::script_shape),
    api!(Usp10, "ScriptStringAnalyse", pure(mut lent) strings::script_string_analyse),
    api!(Usp10, "ScriptStringCPtoX", pure(mut lent) strings::script_string_cp_to_x),
    api!(Usp10, "ScriptStringFree", pure(mut lent) strings::script_string_free),
    api!(Usp10, "ScriptStringGetLogicalWidths", pure(mut lent) strings::script_string_get_logical_widths),
    api!(Usp10, "ScriptStringOut", pure(mut lent) output::script_string_out),
    api!(Usp10, "ScriptStringXtoCP", pure(mut lent) strings::script_string_x_to_cp),
    api!(Usp10, "ScriptString_pLogAttr", pure(mut lent) strings::script_string_log_attr),
    api!(Usp10, "ScriptString_pSize", pure(mut lent) strings::script_string_size),
    api!(Usp10, "ScriptString_pcOutChars", pure(mut lent) strings::script_string_out_chars),
    api!(Usp10, "ScriptTextOut", pure(mut lent) output::script_text_out),
    api!(Usp10, "ScriptXtoCP", pure(mut lent) position::script_x_to_cp),
];

/// 処理の関数へ貸す文脈。
struct Lent<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Usp10>);

/// 処理の関数へ文脈を貸す。
const fn lent<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Usp10>) -> Lent<'a, 'w, 'e> {
    Lent(ctx)
}

impl Uniscribe for Lent<'_, '_, '_> {
    fn own(&self) -> &Usp10State {
        &self.0.dll().state
    }

    fn own_mut(&mut self) -> &mut Usp10State {
        &mut self.0.dll_mut().state
    }

    fn fonts(&self) -> &dyn Lettering {
        self.0.under()
    }

    fn used(&mut self, dc: Hdc) {
        self.0.under_mut().used(Hgdi(dc.0));
    }

    fn draw(&mut self, line: Line) -> Result<(), Halt> {
        let (_, gdi, core, env) = self.0.layers();
        let writing = Writing { table: gdi, guest: Guest::new(env, core.process), code_page: core.code_page };
        glyph_run(writing, line.dc, line.at, (line.glyphs, line.steps), line.frame)
    }

    fn guest(&mut self) -> Guest<'_> {
        guest(self.0)
    }

    fn code_page(&self) -> sake::run::CodePage {
        self.0.core().code_page
    }

    fn selected(&self) -> Selected {
        Selected { ink: system_color(HIGHLIGHT_TEXT), ground: system_color(HIGHLIGHT) }
    }

    fn reserve(&mut self, len: u32) -> Result<Va, Halt> {
        let len = PageLen::granules(len).ok_or(Halt::Exhausted(kome::Resource::BackingBytes))?;
        self.0.reserve(len, Origin::ScriptTables)
    }

    fn take(&mut self, size: u32) -> Result<Option<u32>, Halt> {
        self.0.take(size, false)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        self.0.give(start)
    }
}
