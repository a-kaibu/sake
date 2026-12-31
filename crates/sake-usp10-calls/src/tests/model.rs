//! 一つの DC に一つのメモリのフォントを選んだ、usp10 の処理の関数の借りるもの。

use sake_font::sysface::{CharRange, FontFile, Panose};
use sake_font::ttf::{Os2, Ttf};
use sake_gdi32_core::dash::ChosenPen;
use sake_gdi32_core::dc::{Attributes, Hgdi};
use sake_gdi32_core::lettering::Lettering;
use sake_gdi32_core::logfont::{Bound, Font};
use sake_gdi32_core::memfonts::{Registered, Source};
use sake_gdi32_core::state::{Bitmap, ChosenFont, DcState, Made, Surface, Trace};
use sake_gdi32_core::stockraster::Raster;
use sake_gdi32_core::surface::Rgb;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::alloc::{Blocks as _, SoleHeap};
use sake_winapi::args::Hdc;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::{Line, Selected, Uniscribe, Usp10State};

/// 書体を選んだ DC。
pub const DC: Hdc = Hdc(0x10);
/// 論理フォントのハンドル。
const FONT: Hgdi = Hgdi(0x20);
/// 表を置く領域。
const TABLES: u32 = 0x2_0000;
/// 書体の持つ最初の文字。
const FIRST: u16 = 0x20;
/// 書体の持つ文字の数。
const LETTERS: u16 = 0x5F;

/// gdi32 のフォントの表。
struct Fonts {
    state: DcState,
    logical: Font,
    held: Registered,
    used: u32,
}

/// 借りるもの。
pub struct World {
    pub heap: SoleHeap,
    pub drawn: Vec<Line>,
    pub state: Usp10State,
    fonts: Fonts,
}

/// 文字 `unit` のグリフの番号。
pub const fn glyph(unit: u16) -> u16 {
    unit.saturating_sub(FIRST).saturating_add(1)
}

/// 表の一つも無い書体のファイル。
fn empty_file() -> Vec<u8> {
    [0x0001_0000u32.to_be_bytes().as_slice(), &[0; 8]].concat()
}

/// ASCII の字を、番号ごとに違う幅で持つ書体。
fn face() -> Ttf {
    let outline = || Some(((0, 0, 400, 700), vec![vec![(0, 0), (400, 0), (400, 700), (0, 700)]]));
    let count = LETTERS.saturating_add(1);
    Ttf {
        upm: 1000,
        head_box: (0, -200, 1000, 800),
        hhea: Some((800, -200, 0)),
        left_bearing: Some(0),
        num_glyphs: count,
        os2: Some(Os2 {
            avg: 500,
            win_ascent: 800,
            win_descent: 200,
            cp932: false,
            weight: 400,
            panose: Panose { family: 0, serif: 0, proportion: 0 },
            char_range: CharRange { first: FIRST, last: 0x7E },
        }),
        fixed_pitch: false,
        advances: (0..count).map(|at| at.saturating_mul(5).saturating_add(450)).collect(),
        glyphs: (0..count).map(|_| outline()).collect(),
        cmap: (FIRST..).take(usize::from(LETTERS)).map(|unit| (u32::from(unit), glyph(unit))).collect(),
        family: Vec::new(),
    }
}

impl World {
    pub fn new() -> Self {
        let mut wanted = [0u8; 60];
        wanted[0] = 20;
        let mut logical = Font::from_logfont(&wanted);
        logical.bound = Bound::Memory(1);
        let made = Made {
            surface: Surface::Screen,
            brush: Hgdi(1),
            palette: Hgdi(2),
            pen: ChosenPen::new(Hgdi(3)),
            attributes: Attributes::new(Hgdi(8)),
            font: ChosenFont::new(FONT),
            system: None,
        };
        let held = Registered { id: 1, source: Source::Memory, ttf: face(), bytes: empty_file().into() };
        World { heap: SoleHeap::new(), drawn: Vec::new(), state: Usp10State::default(), fonts: Fonts { state: DcState::new(made), logical, held, used: 0 } }
    }

    /// 処理の関数を呼んで、答えの値と、最後のエラーを 0 にしたか。止まれば訳。
    pub fn call<A>(&mut self, function: impl FnOnce(&mut dyn Uniscribe, A) -> Result<Answer, Halt>, args: A) -> Result<(u32, bool), Halt> {
        function(self, args).map(|answer| (answer.value, answer.error.is_some()))
    }

    pub fn put(&mut self, at: u32, bytes: &[u8]) {
        self.heap.guest().write(Va::new(at), bytes).unwrap();
    }

    pub fn put_units(&mut self, at: u32, units: &[u16]) {
        self.put(at, &units.iter().flat_map(|unit| unit.to_le_bytes()).collect::<Vec<u8>>());
    }

    pub fn longs(&self, at: u32, count: usize) -> Vec<i32> {
        let len = u32::try_from(count.saturating_mul(4)).unwrap();
        self.heap.read(Va::new(at), len).as_chunks::<4>().0.iter().map(|long| i32::from_le_bytes(*long)).collect()
    }

    pub fn units(&self, at: u32, count: usize) -> Vec<u16> {
        let len = u32::try_from(count.saturating_mul(2)).unwrap();
        self.heap.read(Va::new(at), len).as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
    }

    /// 番地の置き場 `at` の値。
    pub fn word(&self, at: u32) -> u32 {
        self.longs(at, 1)[0].cast_unsigned()
    }

    /// 字の幅を測るのに DC のフォントを使った回数。
    pub const fn uses(&self) -> u32 {
        self.fonts.used
    }
}

impl Lettering for Fonts {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        (dc.0 == DC.0).then_some(&self.state)
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        handle == FONT || handle.0 == DC.0
    }

    fn font(&self, handle: Hgdi) -> Option<&Font> {
        (handle == FONT).then_some(&self.logical)
    }

    fn system_font(&self) -> Option<Hgdi> {
        None
    }

    fn registered(&self, id: u32) -> Option<&Registered> {
        (id == self.held.id).then_some(&self.held)
    }

    fn files(&self) -> &[FontFile] {
        &[]
    }

    fn raster(&self, _: Hgdi) -> Option<&Raster> {
        None
    }

    fn bitmap(&self, _: Hgdi) -> Option<&Bitmap> {
        None
    }

    fn text_used(&mut self, _: Hgdi, _: Trace) {}

    fn measured(&mut self, _: bool) -> bool {
        false
    }

    fn used(&mut self, _: Hgdi) {
        self.used = self.used.saturating_add(1);
    }
}

impl Uniscribe for World {
    fn own(&self) -> &Usp10State {
        &self.state
    }

    fn own_mut(&mut self) -> &mut Usp10State {
        &mut self.state
    }

    fn fonts(&self) -> &dyn Lettering {
        &self.fonts
    }

    fn used(&mut self, dc: Hdc) {
        self.fonts.used(Hgdi(dc.0));
    }

    fn draw(&mut self, line: Line) -> Result<(), Halt> {
        self.drawn.push(line);
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        self.heap.guest()
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn selected(&self) -> Selected {
        Selected { ink: Rgb { red: 255, green: 255, blue: 255 }, ground: Rgb { red: 0, green: 120, blue: 215 } }
    }

    fn reserve(&mut self, len: u32) -> Result<Va, Halt> {
        self.heap.memory.extend((0..len).map(|offset| (TABLES.saturating_add(offset), 0)));
        Ok(Va::new(TABLES))
    }

    fn take(&mut self, size: u32) -> Result<Option<u32>, Halt> {
        self.heap.take(size, false)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        self.heap.give(start)
    }
}
