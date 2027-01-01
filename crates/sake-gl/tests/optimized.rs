//! 最適化した build でだけ出る誤りの試験。LTO を切った release では、滑らかな三角形が一つ丸ごと描かれなかった
//! (`shape::smooth::by_row` を呼び手に埋め込むと、自動のベクトル化が角の並べ替えを壊した)。CI は release の LTO を切って走らせる。

use sake_geom::Size;
use sake_gl::command::Command;
use sake_gl::context::Context;
use sake_gl::enable::Cap;
use sake_gl::format::Number;
use sake_gl::frame::{Frame, Plane};
use sake_gl::matrix::Planes;
use sake_gl::shared::Shared;

#[test]
fn a_smooth_triangle_is_drawn_after_optimization() {
    let format = Number::new(15).unwrap().format();
    let size = Size { width: 16, height: 16 };
    let mut context = Context::new(format, size);
    let projection = Planes { left: 0.0, right: 16.0, bottom: 0.0, top: 16.0, near: -1.0, far: 1.0 };
    let set_up = [Command::MatrixMode(0x1701), Command::Ortho(projection), Command::MatrixMode(0x1700), Command::Enable(Cap::Dither.word(), false), Command::Enable(Cap::PolygonSmooth.word(), true), Command::Color([200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0, 1.0]), Command::Begin(4)];
    for command in set_up.into_iter().chain([[1.25, 1.5], [7.75, 1.5], [7.75, 6.25]].map(|[x, y]| Command::Vertex([x, y, 0.0, 1.0]))) {
        context.apply(&mut Shared::default(), &command).unwrap();
    }
    let mut frame = Frame::new(format, size);
    let (primitive, vertices) = context.end().unwrap();
    context.draw(&Shared::default(), &mut frame, primitive, &vertices);
    let lit = [0, 1, 2, 3, 4, 5, 6, 7].map(|y| frame.line(Plane::Front, y)[..9].iter().filter(|pixel| **pixel != 0).count());
    assert_eq!(lit, [0, 7, 6, 5, 4, 2, 1, 0]);
}
