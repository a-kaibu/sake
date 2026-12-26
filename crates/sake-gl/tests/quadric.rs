//! glu32 の立体の計算が、Windows の glu32 が opengl32 に出す呼び出し (guest/gluquadric.golden) と引数のビットまで一致することを確かめる。

use std::convert::Infallible;
use std::fmt::Write as _;

use sake_gl::glu::quadric::{Cylinder, Disk, DrawStyle, Fault, Normals, Orientation, Quadric, Shape, Sink, Sphere, Stroke, draw};

/// guest/gluquadric.c と同じ形の行を書く受け手。
#[derive(Default)]
struct Log {
    /// 書いた行。
    text: String,
    /// 受け取った呼び出しの数。
    count: u32,
    /// 行を書かずに数えるだけか。
    quiet: bool,
}

impl Sink for Log {
    type Stop = Infallible;

    fn put(&mut self, stroke: Stroke) -> Result<(), Infallible> {
        self.count += 1;
        if self.quiet {
            return Ok(());
        }
        let (name, values): (&str, Vec<u32>) = match stroke {
            Stroke::Begin(outline) => ("glBegin", vec![outline.number()]),
            Stroke::End => ("glEnd", Vec::new()),
            Stroke::Normal(at) => ("glNormal3f", at.map(f32::to_bits).to_vec()),
            Stroke::TexCoord(at) => ("glTexCoord2f", at.map(f32::to_bits).to_vec()),
            Stroke::Vertex(at) => ("glVertex3f", at.map(f32::to_bits).to_vec()),
        };
        self.text.push_str(name);
        for value in values {
            write!(self.text, " 0x{value:08x}").unwrap();
        }
        self.text.push('\n');
        Ok(())
    }
}

impl Log {
    fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
    }

    /// 描いて、範囲の外なら誤りの行を書く。
    fn draw(&mut self, quadric: Quadric, shape: Shape) {
        match draw(quadric, shape, self).unwrap() {
            Ok(()) => {}
            Err(Fault::InvalidValue) => self.line("error 0x00018a25"),
            Err(Fault::UnsetNormals) => panic!("測っていない描き方"),
        }
    }

    fn sphere(&mut self, quadric: Quadric, radius: f64, slices: i32, stacks: i32) {
        self.draw(quadric, Shape::Sphere(Sphere { radius, slices, stacks }));
    }

    fn cylinder(&mut self, quadric: Quadric, [base, top, height]: [f64; 3], [slices, stacks]: [i32; 2]) {
        self.draw(quadric, Shape::Cylinder(Cylinder { base, top, height, slices, stacks }));
    }

    fn partial(&mut self, quadric: Quadric, [inner, outer]: [f64; 2], [slices, loops]: [i32; 2], [start, sweep]: [f64; 2]) {
        self.draw(quadric, Shape::Disk(Disk { inner, outer, slices, loops, start, sweep }));
    }

    fn disk(&mut self, quadric: Quadric, radii: [f64; 2], parts: [i32; 2]) {
        self.partial(quadric, radii, parts, [0.0, 360.0]);
    }

    fn shapes(&mut self, quadric: Quadric, solids: bool) {
        if solids {
            self.line("sphere");
            self.sphere(quadric, 2.0, 5, 3);
            self.line("cylinder");
            self.cylinder(quadric, [1.0, 0.5, 2.0], [5, 3]);
        }
        self.line("disk");
        self.disk(quadric, [0.5, 1.5], [5, 2]);
        self.line("full");
        self.disk(quadric, [0.0, 1.5], [5, 2]);
        self.line("partial");
        self.partial(quadric, [0.25, 1.0], [4, 2], [30.0, 100.0]);
    }
}

/// guest/gluquadric.c の probe と同じ順。
fn script() -> String {
    let mut log = Log::default();
    let mut quadric = Quadric::NEW;
    log.line("defaults");
    log.shapes(quadric, true);
    quadric.textured = true;
    for style in [DrawStyle::Fill, DrawStyle::Line, DrawStyle::Point, DrawStyle::Silhouette] {
        for normals in [Normals::Smooth, Normals::Flat, Normals::None] {
            log.line(&format!("style 0x{:08x} 0x{:08x}", style.number(), normals.number()));
            quadric.style = style;
            quadric.normals = normals;
            log.shapes(quadric, style == DrawStyle::Fill || normals != Normals::Flat);
        }
    }
    quadric.style = DrawStyle::Fill;
    quadric.normals = Normals::Smooth;
    quadric.orientation = Orientation::Inside;
    log.line("inside");
    log.shapes(quadric, true);
    quadric.normals = Normals::Flat;
    log.line("inside.flat");
    log.shapes(quadric, true);
    quadric.normals = Normals::Smooth;
    quadric.orientation = Orientation::Outside;
    log.line("bad.style");
    for _ in 0..4 {
        log.line("error 0x00018a24");
    }
    log.line("edges");
    log.sphere(quadric, 1.0, 1, 3);
    log.sphere(quadric, 1.0, 2, 1);
    log.line("edges.sphere");
    log.sphere(quadric, 1.0, 3, 0);
    log.sphere(quadric, -1.0, 3, 2);
    log.sphere(quadric, 0.0, 3, 2);
    log.line("edges.cylinder");
    log.cylinder(quadric, [-1.0, 1.0, 1.0], [3, 2]);
    log.cylinder(quadric, [1.0, -1.0, 1.0], [3, 2]);
    log.cylinder(quadric, [1.0, 1.0, -1.0], [3, 2]);
    log.cylinder(quadric, [0.0, 0.0, 0.0], [3, 1]);
    log.cylinder(quadric, [1.0, 1.0, 1.0], [1, 2]);
    log.cylinder(quadric, [1.0, 1.0, 1.0], [3, 0]);
    log.line("edges.disk");
    log.disk(quadric, [2.0, 1.0], [3, 1]);
    log.disk(quadric, [-1.0, 1.0], [3, 1]);
    log.disk(quadric, [0.0, 0.0], [3, 1]);
    log.disk(quadric, [0.0, 1.0], [1, 1]);
    log.disk(quadric, [0.0, 1.0], [3, 0]);
    log.line("edges.partial");
    log.partial(quadric, [0.5, 1.0], [3, 1], [-45.0, -90.0]);
    log.partial(quadric, [0.5, 1.0], [3, 1], [400.0, 500.0]);
    log.partial(quadric, [0.0, 1.0], [3, 1], [10.0, -500.0]);
    log.partial(quadric, [0.0, 1.0], [3, 1], [10.0, 0.0]);
    quadric.style = DrawStyle::Silhouette;
    log.line("silhouette.partial");
    log.partial(quadric, [0.0, 1.0], [3, 2], [10.0, 90.0]);
    log.line("silhouette.full");
    log.partial(quadric, [0.5, 1.0], [3, 2], [10.0, 360.0]);
    quadric.style = DrawStyle::Fill;
    quadric.textured = false;
    log.quiet = true;
    let mut at = 238;
    while at < 1100 {
        let mut row = format!("count 0x{at:08x}");
        let counted = |log: &mut Log, row: &mut String, draw: &dyn Fn(&mut Log)| {
            log.count = 0;
            draw(log);
            write!(row, " 0x{:08x}", log.count).unwrap();
        };
        counted(&mut log, &mut row, &|log| log.sphere(quadric, 1.0, at, 2));
        counted(&mut log, &mut row, &|log| log.sphere(quadric, 1.0, 3, at));
        counted(&mut log, &mut row, &|log| log.disk(quadric, [0.0, 1.0], [3, at]));
        counted(&mut log, &mut row, &|log| log.cylinder(quadric, [1.0, 1.0, 1.0], [3, at]));
        counted(&mut log, &mut row, &|log| log.cylinder(quadric, [1.0, 1.0, 1.0], [at, 1]));
        counted(&mut log, &mut row, &|log| log.disk(quadric, [0.0, 1.0], [at, 1]));
        log.line(&row);
        at = at * 2 + 1;
    }
    log.quiet = false;
    quadric.textured = true;
    for (index, style) in [DrawStyle::Fill, DrawStyle::Silhouette].into_iter().enumerate() {
        log.line(&format!("precision 0x{index:08x}"));
        quadric.style = style;
        log.sphere(quadric, 0.1, 7, 5);
        log.cylinder(quadric, [0.7, 0.3, 1.9], [7, 3]);
        log.cylinder(quadric, [1.0 / 3.0, 16_777_217.0, 1.0 / 7.0], [3, 1]);
        log.disk(quadric, [0.1, 1.3], [7, 3]);
        log.partial(quadric, [1.0 / 3.0, 2.0 / 3.0], [7, 3], [33.3, 77.7]);
        log.partial(quadric, [0.2, 0.9], [3, 1], [-100.1, -359.999_999_9]);
    }
    log.text
}

#[test]
fn windows_issues_the_same_calls() {
    let golden = include_str!("../../../guest/gluquadric.golden").replace("\r\n", "\n");
    let calls: String = golden.lines().skip_while(|line| *line != "defaults").take_while(|line| *line != "gluquadric: exit").map(|line| format!("{line}\n")).collect();
    let made = script();
    let differing = made.lines().zip(calls.lines()).position(|(made, windows)| made != windows);
    assert_eq!(differing, None, "{:?}", differing.map(|at| (made.lines().nth(at), calls.lines().nth(at))));
    assert_eq!(made.lines().count(), calls.lines().count());
}
