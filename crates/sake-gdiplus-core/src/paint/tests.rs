use proptest::prelude::*;
use sake_gdi32_core::canvas::Canvas as Devices;
use sake_gdi32_core::clipping::Table;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::regions::Regions;
use sake_gdi32_core::state::{Bitmap, DcState, Device};
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::{Node, Path};
use sake_gdiplus_rules::pen::{PIXEL, Spec};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_host::screen::Screen;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, EnumNumber, Extent, GpAttributes, GpBrush, GpGraphics, GpImage, GpPath, GpPen, Number};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::objects::answer;
use crate::paint::calls::{FillRectangle, FillRectangleI, GraphicsClear};
use crate::paint::nearest::get_nearest_color;
use crate::paint::visible::{get_visible_clip_bounds, is_visible_clip_empty, is_visible_path_point, is_visible_path_point_i, is_visible_point, is_visible_point_i, is_visible_rect, is_visible_rect_i};
use crate::paint::outlines::DrawLineI;
use crate::paint::print::{Figure, Print, Rule, print};
use crate::paint::picture::calls::{DrawImage, DrawImageI, DrawImagePoints, DrawImagePointsI, DrawImagePointsRect, DrawImagePointsRectI, DrawImageRect, DrawImageRectI, DrawImageRectRect, DrawImageRectRectI};
use crate::testing::{BASE, Mapped, PLACES};

/// DC もウィンドウも無い GDI。
struct NoGdi(WindowSurfaces);

impl Devices for NoGdi {
    fn bitmap(&self, _: Hgdi) -> Option<&Bitmap> {
        None
    }

    fn device_mut(&mut self, _: Hgdi) -> Option<&mut Device> {
        None
    }

    fn palette(&self, _: Hgdi) -> Option<&[u32]> {
        None
    }

    fn tile(&self, _: Hgdi) -> Option<&sake_gdi32_core::brushing::Tile> {
        None
    }

    fn pen_on(&self, _: &DcState) -> Option<sake_gdi32_core::tools::Pen> {
        None
    }

    fn brush_on(&self, _: &DcState, _: Hgdi) -> Option<sake_gdi32_core::tools::Brush> {
        None
    }

    fn state_mut(&mut self, _: Hgdi) -> Option<&mut DcState> {
        None
    }

    fn surfaces(&self) -> &WindowSurfaces {
        &self.0
    }

    fn surfaces_mut(&mut self) -> &mut WindowSurfaces {
        &mut self.0
    }
}

impl Regions for NoGdi {
    fn region(&self, _: Hgdi) -> Option<&sake_gdi32_core::surface::Held> {
        None
    }

    fn region_mut(&mut self, _: Hgdi) -> Option<&mut sake_gdi32_core::surface::Held> {
        None
    }

    fn add_region(&mut self, _: sake_gdi32_core::surface::Held) -> Option<Hgdi> {
        None
    }
}

impl sake_gdi32_core::letter::Screen for NoGdi {
    fn system_fonts(&self) -> &[sake_font::sysface::FontFile] {
        &[]
    }
}

impl Table for NoGdi {
    fn dc(&self, _: Hgdi) -> Option<&DcState> {
        None
    }

    fn dc_mut(&mut self, _: Hgdi) -> Option<&mut DcState> {
        None
    }

    fn windows(&self) -> &WindowSurfaces {
        &self.0
    }

    fn standard_space(&self) -> Hgdi {
        Hgdi(1)
    }

    fn halftone_palette(&self, _: Hgdi) -> bool {
        false
    }
}

/// 絵 1 (2 四方、番地 BASE) を描く元、絵 2 (4 四方、番地 BASE + 64) を描く先にする。描く先 1 は絵 2。
pub(crate) struct World {
    pixels: BTreeSet<u32>,
    made: u32,
    graphics: BTreeMap<u32, Graphics>,
    images: BTreeMap<u32, Image>,
    sheets: Sheets,
    brushes: BTreeMap<u32, Brush>,
    pens: BTreeMap<u32, Pen>,
    attributes: BTreeMap<u32, Attributes>,
    paths: BTreeMap<u32, sake_gdiplus_rules::path::Path>,
    regions: BTreeMap<u32, sake_gdiplus_rules::region::Region>,
    gdi: NoGdi,
    memory: Mapped,
}

impl World {
    pub(crate) fn new(color: u32) -> World {
        let plane = |side: u32, at: u32| Plane { format: PixelFormat::Argb32, width: side, height: side, stride: side.wrapping_mul(4), scan0: at };
        let mut sheets = Sheets::default();
        let source = sheets.add(plane(2, BASE), Palette::default(), true).expect("番号");
        let onto = sheets.add(plane(4, BASE.wrapping_add(64)), Palette::default(), true).expect("番号");
        let mut memory = Mapped::new(&[0; PLACES]);
        memory.put_words(BASE, &[color; 4]).expect("領域の中");
        // 点の並び (左上、右上、左下)。
        memory.put_words(BASE.wrapping_add(200), &[0, 0, 2, 0, 0, 2]).expect("領域の中");
        World {
            pixels: BTreeSet::new(),
            made: 0,
            graphics: BTreeMap::from([(1, Graphics::on(Target::Image(2)))]),
            images: BTreeMap::from([(1, Image::of(source)), (2, Image::of(onto))]),
            sheets,
            brushes: BTreeMap::from([(1, Brush::Solid { color })]),
            pens: BTreeMap::from([(1, Pen::of(Spec { color, width: Real::ONE, unit: PIXEL }).expect("ペン"))]),
            attributes: BTreeMap::new(),
            paths: BTreeMap::new(),
            regions: BTreeMap::new(),
            gdi: NoGdi(WindowSurfaces::new(Screen::default())),
            memory,
        }
    }

    pub(crate) fn state(&mut self) -> State<'_> {
        let image = images::State { running: true, pixels: &mut self.pixels, made: &mut self.made, graphics: &self.graphics, images: &mut self.images, sheets: &mut self.sheets, guest: self.memory.guest() };
        State { image, brushes: &self.brushes, pens: &self.pens, attributes: &self.attributes, paths: &self.paths, regions: &mut self.regions, gdi: &mut self.gdi }
    }

    /// 描く先の絵の左上の画素。
    fn corner(&self) -> u32 {
        self.memory.read(BASE.wrapping_add(64)).expect("領域の中")
    }

    fn run<O>(&mut self, args: O::Args) -> Answer
    where
        O: for<'a> Operation<State<'a> = State<'a>>,
    {
        match O::start(self.state(), args).expect("描ける") {
            Step::Done(answered) => answered,
            Step::Ask(..) => panic!("分け合っていない絵へ描くのに確保を頼んだ"),
        }
    }
}

fn whole_signed(value: i32) -> Real {
    Real::from_int(value)
}

fn whole(value: u32) -> Real {
    Real::from_int(value.cast_signed())
}

proptest! {
    #[test]
    fn a_fill_colors_the_pixels_of_an_image(rgb in 0u32..0x100_0000) {
        let color = 0xff00_0000 | rgb;
        let ok = answer(Status::Ok);
        let mut world = World::new(color);
        prop_assert_eq!(world.run::<FillRectangle>((GpGraphics(1), GpBrush(1), whole(0), whole(0), whole(4), whole(4))), ok);
        prop_assert_eq!(world.corner(), color);
        let mut world = World::new(color);
        prop_assert_eq!(world.run::<FillRectangleI>((GpGraphics(1), GpBrush(1), Coord(0), Coord(0), Extent(4), Extent(4))), ok);
        prop_assert_eq!(world.corner(), color);
        let mut world = World::new(color);
        prop_assert_eq!(world.run::<GraphicsClear>((GpGraphics(1), Number(color))), ok);
        prop_assert_eq!(world.corner(), color);
        let mut world = World::new(color);
        prop_assert_eq!(world.run::<DrawLineI>((GpGraphics(1), GpPen(1), Coord(0), Coord(0), Coord(3), Coord(0))), ok);
        prop_assert_eq!(world.corner(), color);
    }

    #[test]
    fn an_image_is_drawn_onto_an_image(rgb in 0u32..0x100_0000) {
        let color = 0xff00_0000 | rgb;
        let ok = answer(Status::Ok);
        let ids = (GpGraphics(1), GpImage(1));
        let points = Va::new(BASE.wrapping_add(200));
        let none = (EnumNumber(2), GpAttributes(0), Va::new(0), Va::new(0));
        let drawn = |run: &dyn Fn(&mut World) -> Answer| {
            let mut world = World::new(color);
            let answered = run(&mut world);
            (answered, world.corner())
        };
        prop_assert_eq!(drawn(&|world| world.run::<DrawImage>((ids.0, ids.1, whole(0), whole(0)))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImageI>((ids.0, ids.1, Coord(0), Coord(0)))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImageRect>((ids.0, ids.1, whole(0), whole(0), whole(2), whole(2)))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImageRectI>((ids.0, ids.1, Coord(0), Coord(0), Extent(2), Extent(2)))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImageRectRect>((ids.0, ids.1, whole(0), whole(0), whole(2), whole(2), whole(0), whole(0), whole(2), whole(2), none.0, none.1, none.2, none.3))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImageRectRectI>((ids.0, ids.1, Coord(0), Coord(0), Extent(2), Extent(2), Coord(0), Coord(0), Extent(2), Extent(2), none.0, none.1, none.2, none.3))), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImagePointsI>((ids.0, ids.1, points, DataLength(3)))), (ok, color));
        let real_points = |world: &mut World| world.memory.put_words(points.get(), &[0, 0, 2.0_f32.to_bits(), 0, 0, 2.0_f32.to_bits()]).expect("領域の中");
        prop_assert_eq!(drawn(&|world| { real_points(world); world.run::<DrawImagePoints>((ids.0, ids.1, points, DataLength(3))) }), (ok, color));
        prop_assert_eq!(drawn(&|world| { real_points(world); world.run::<DrawImagePointsRect>((ids.0, ids.1, points, DataLength(3), whole(0), whole(0), whole(2), whole(2), none.0, none.1, none.2, none.3)) }), (ok, color));
        prop_assert_eq!(drawn(&|world| world.run::<DrawImagePointsRectI>((ids.0, ids.1, points, DataLength(3), Coord(0), Coord(0), Extent(2), Extent(2), none.0, none.1, none.2, none.3))), (ok, color));
    }

    #[test]
    fn a_surface_is_what_the_target_shows(out in 0u32..16) {
        let mut world = World::new(0);
        let at = Va::new(BASE.wrapping_add(128).wrapping_add(out.wrapping_mul(4)));
        prop_assert_eq!(get_visible_clip_bounds(world.state(), (GpGraphics(1), at)), Ok(answer(Status::Ok)));
        let bounds = [0, 4, 8, 12].map(|skip| world.memory.read(at.get().wrapping_add(skip)));
        prop_assert_eq!(bounds, [0.0_f32, 0.0, 4.0, 4.0].map(|side| Some(side.to_bits())));
        prop_assert_eq!(is_visible_clip_empty(world.state(), (GpGraphics(1), at)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(at.get()), Some(0));
        prop_assert_eq!(get_visible_clip_bounds(world.state(), (GpGraphics(1), Va::new(0))), Ok(answer(Status::InvalidParameter)));
        prop_assert_eq!(is_visible_clip_empty(world.state(), (GpGraphics(1), Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }

    #[test]
    fn the_pixels_of_an_image_are_visible(x in -6_i32..10, y in -6_i32..10, width in 0_i32..6, height in 0_i32..6) {
        let mut world = World::new(0);
        let out = Va::new(BASE.wrapping_add(128));
        let graphics = GpGraphics(1);
        let (x_real, y_real) = (Real::from_int(x), Real::from_int(y));
        let inside = |at: i32| (0..4).contains(&at);
        let point = inside(x) && inside(y);
        prop_assert_eq!(is_visible_point_i(world.state(), (graphics, Coord(x), Coord(y), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(point)));
        prop_assert_eq!(is_visible_point(world.state(), (graphics, x_real, y_real, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(point)));
        let spans = |at: i32, size: i32| size > 0 && at < 4 && at.saturating_add(size) > 0;
        let rect = spans(x, width) && spans(y, height);
        prop_assert_eq!(is_visible_rect_i(world.state(), (graphics, Coord(x), Coord(y), Extent(width), Extent(height), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(rect)));
        prop_assert_eq!(is_visible_rect(world.state(), (graphics, x_real, y_real, Real::from_int(width), Real::from_int(height), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(rect)));
        prop_assert_eq!(is_visible_point(world.state(), (graphics, x_real, y_real, Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }

    #[test]
    fn the_pixels_of_a_path_are_visible(x in -3_i32..12, y in -3_i32..12) {
        let mut world = World::new(0);
        let mut path = Path::new(0);
        path.nodes = [(0, 0, 0), (8, 0, 1), (8, 8, 1), (0, 8, 0x81)].map(|(x, y, kind)| Node { at: Point { x: whole_signed(x), y: whole_signed(y) }, kind }).to_vec();
        world.paths.insert(3, path);
        let out = Va::new(BASE.wrapping_add(128));
        let inside = (0..8).contains(&x) && (0..8).contains(&y);
        let (path, none) = (GpPath(3), GpGraphics(0));
        prop_assert_eq!(is_visible_path_point_i(world.state(), (path, Coord(x), Coord(y), none, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(inside)));
        prop_assert_eq!(is_visible_path_point(world.state(), (path, whole_signed(x), whole_signed(y), none, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(inside)));
        prop_assert_eq!(is_visible_path_point(world.state(), (path, whole_signed(x), whole_signed(y), none, Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }

    #[test]
    fn a_colour_of_a_deep_image_is_its_own(argb: u32) {
        let mut world = World::new(0);
        let at = Va::new(BASE.wrapping_add(128));
        world.memory.put_words(at.get(), &[argb]).expect("領域の中");
        prop_assert_eq!(get_nearest_color(world.state(), (GpGraphics(1), at)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(at.get()), Some(argb));
        prop_assert_eq!(get_nearest_color(world.state(), (GpGraphics(1), Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }
}

proptest! {
    #[test]
    fn a_letter_is_laid_on_an_image(rgb in 0u32..0x100_0000, column in 0i64..4) {
        let color = 0xff00_0000 | rgb;
        let mut world = World::new(color);
        let held = Graphics::on(Target::Image(2));
        let ends = [0, 3].map(|x| Point { x: whole(x), y: whole(3) });
        let figure = Figure { rows: vec![sake_gdi32_core::letters::Row::dot(sake_geom::Point { x: column, y: 1 })], rules: vec![Rule { ends, width: Real::ONE }], smooth: false, cells: vec![None] };
        let letters = Print { figure, brush: Brush::Solid { color }, clip: [None; 2] };
        prop_assert_eq!(print(&mut world.state(), &held, &letters), Ok(Drawn::Done(Status::Ok)));
        let row = BASE.wrapping_add(80);
        prop_assert_eq!(world.memory.read(row.wrapping_add(u32::try_from(column).unwrap_or(0).wrapping_mul(4))), Some(color));
    }
}
