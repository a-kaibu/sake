//! フレームグラフ: 記録を一つの HTML (外のファイルを読まない) にする。
//!
//! 上が根の連なり (icicle) で、幅が選んだ値 (時間・命令・確保・回数) の割合。枠を押すとその枠を
//! 全幅にし、検索した名前の枠を印して、その含む値の合計を出す。色は枠の種類 (段・API・kome・
//! ゲスト・入口) で分ける。

use core::fmt::Write as _;
use std::collections::BTreeMap;

use sake_meter::profile::Profile;

use crate::report::{Weight, notes};

/// 木の節 (同じ連なりの行を一つにまとめたもの)。
#[derive(Debug, Default)]
struct Node {
    /// 自分だけの値 ([`Weight::ALL`] の順)。
    own: [u64; 5],
    children: BTreeMap<String, Node>,
}

impl Node {
    /// 含む値 ([`Weight::ALL`] の順)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 自分と全ての子孫の自分だけの値の和 (上は飽和)
    fn total(&self) -> [u64; 5] {
        let mut sum = self.own;
        for child in self.children.values() {
            for (slot, value) in sum.iter_mut().zip(child.total()) {
                *slot = slot.saturating_add(value);
            }
        }
        sum
    }

    /// JSON (`{"n":名前,"v":[含む値],"c":[子]}`) を `out` に書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 名前 `name` と含む値と子 (名前の順) の JSON を `out` の後に書く
    /// - 変える: out
    fn json(&self, name: &str, out: &mut String) {
        let values: Vec<String> = self.total().iter().map(u64::to_string).collect();
        let _ = write!(out, "{{\"n\":{},\"v\":[{}],\"c\":[", quote(name), values.join(","));
        for (index, (child_name, child)) in self.children.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            child.json(child_name, out);
        }
        out.push_str("]}");
    }
}

/// JSON の文字列にする (HTML の script の中に置けるよう `<` も逃がす)。
///
/// # 契約
/// - 前: なし
/// - 後: 引用符・逆斜線・制御文字・`<`・`>`・`&` を `\u` で逃がした JSON の文字列 @test(the_flame_graph_holds_every_frame_and_no_raw_markup)
#[must_use]
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' | '<' | '>' | '&' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// HTML の文に置く (`&`・`<`・`>` を逃がす)。
///
/// # 契約
/// - 前: なし
/// - 後: `&`・`<`・`>` を実体参照にした文 @test(the_flame_graph_holds_every_frame_and_no_raw_markup)
#[must_use]
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 記録の木の JSON。
///
/// # 契約
/// - 前: なし
/// - 後: 行を連なりでまとめた木 (根の名前は「全体」) の JSON。各節は含む値を Weight::ALL の順に持つ @test(the_flame_graph_holds_every_frame_and_no_raw_markup)
#[must_use]
pub fn tree_json(profile: &Profile) -> String {
    let mut root = Node::default();
    for row in &profile.rows {
        let mut node = &mut root;
        for name in &row.stack {
            node = node.children.entry(name.clone()).or_default();
        }
        for (slot, weight) in node.own.iter_mut().zip(Weight::ALL) {
            *slot = slot.saturating_add(weight.of(row));
        }
    }
    let mut out = String::new();
    root.json("全体", &mut out);
    out
}

/// 記録 `profile` のフレームグラフの HTML。`title` は題。
///
/// # 契約
/// - 前: なし
/// - 後: 外のファイルを読まない一つの HTML: 題、全体についての注意、値の選び (時間・命令・確保・回数)、検索、記録の木の JSON と、それを描く script @test(the_flame_graph_holds_every_frame_and_no_raw_markup)
#[must_use]
pub fn html(profile: &Profile, title: &str) -> String {
    let weights: Vec<String> = Weight::ALL.iter().map(|weight| quote(weight.name())).collect();
    fill(PAGE, &[("@TITLE@", &escape(title)), ("@NOTES@", &escape(&notes(profile))), ("@WEIGHTS@", &weights.join(",")), ("@TREE@", &tree_json(profile))])
}

/// 型紙 `template` の印を一度だけ前から読んで置き換える。置いた値の中の印の形の文は置き換えない。
///
/// # 契約
/// - 前: なし
/// - 後: `template` の中の `marks` の各印 (最初に合ったもの) を値にした文。値の中の文はそのまま @test(filling_a_template_leaves_marks_inside_values_alone)
#[must_use]
pub fn fill(template: &str, marks: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find('@') {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        match marks.iter().find(|(mark, _)| after.starts_with(mark)) {
            Some((mark, value)) => {
                out.push_str(value);
                rest = after.get(mark.len()..).unwrap_or("");
            }
            None => {
                out.push('@');
                rest = after.get(1..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}

/// ページの型紙。`@TITLE@`・`@NOTES@`・`@WEIGHTS@`・`@TREE@` を置き換える。
const PAGE: &str = r##"<!doctype html>
<html lang="ja">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>@TITLE@</title>
<style>
:root { --bg: #ffffff; --fg: #1d1d1f; --muted: #6e6e73; --line: #d2d2d7; --hit: #ffe14d; --phase: #7aa7e0; --api: #f0a35e; --kome: #73c08a; --guest: #e07a7a; --gate: #b48fdc; --other: #b0b0b0; }
@media (prefers-color-scheme: dark) { :root { --bg: #161618; --fg: #f2f2f7; --muted: #a1a1a6; --line: #3a3a3c; --hit: #c9a400; --phase: #3f6aa6; --api: #b06a2c; --kome: #3d8a56; --guest: #a84646; --gate: #7a56a8; --other: #5a5a5e; } }
body { margin: 0; padding: 16px; background: var(--bg); color: var(--fg); font: 13px/1.4 system-ui, sans-serif; }
h1 { font-size: 18px; margin: 0 0 8px; }
pre { color: var(--muted); margin: 0 0 8px; white-space: pre-wrap; }
.bar { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; margin-bottom: 8px; }
.bar input { flex: 1 1 200px; min-width: 0; }
#graph { position: relative; width: 100%; overflow: hidden; border-top: 1px solid var(--line); }
.f { position: absolute; height: 17px; box-sizing: border-box; border: 1px solid var(--bg); overflow: hidden; white-space: nowrap; font-size: 11px; line-height: 15px; padding: 0 3px; cursor: pointer; color: #111; }
.f.hit { background: var(--hit) !important; }
#tip { position: fixed; pointer-events: none; background: var(--bg); color: var(--fg); border: 1px solid var(--line); padding: 4px 6px; display: none; max-width: 80vw; }
#status { color: var(--muted); }
</style>
</head>
<body>
<h1>@TITLE@</h1>
<pre>@NOTES@</pre>
<div class="bar">
<label>値 <select id="weight"></select></label>
<input id="search" placeholder="枠の名前で探す (正規表現)">
<button id="reset">全体に戻す</button>
<span id="status"></span>
</div>
<div id="graph"></div>
<div id="tip"></div>
<script>
const WEIGHTS = [@WEIGHTS@];
const TREE = @TREE@;
const ROW = 17;
let weight = 0, focus = TREE, pattern = null;
const select = document.getElementById("weight");
WEIGHTS.forEach((name, index) => { const option = document.createElement("option"); option.value = index; option.textContent = name; select.appendChild(option); });
const graph = document.getElementById("graph"), tip = document.getElementById("tip"), status = document.getElementById("status");
function color(name) {
  if (name.startsWith("[段]")) return "var(--phase)";
  if (name.startsWith("[API]")) return "var(--api)";
  if (name.startsWith("[kome]")) return "var(--kome)";
  if (name.startsWith("[ゲスト]")) return "var(--guest)";
  if (name.startsWith("[入口]")) return "var(--gate)";
  return "var(--other)";
}
function show(value) {
  const name = WEIGHTS[weight];
  if (name === "time") return (value / 1e6).toFixed(3) + " ms";
  if (name === "bytes") return (value / 1024).toFixed(1) + " KiB";
  return String(value);
}
function path(node, target, trail) {
  if (node === target) return trail.concat([node]);
  for (const child of node.c) { const found = path(child, target, trail.concat([node])); if (found) return found; }
  return null;
}
function render() {
  graph.innerHTML = "";
  const width = graph.clientWidth;
  const ancestors = path(TREE, focus, []) || [TREE];
  const whole = focus.v[weight] || 1;
  let depth = 0, matched = 0;
  const place = (node, x, w, level) => {
    if (w < 1) return;
    const box = document.createElement("div");
    box.className = "f";
    box.style.left = x + "px"; box.style.width = w + "px"; box.style.top = (level * ROW) + "px";
    box.style.background = color(node.n);
    box.textContent = node.n;
    if (pattern && pattern.test(node.n)) { box.classList.add("hit"); }
    box.onclick = () => { focus = node; render(); };
    box.onmousemove = (event) => {
      tip.style.display = "block"; tip.style.left = (event.clientX + 12) + "px"; tip.style.top = (event.clientY + 12) + "px";
      tip.textContent = node.n + "  " + show(node.v[weight]) + " (表示中の " + (100 * node.v[weight] / whole).toFixed(1) + "%、全体の " + (100 * node.v[weight] / (TREE.v[weight] || 1)).toFixed(1) + "%)";
    };
    box.onmouseleave = () => { tip.style.display = "none"; };
    graph.appendChild(box);
    depth = Math.max(depth, level + 1);
    let at = x;
    const total = node.v[weight] || 1;
    for (const child of [...node.c].sort((a, b) => b.v[weight] - a.v[weight])) {
      const cw = w * child.v[weight] / total;
      place(child, at, cw, level + 1);
      at += cw;
    }
  };
  ancestors.slice(0, -1).forEach((node, level) => place({ n: node.n, v: node.v, c: [] }, 0, width, level));
  place(focus, 0, width, ancestors.length - 1);
  graph.style.height = (depth * ROW + ROW) + "px";
  if (pattern) {
    const sum = (node) => pattern.test(node.n) ? node.v[weight] : node.c.reduce((acc, child) => acc + sum(child), 0);
    matched = sum(focus);
    status.textContent = "一致 " + show(matched) + " (" + (100 * matched / whole).toFixed(1) + "%)";
  } else { status.textContent = ""; }
}
select.onchange = () => { weight = Number(select.value); render(); };
document.getElementById("search").oninput = (event) => { try { pattern = event.target.value ? new RegExp(event.target.value) : null; } catch (error) { pattern = null; } render(); };
document.getElementById("reset").onclick = () => { focus = TREE; render(); };
window.onresize = render;
render();
</script>
</body>
</html>
"##;
