//! 再生の描き先を、DC の処理の関数で作る。レコードの値を処理の関数の引数にして呼ぶので、画素や DC の値の規則は、ゲストが
//! 直接呼んだときと同じ。

use sake_geom::{Point, Rect, Size};
use sake_kernel32_core::word::Word;
use sake_raster::gdi::map::Bits;
use kome::ProcessId;
use sake_winapi::args::{Color, Coord, DataLength, Flags, Hdc, Number, RecordableDc};
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::FALSE;

use super::records::{BrushRecord, Command, Ink, Made, PenRecord, Setting};
use super::{Player, Selected, Stage, answer, refused};
use crate::dc::position::{self, Pens, Positions};
use crate::clipping;
use crate::dc::{Dcs, mapping};
use crate::dc::{Hgdi, calls};
use crate::drawing::Drawing;
use crate::freeing::{self, Changed, Frees};
use crate::metafile::calls as reads;
use crate::metafile::{Format, Metafile};
use crate::outline::lines::{self, Recorder, Recording};
use crate::outline::{boxes, polys};
use crate::selecting::calls as select;
use crate::tools::{self, calls as brushes};

/// 再生が使う DC とオブジェクトの表。
pub trait Desk: select::Table + tools::Tools + Dcs + Pens + Recorder + clipping::Table + reads::Table {
    /// DC `dc` に `SaveDC` で積んである状態の数。DC でなければ `None`。
    fn saved_depth(&mut self, dc: Hgdi) -> Option<usize>;
}

/// 点の列や LOGPEN を置く、再生の中だけのメモリの番地。
const AT: u32 = 0x1000;
/// BS_SOLID。
const SOLID: u16 = 0;
/// BS_NULL。
const HOLLOW: u16 = 1;
/// BS_HATCHED。
const HATCHED: u16 = 2;

/// 1 つの DC への再生。
pub struct Onto<'a> {
    /// DC とオブジェクトの表。
    pub desk: &'a mut (dyn Desk + 'static),
    /// 描く DC。
    pub dc: Hdc,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
    /// 呼んだプログラムの番地の幅 (LPtoDP の丸め)。
    pub width: Word,
    /// 画面の大きさ。
    pub screen: Size<i32>,
    /// 画素を置くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// ゲストのメモリの [`AT`] に `bytes` を重ねたメモリ。他の番地はゲストのメモリのまま。Windows のプロセスは低い番地に
/// メモリを持たないので、重ねた所がゲストの物を隠すことはない。
struct Overlay<'a> {
    below: Guest<'a>,
    bytes: Vec<u8>,
}

impl Memory for Overlay<'_> {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let held = at.get().checked_sub(AT).and_then(|from| usize::try_from(from).ok()).and_then(|from| self.bytes.get(from..)).and_then(|rest| rest.get(..into.len()));
        match held {
            Some(bytes) => {
                into.copy_from_slice(bytes);
                Ok(())
            }
            None => self.below.read_into(at, into),
        }
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.below.write(at, bytes)
    }

    fn writable(&mut self, _: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.below.writable(at, len)
    }
}

/// 点の列の 32 ビットの形。
fn wide(points: &[Point<i16>]) -> Result<(Vec<u8>, DataLength), Halt> {
    let bytes: Vec<u8> = points.iter().flat_map(|point| [i32::from(point.x), i32::from(point.y)]).flat_map(i32::to_le_bytes).collect();
    let count = u32::try_from(points.len()).map_err(|_| refused())?;
    Ok((bytes, DataLength(count)))
}

/// 描く関数の答え。FALSE は測っていない失敗。
fn drawn(answer: Result<Answer, Halt>) -> Result<(), Halt> {
    if answer?.value == FALSE { Err(refused()) } else { Ok(()) }
}

/// 値を置く関数の答え。
fn placed(answer: Result<Answer, Halt>) -> Result<(), Halt> {
    answer.map(|_| ())
}

impl Onto<'_> {
    /// 点の列を描く関数 `draw` を、`points` に呼ぶ。
    fn poly(&mut self, points: &[Point<i16>], draw: fn(Drawing<'_>, (Hdc, Va, DataLength)) -> Result<Answer, Halt>) -> Result<(), Halt> {
        let (bytes, count) = wide(points)?;
        let mut memory = Overlay { below: self.guest.reborrow(), bytes };
        drawn(draw(Drawing { table: &mut *self.desk, guest: Guest::sole(&mut memory), bits: self.bits }, (self.dc, Va::new(AT), count)))
    }

    /// 矩形の図形を描く関数 `draw` を呼ぶ。
    fn figure(&mut self, box_of: Rect<i16>, draw: fn(Drawing<'_>, (Hdc, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt>) -> Result<(), Halt> {
        let Rect { left, top, right, bottom } = box_of;
        let args = (self.dc, Coord(left.into()), Coord(top.into()), Coord(right.into()), Coord(bottom.into()));
        drawn(draw(Drawing { table: &mut *self.desk, guest: self.guest.reborrow(), bits: self.bits }, args))
    }

    /// 窓の原点か伸幅を置く関数 `set` を、古い値を受け取らずに呼ぶ。
    fn window(&mut self, at: Point<i16>, set: fn(mapping::Maps<'_>, (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt>) -> Result<(), Halt> {
        let maps = mapping::Maps { dcs: &mut *self.desk, guest: self.guest.reborrow(), screen: self.screen, width: self.width };
        placed(set(maps, (self.dc, Coord(at.x.into()), Coord(at.y.into()), Va::new(0))))
    }

    /// DC の値を置く。
    fn set(&mut self, which: Setting, value: u16) -> Result<(), Halt> {
        let args = (self.dc, Number(value.into()));
        match which {
            Setting::MapMode => {
                placed(mapping::set_map_mode(mapping::Maps { dcs: &mut *self.desk, guest: self.guest.reborrow(), screen: self.screen, width: self.width }, args))
            }
            Setting::BkMode => placed(calls::set_bk_mode(&mut *self.desk, args)),
            Setting::Rop2 => placed(calls::set_rop2(&mut *self.desk, args)),
            Setting::StretchMode => placed(calls::set_stretch_blt_mode(&mut *self.desk, args)),
            Setting::PolyFill => placed(calls::set_poly_fill_mode(&mut *self.desk, args)),
        }
    }

    /// `RestoreDC`。
    fn restore(&mut self, level: i16) -> Result<(), Halt> {
        let table: &mut dyn freeing::Table = &mut *self.desk;
        match freeing::RestoreDc::change(table, (self.dc, Number(i32::from(level).cast_unsigned())))? {
            Changed::Freed { bases, .. } if !bases.is_empty() => Err(refused()),
            Changed::Answered(_) | Changed::Freed { .. } => Ok(()),
        }
    }

    /// ペンを作る。
    fn pen(&mut self, pen: PenRecord) -> Result<Hgdi, Halt> {
        let PenRecord { style, width, color } = pen;
        let words = [u32::from(style), i32::from(width).cast_unsigned(), 0, color];
        let mut memory = Overlay { below: self.guest.reborrow(), bytes: words.into_iter().flat_map(u32::to_le_bytes).collect() };
        let making = brushes::Making { tools: &mut *self.desk, guest: Guest::sole(&mut memory) };
        Ok(Hgdi(brushes::create_pen_indirect(making, (Va::new(AT),))?.value))
    }

    /// ブラシを作る。
    fn brush(&mut self, brush: BrushRecord) -> Result<Hgdi, Halt> {
        let BrushRecord { style, color, hatch } = brush;
        let made = match style {
            HATCHED => brushes::create_hatch_brush(&mut *self.desk, (Flags(hatch.into()), Color(color)))?,
            HOLLOW => Answer::new(self.desk.null_brush().0),
            SOLID => brushes::create_solid_brush(&mut *self.desk, (Color(color),))?,
            _ => return Err(refused()),
        };
        Ok(Hgdi(made.value))
    }
}

impl Player for Onto<'_> {
    fn apply(&mut self, command: &Command) -> Result<(), Halt> {
        match command {
            Command::Save => placed(freeing::save_dc(&mut *self.desk, (self.dc,))),
            Command::Restore(level) => self.restore(*level),
            Command::WindowOrigin(at) => self.window(*at, mapping::origin::set_window_org_ex),
            Command::WindowExtent(at) => self.window(*at, mapping::set_window_ext_ex),
            Command::Set(which, value) => self.set(*which, *value),
            Command::Color(ink, color) => match ink {
                Ink::Background => placed(calls::set_bk_color(&mut *self.desk, (self.dc, Color(*color)))),
                Ink::Text => placed(calls::set_text_color(&mut *self.desk, (self.dc, Color(*color)))),
            },
            Command::Polyline(points) => self.poly(points, lines::polyline),
            Command::Polygon(points) => self.poly(points, polys::polygon),
            Command::Ellipse(box_of) => self.figure(*box_of, boxes::ellipse),
            Command::Rectangle(box_of) => self.figure(*box_of, boxes::rectangle),
            Command::MoveTo(to) => {
                let positions = Positions { dcs: &mut *self.desk, guest: self.guest.reborrow() };
                drawn(position::move_to_ex(positions, (RecordableDc(self.dc.0), Coord(to.x.into()), Coord(to.y.into()), Va::new(0))))
            }
            Command::LineTo(to) => {
                let recording = Recording { table: &mut *self.desk, guest: self.guest.reborrow(), bits: self.bits };
                drawn(lines::line_to(recording, (RecordableDc(self.dc.0), Coord(to.x.into()), Coord(to.y.into()))))
            }
        }
    }

    fn create(&mut self, object: Made) -> Result<Hgdi, Halt> {
        match object {
            Made::Pen(pen) => self.pen(pen),
            Made::Brush(brush) => self.brush(brush),
        }
    }

    fn selected(&mut self) -> Result<Selected, Halt> {
        let state = self.desk.dc_mut(Hgdi(self.dc.0)).ok_or_else(refused)?;
        Ok(Selected { pen: state.pen.handle(), brush: state.brush })
    }

    fn depth(&mut self) -> Result<usize, Halt> {
        self.desk.saved_depth(Hgdi(self.dc.0)).ok_or_else(refused)
    }

    fn select(&mut self, object: Hgdi) -> Result<(), Halt> {
        self.desk.pick(Hgdi(self.dc.0), object).map(|_| ()).ok_or_else(refused)
    }

    fn delete(&mut self, object: Hgdi) {
        let table: &mut dyn freeing::Table = &mut *self.desk;
        let _deleted = freeing::delete(table, object);
    }
}

impl Stage for Onto<'_> {
    fn windows_bytes(&self, file: Hgdi) -> Option<&[u8]> {
        match self.desk.metafile(file) {
            Some(Metafile { format: Format::Windows, bytes }) => Some(bytes),
            Some(Metafile { format: Format::Enhanced, .. }) | None => None,
        }
    }

    fn is_dc(&mut self) -> bool {
        self.desk.dc_mut(Hgdi(self.dc.0)).is_some()
    }
}

/// `PlayMetaFile`。規則は [`answer`]。
///
/// # Errors
///
/// [`answer`] と同じ。
pub fn play_meta_file(mut onto: Onto<'_>, (dc, file): (Hdc, Hgdi)) -> Result<Answer, Halt> {
    onto.dc = dc;
    answer(&mut onto, file)
}
