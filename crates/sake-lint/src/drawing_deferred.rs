//! 規則 `drawing-deferred`: Direct3D 9 の描く・消す・見せる道は、画素を塗らない。
//!
//! 描く命令は面 (`win::drawing::Drawing`) に溜め、アプリが画素を読むときに初めて塗る。見せた画面は命令の列のままホストへ渡り、GPU を
//! 持つホストが描く。描く呼び出しか Present の途中で一度でも塗ると、答えは変わらないのに、ホストに任せるはずの仕事を sake が毎回する。
//! 型は塗っていない画素を読むことを止める (欄は面のモジュールの中だけ)。ここは、塗る口をこの道から呼ばないことを確かめる。

use crate::{Repo, Report, Rule};

/// 描く・消す・見せる道のファイル。
const PATHS: [&str; 4] = ["crates/sake/src/win/d3d9/draw.rs", "crates/sake/src/win/d3d9/clear.rs", "crates/sake/src/win/d3d9/present.rs", "crates/sake/src/win/d3d9/needs.rs"];
/// 描いた画素を塗る口。
const PAINTING: [&str; 3] = [".into_pixels()", ".write(|", ".pixels()"];
/// 塗ってよい一つの所: 標本するテクスチャの、描く時の画素を取る。
const SOURCE: &str = "level.pixels.host_mut().ok_or(state(\"深度の画素のテクスチャ\"))?.pixels()";
/// ウィンドウの面が、見せた面を命令の列のまま持つ式。
const HUNG: &str = "Canvas::Hung(Box::new(drawing))";
/// ウィンドウの面のファイル。
const CANVAS: &str = "crates/sake/src/win/user32/canvas.rs";

fn drawing_deferred(repo: &Repo, report: &mut Report) {
    for path in PATHS {
        for (index, line) in repo.text(path).lines().enumerate() {
            if !line.contains(SOURCE) && PAINTING.iter().any(|painting| line.contains(painting)) {
                report.add(path, index.saturating_add(1), "描く・消す・見せる途中で面の画素を塗る。命令を溜め (Drawing::add・fill)、画素はアプリが読むときに塗る");
            }
        }
    }
    if !repo.text(CANVAS).contains(HUNG) {
        report.add(CANVAS, 1, format!("ウィンドウの面が、見せた面を `{HUNG}` で命令の列のまま持たない (見せるたびに塗る)"));
    }
}

/// 規則 drawing-deferred と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "drawing-deferred",
    kind: crate::Kind::Structure,
    about: "Direct3D 9 の描く・消す・見せる道は命令を溜めるだけで、画素を塗らない",
    check: drawing_deferred,
    breaks: &[
        // 見せる前に塗る。
        |repo| repo.edit(PATHS[2], |text| text.replacen("let shown = drawing.shown();", "let shown = drawing.shown();\n    let painted = shown.clone().into_pixels();", 1)),
        // 描くたびに塗る。
        |repo| repo.edit(PATHS[0], |text| text.replacen("            drawing.add(", "            drawing.write(|pixels| pixels.len());\n            drawing.add(", 1)),
        // ウィンドウの面へ塗ってから置く。
        |repo| repo.edit(CANVAS, |text| text.replacen(HUNG, "Canvas::Painted(drawing.into_pixels())", 1)),
    ],
};
