//! 描く手順を組む: 画像を用意して、描く先へ出す。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::{Grain, Place, Stamp};
use sake_gdi32_core::surface::{Depth, Rgb};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_winapi::step::Halt;

use super::picture::{Made, Picture, blended, kept, positive};
use super::indirect::{ROP, transfer_of};
use super::{BLEND, CLR_DEFAULT, IMAGE, Job, MASK, Paint, TRANSPARENT, Way, back_of, shifted, way_of};
use crate::imagelist::ink::{Bitmap, Cmd, Edit, Script, Strips, Survey, Target};
use crate::cases::Comctl32Case;
use crate::imagelist::making::tint;
use crate::imagelist::overlay::{Bounds, OVERLAYS};
use crate::imagelist::{Blend, List};
use crate::layout::frame;
use crate::pixels::{CLR_NONE, under};

/// 手順を組むための、尋ねた答えと頼み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Plan<'a> {
    pub list: &'a List,
    pub job: &'a Job,
    /// 描く大きさ。
    pub size: sake_geom::Size<i32>,
    pub survey: Survey,
    /// 作業用のビットマップを作り直したか。
    pub fresh: bool,
}

/// 組んだ手順。
pub(super) struct Drawn {
    pub script: Script,
    /// 覚える混ぜた色表。
    pub blend: Option<Blend>,
    /// 作業用のビットマップに大きさを入れるか。
    pub rebench: bool,
}

/// `flag` の描き方で帯を描く先へ出すときの写し方: ILD_ROP と `flag` があれば dwRop、他はそのまま写す。
fn transfer(job: &Job, flag: u32) -> Stamp {
    if job.style & ROP == 0 || job.style & flag == 0 {
        return Stamp::Copy;
    }
    transfer_of(job.rop).absent(Absent::Unset, Stamp::Copy)
}

/// 描く範囲 `area` のマスクの白い画素を黒くする手順。画像の枠の外の画素も黒くし、戻すのは画像の枠だけ
/// (Windows 実機 guest/drawindirect.golden)。
fn blacken(script: &mut Script, strips: Strips, area: Place) {
    if let Some(mask) = strips.mask {
        script.push(Cmd::Tint { bitmap: strips.image, mask, place: area, color: under(CLR_NONE) });
    }
}

/// 写しの左上からを、`drawn` の描く先と大きさで `onto` に描き、写しを消す手順。
fn show(script: &mut Script, onto: u32, canvas: Bitmap, drawn: Place, stamp: Stamp) {
    script.push(Cmd::Stamp { onto: Target::Dc(onto), source: Target::Bitmap(canvas), place: Place { from: sake_geom::Point { x: 0, y: 0 }, ..drawn }, stamp });
    script.push(Cmd::Delete(canvas));
}

/// 画像の、大きさ `size` の画面と同じ形の写しを作る手順。画像のビットマップの外は、`ground` があればその描く先の画素、無ければ黒。
fn canvas_of(script: &mut Script, picture: Picture, ground: Option<&Job>, size: sake_geom::Size<i32>) -> Bitmap {
    let canvas = script.make(Grain::Screen, positive(size));
    if let Some(job) = ground {
        script.push(Cmd::Stamp { onto: Target::Bitmap(canvas), source: Target::Dc(job.dc), place: Place { to: sake_geom::Point { x: 0, y: 0 }, size, from: job.at }, stamp: Stamp::Copy });
    }
    script.push(Cmd::Stamp { onto: Target::Bitmap(canvas), source: Target::Bitmap(picture.bitmap), place: Place { to: sake_geom::Point { x: 0, y: 0 }, size, from: picture.at }, stamp: Stamp::Copy });
    canvas
}

/// 画像の写しで、マスクの白い画素を `color` にしたものを作る手順。
fn veiled(script: &mut Script, picture: Picture, (mask, ground): (Hgdi, Option<&Job>), veil: Place, color: Rgb) -> Bitmap {
    let canvas = canvas_of(script, picture, ground, veil.size);
    script.push(Cmd::Tint { bitmap: canvas, mask: Bitmap::Held(mask), place: Place { to: sake_geom::Point { x: 0, y: 0 }, ..veil }, color });
    canvas
}

impl Plan<'_> {
    /// 画像のマスクの写しを、帯の中の横と縦の和が奇数の画素を白くして、終わりの画像の次の枠に作る手順。答えはその枠の左上。
    fn screened(&self, script: &mut Script, mask: Hgdi) -> Point<i32> {
        let from = self.job.corner(self.list);
        let (to, _) = frame(self.list.count, self.list.size);
        let size = kept(self.survey.mask, from, self.size);
        let mask = Bitmap::Held(mask);
        script.push(Cmd::Stamp { onto: Target::Bitmap(mask), source: Target::Bitmap(mask), place: Place { to, size, from }, stamp: Stamp::Copy });
        script.push(Cmd::Edit { bitmap: mask, area: [to.x, to.y, size.width, size.height], edit: Edit::Screen });
        to
    }

    /// [`way_of`] の描き方で描く手順。
    pub(super) fn draw(&self) -> Result<Drawn, Halt> {
        let Self { list, job, survey, .. } = *self;
        let cell = job.corner(list);
        let back = back_of(list, job);
        let fore = if job.fore == CLR_DEFAULT { survey.highlight } else { job.fore };
        let masked = list.mask.is_some();
        let mixes = job.style & BLEND != 0;
        // マスクのある並びの前の色の無い混ぜ方は、背景の色を使わない。描く先と混ぜるのは 16 ビットの帯の画像だけで、他は一つおきに透けさせる。
        let through = masked && fore == CLR_NONE && mixes;
        let blends = mixes && (!through || (list.grain == Grain::Section(Depth::Rgb555) && job.style & MASK == 0));
        let back = if through { CLR_NONE } else { back };
        let way = way_of(Paint { style: job.style, back }, list.mask);
        let mut script = Script::default();
        let strip = Picture { bitmap: Bitmap::Held(list.image), at: cell, made: Made::Strip };
        let (picture, blend) = if blends { blended(&mut script, self, fore)? } else { (strip, None) };
        if masked && back != CLR_NONE && job.style & TRANSPARENT == 0 {
            script.push(Cmd::Edit { bitmap: Bitmap::Held(list.image), area: [0, 0, 1, 1], edit: Edit::Cleared });
        }
        let rebench = self.put(&mut script, way, picture, through && !blends, through);
        self.overlay(&mut script)?;
        if matches!(picture.made, Made::Mixed | Made::Speckled) {
            script.push(Cmd::Delete(picture.bitmap));
        }
        Ok(Drawn { script, blend, rebench })
    }

    /// 印の重ねの番号の画像を、覚えた矩形の位置へ描く手順。混ぜる印は重ねに掛からない (Windows 実機 guest/imagecount.golden)。
    fn overlay(&self, script: &mut Script) -> Result<(), Halt> {
        let Self { list, job, .. } = *self;
        let number = job.style >> 8 & OVERLAYS;
        let (Some(overlay), Some(mask)) = (list.overlays.get(&number), list.mask) else { return Ok(()) };
        let Bounds { at, size, solid } = overlay.bounds;
        // 番号の画像が無ければ画像 0 の同じ矩形をそのまま写す。
        if overlay.image >= list.count && !solid {
            return Err(Halt::Refused(Comctl32Case::OverlayImage.into()));
        }
        let shown = if overlay.image < list.count { overlay.image } else { 0 };
        let (corner, _) = frame(shown, list.size);
        let offset = Point { x: at.x.cast_signed(), y: at.y.cast_signed() };
        // 重ねも画像の中の同じ左上からで、大きさは描く大きさによらない (Windows 実機 guest/drawindirect.golden)。
        let from = shifted(shifted(corner, job.from), offset);
        let place = Place { to: shifted(job.at, offset), size: Size { width: size.width.cast_signed(), height: size.height.cast_signed() }, from };
        let onto = Target::Dc(job.dc);
        let strip = Target::Bitmap(Bitmap::Held(list.image));
        let stencil = Target::Bitmap(Bitmap::Held(mask));
        if job.style & MASK != 0 {
            script.push(Cmd::Stamp { onto, source: stencil, place, stamp: Stamp::And });
        } else if solid {
            script.push(Cmd::Stamp { onto, source: strip, place, stamp: Stamp::Copy });
        } else if job.style & IMAGE != 0 {
            return Err(Halt::Refused(Comctl32Case::OverlayImage.into()));
        } else {
            let tinted = list.background != CLR_NONE;
            let strips = Strips::of(list);
            if tinted {
                blacken(script, strips, Place { to: place.from, size: place.size, from: place.from });
            }
            script.push(Cmd::Stamp { onto, source: stencil, place, stamp: Stamp::And });
            script.push(Cmd::Stamp { onto, source: strip, place, stamp: Stamp::Or });
            if tinted {
                tint(script, list, strips, shown, under(list.background));
            }
        }
        Ok(())
    }

    /// 用意した画像を描く先へ出す手順。作業用のビットマップに大きさを入れるなら真。
    fn put(&self, script: &mut Script, way: Way, picture: Picture, sieved: bool, through: bool) -> bool {
        let Self { list, job, size, survey, .. } = *self;
        let cell = job.corner(list);
        let onto = Target::Dc(job.dc);
        let source = Target::Bitmap(picture.bitmap);
        let drawn = Place { to: job.at, size, from: picture.at };
        let hole = match list.mask {
            Some(mask) if sieved => self.screened(script, mask),
            Some(_) | None => cell,
        };
        let veil = Place { to: job.at, size, from: hole };
        let stamped = |script: &mut Script, source: Target, place: Place, stamp: Stamp| script.push(Cmd::Stamp { onto, source, place, stamp });
        match way {
            Way::Whole => {
                if picture.made == Made::Spare {
                    let canvas = canvas_of(script, picture, None, size);
                    show(script, job.dc, canvas, drawn, Stamp::Copy);
                } else {
                    stamped(script, source, drawn, transfer(job, IMAGE));
                }
            }
            Way::MaskCopy(mask) => stamped(script, Target::Bitmap(Bitmap::Held(mask)), veil, Stamp::Copy),
            Way::MaskOnly(mask) => {
                let stamp = if job.style & ROP == 0 { Stamp::And } else { transfer(job, MASK) };
                stamped(script, Target::Bitmap(Bitmap::Held(mask)), veil, stamp);
            }
            Way::Clear(mask) => match picture.made {
                Made::Strip | Made::Speckled => {
                    let tinted = list.background != CLR_NONE && picture.made == Made::Strip;
                    let strips = Strips::of(list);
                    if tinted {
                        blacken(script, strips, Place { to: cell, size, from: cell });
                    }
                    stamped(script, Target::Bitmap(Bitmap::Held(mask)), veil, Stamp::And);
                    if sieved {
                        let canvas = canvas_of(script, picture, None, size);
                        script.push(Cmd::Stamp { onto: Target::Bitmap(canvas), source: Target::Bitmap(Bitmap::Held(mask)), place: Place { to: sake_geom::Point { x: 0, y: 0 }, ..veil }, stamp: Stamp::Without });
                        show(script, job.dc, canvas, drawn, Stamp::Or);
                    } else {
                        stamped(script, source, drawn, Stamp::Or);
                    }
                    if tinted {
                        tint(script, list, strips, job.index, under(list.background));
                    }
                }
                Made::Spare | Made::Mixed => {
                    let ground = through.then_some(job);
                    let canvas = veiled(script, picture, (mask, ground), veil, under(CLR_NONE));
                    stamped(script, Target::Bitmap(Bitmap::Held(mask)), veil, Stamp::And);
                    show(script, job.dc, canvas, drawn, Stamp::Or);
                }
            },
            Way::Back(mask, color) => {
                if picture.made != Made::Spare && survey.holds {
                    script.push(Cmd::Tint { bitmap: picture.bitmap, mask: Bitmap::Held(mask), place: Place { to: picture.at, size, from: cell }, color });
                    stamped(script, source, drawn, Stamp::Copy);
                    if picture.made == Made::Strip {
                        tint(script, list, Strips::of(list), job.index, under(list.background));
                    }
                } else {
                    let canvas = veiled(script, picture, (mask, None), veil, color);
                    show(script, job.dc, canvas, drawn, Stamp::Copy);
                    return true;
                }
            }
        }
        false
    }
}
