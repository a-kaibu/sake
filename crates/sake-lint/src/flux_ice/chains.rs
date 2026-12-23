//! Flux が止まった、繰り返しの続け方と、入れ直しの形 (体験版 2037 の PR の flux の失敗)。
//!
//! - スライスの繰り返しに、組の形の閉包の filter と組の形の閉包の map を一つの行で続ける
//!   (`edges.iter().enumerate().filter(|(_, (root, _))| *root).map(|(index, _)| index)`): flux-infer の projections.rs が
//!   「impossible case reached」で止まった (根の DLL を選ぶ、kernel32/dynamic/leave.rs)。`Option` の filter と map、
//!   キーだけの繰り返し (`keys()`) は止まらない。for 文と if で集める。zip で組にした並びも同じ (d3dcompiler/disassemble/instruction.rs)。
//! - スライスの繰り返しに、閉包の filter と、閉包の filter_map か写し (copied・cloned) を一つの行で続ける
//!   (`chunks.iter().filter(|chunk| chunk.tag != tag).filter_map(|chunk| ..)`、`.filter(|chunk| ..).copied().collect()`): 同じく
//!   projections.rs が止まった (シェーダーの入れ物に残す区画を選ぶ、d3dcompiler/api.rs)。for 文と if で集める。
//! - 組の形の閉包の filter で束ねた繰り返しに、組の形の閉包の map を続ける (`let sizes = ...filter(|([known, ..], _)| ..);` と
//!   `sizes.map(|([_, size, ..], _)| *size).max()`): 同じく projections.rs が止まった (形式の大きさ、msacm32/suggest.rs)。
//!   一つの filter_map で書く。
//! - スライスの繰り返しに、一つの名前を取る閉包の filter と map を一つの行で続ける
//!   (`self.tags.iter().filter(|known| ..).map(|known| known.size).max()`): 同じく projections.rs が止まった (アプリが足した
//!   駆動部の最も大きい形式、msacm32/own.rs)。一つの filter_map で書く。
//! - `Option` の並びを平らにして写す (`edges.get(at).into_iter().flatten().copied()`): 同じく projections.rs が止まった
//!   (import を幅優先で辿る、modules.rs)。`if let` と for 文で積む。
//! - 借りた繰り返しの初めの幾つかを filter して続ける (`units.by_ref().take(lacking).filter(|unit| ..).count()`): 同じく projections.rs
//!   が止まった (Base64 の詰め物を数える、crypt32/base64.rs)。残りの数を持つ for 文で数える。
//! - 閉包で分けたスライスの部分に番号を付ける (`inner.split(|unit| ..).enumerate()`): 同じく projections.rs が止まった (名札の順、
//!   dnsapi/names.rs)。番号を付けずに、初めかどうかの印を変数で持つ。
//! - 二重の繰り返しの中で、`?` で抜けるメソッドの答えを変数へ入れ直す (`last = self.number_after(needed, last)?;`):
//!   flux-infer の infer.rs が「impossible case reached」で止まった (DLL に番号をつける、modules.rs)。一重の繰り返しなら
//!   止まらない (seh/unwind.rs)。次の対象を探す関数と、つける一重の繰り返しに分ける。
//! - 座標の組から構造体を返す総称の閉包を取る (`fn plot<F: Fn(i32, i32) -> Rgb>(..)`): 制約を解く段が「Cannot unify」で
//!   止まった (点の並びを描く、gdi32/control.rs)。色の並びを渡す。整数や組を返す閉包は止まらない。
//! - 配列の `Option` を返す総称の閉包を取る (`fn combine<F: Fn([u8; 4], [u8; 4]) -> Option<[u8; 4]>>(..)`): 同じく「Cannot unify」で
//!   止まった (AlphaBlend と TransparentBlt の画素の合わせ方、gdi32/draw/blend.rs)。合わせ方を列挙にして、方法で合わせる。
//! - 列挙の中の空のスライスを型紙で分ける (`if let Depths::Table([]) = depths {`): flux-refineck の type_env.rs が
//!   「unexpected type with free vars」で止まった (GetNearestColor の色表、gdi32/syspalette.rs)。match で出して is_empty で確かめる。
//! - 欄の `Some` を分けた後、無いときに同じ欄へ入れる: `let wake = if let Some(wake) = lock.wake { wake } else { .. lock.wake = .. }` は
//!   「error jumping to join point」、`if let Some(wake) = self.kernel32.loader.lock.wake { return .. }` の後の
//!   `self.kernel32.loader.lock.wake = ..` は「assignment might be unsafe」で止まった (ローダの錠の合図、
//!   kernel32/dynamic/lock.rs)。欄を変数へ写してから分ける。
//! - 借りた先を分ける match の腕の中で、同じ借りた先へ入れる (`match *slot { Some((seen, value)) if seen == *raw => value,
//!   Some(_) | None => { .. *slot = Some((*raw, value)); value } }`): 同じく「error jumping to join point」で止まった (画素の行の
//!   覚えた色、gdi32/draw/pixel.rs)。写した値を if で分け、入れるのは分けた後にする。
//! - スライスを閉包で続く並びに分けて回す (`for run in colors.chunk_by(|a, b| ..)`): projections.rs が「impossible case reached」で止まった
//!   (16 ビットの色の散らし方、gdiplus/paint/sixteen.rs、PR #275)。先頭と続く数から、残りのスライスを進める。
//!   鍵を比べてから map で写す形 (gdi32/draw/rows.rs) は止まらない。
//! - 欄の `Some` を、次の行の条件と一緒に分けた後に同じ欄へ入れる (`if let Some((key, answer)) = self.last` と `&& key == ..` の後の
//!   `self.last = ..`): 「error jumping to join point」で止まった (前の画素の答え、gdiplus/paint/mix.rs、PR #275)。欄を変数へ写す。
//! - スライスを閉包で区切りごとに分ける (`place.split_inclusive(|&unit| is_slash(unit))`): projections.rs が
//!   「impossible case reached」で止まった (PR #237 の flux の失敗、shlwapi/url/rules.rs)。位置を進める while で切り出す。
//! - 文字列の単位の後に、スライスの写しを続けて集める (`scheme.encode_utf16().chain(url.iter().skip(skip).copied())`): 同じ所が
//!   「cannot infer substitution」で止まった (同じ PR、shlwapi/url.rs)。集めた列に extend_from_slice で足す。
//! - 並びの並びを平らにして、要素の持つ並びへさらに広げる (`read.iter().flatten().flat_map(|family| &family.fonts).filter(..)`):
//!   projections.rs が「impossible case reached」で止まった (書体のファイルの実体の数、build/dwfonts.rs、PR #316)。入れ子の for 文で回す。
//! - 繰り返しの中で、`?` で抜ける欄を持つ構造体を Some にして変数へ入れ直す (`table = Some(Reader { bytes: cmap.bytes.get(start..)? });`):
//!   infer.rs が「impossible case reached」で止まった (cmap の表を探す、gdi32/text/design.rs、PR #316)。見つけた所で返す関数に分ける。
//! - 繰り返しを filter で二度続けて絞る (`w.children.iter().filter(visible).filter(|child| ..)`): projections.rs が
//!   「impossible case reached」で止まった (フォームと一緒に見える子、user32/form.rs)。for 文と if で書く。
//! - 閉包の take_while の後に last を続ける (`stops.iter().skip(next).take_while(|stop| near(stop.at, one)).last()`): 同じ所で
//!   止まった (同じ位置に続く最後の色、d2d1/ramp.rs、PR #315)。`count` なら止まらない。次の一つを見る while let で進める。
//! - 表から取り除いた組 (`askers.extract_if(.., |_, asker| ..)`) に組の形の閉包の map を続ける: projections.rs が
//!   「impossible case reached」で止まった (終わったスレッドの呼び出し、kernel32/pipe.rs、PR #377)。for 文で集めて retain で除く。
//! - スライスを閉包で分けた部分を map で写す (`text.split(|unit| ..).map(<[u16]>::to_vec)`): 同じ所で止まった
//!   (パイプの名前の部分、kernel32/pipe/names.rs、PR #377)。部分を積む for 文で分ける。

use crate::{Repo, Report};

/// 一つの行だけで決まる形の、止まる理由。
///
/// # 契約
/// - 後: 止まる形の行なら、その理由
fn chained(line: &str) -> Option<&'static str> {
    if line.split_once(".take_while(|").is_some_and(|(_, rest)| rest.contains(").last()")) {
        return Some("閉包の take_while の後に last を続けると Flux が ICE で止まる (projections.rs の impossible case reached。次の一つを見る while let で進める)");
    }
    let filtered = [".iter().filter(|(", ".enumerate().filter(|(", ").filter(|&("].iter().find_map(|mark| line.split_once(mark));
    if filtered.is_some_and(|(_, rest)| rest.contains(".map(|(")) {
        return Some("組の形の閉包の filter の後に組の形の閉包の map を続けると Flux が ICE で止まる (impossible case reached。for 文と if で集める)");
    }
    let kept = line.split_once(".iter().filter(|").map(|(_, rest)| rest);
    if kept.is_some_and(|rest| [").filter_map(|", ").copied()", ").cloned()"].iter().any(|mark| rest.contains(mark))) {
        return Some("スライスの閉包の filter の後に閉包の filter_map か写しを続けると Flux が ICE で止まる (impossible case reached。for 文と if で集める)");
    }
    if line.contains(".into_iter().flatten().copied()") {
        return Some("Option の並びを平らにして写すと Flux が ICE で止まる (impossible case reached。if let と for 文で積む)");
    }
    if line.split_once(".by_ref().take(").is_some_and(|(_, rest)| rest.contains(".filter(|")) {
        return Some("借りた繰り返しの take の後に閉包の filter を続けると Flux が ICE で止まる (impossible case reached。残りの数を持つ for 文で数える)");
    }
    if line.split_once(".split(|").is_some_and(|(_, rest)| rest.contains(").enumerate()")) {
        return Some("閉包で分けたスライスの部分に番号を付けると Flux が ICE で止まる (impossible case reached。初めかどうかの印を変数で持つ)");
    }
    if line.split_once(".split(|").is_some_and(|(_, rest)| rest.contains(").map(")) {
        return Some("閉包で分けたスライスの部分を map で写すと Flux が ICE で止まる (impossible case reached。部分を積む for 文で分ける)");
    }
    if line.trim_start().starts_with("for ") && line.contains(".chunk_by(|") {
        return Some("スライスを閉包で続く並びに分けて回すと Flux が ICE で止まる (impossible case reached。先頭と続く数から残りのスライスを進める)");
    }
    if line.split_once(".extract_if(").is_some_and(|(_, rest)| rest.contains(").map(|(")) {
        return Some("表から取り除いた組に組の形の閉包の map を続けると Flux が ICE で止まる (impossible case reached。for 文で集めて retain で除く)");
    }
    if line.contains(".split_inclusive(|") {
        return Some("スライスを閉包で区切りごとに分けると Flux が ICE で止まる (impossible case reached。位置を進める while で切り出す)");
    }
    if line.split_once(".encode_utf16().chain(").is_some_and(|(_, rest)| rest.contains(".copied()")) {
        return Some("文字列の単位の後にスライスの写しを続けると Flux が止まる (cannot infer substitution。extend_from_slice で足す)");
    }
    if line.contains(".flatten().flat_map(|") {
        return Some("並びの並びを平らにして、さらに閉包で広げると Flux が ICE で止まる (impossible case reached。入れ子の for 文で回す)");
    }
    let kept = line.trim_start().split_once(" = Some(").filter(|(name, _)| variable(name));
    if kept.is_some_and(|(_, rest)| rest.bytes().next().is_some_and(|byte| byte.is_ascii_uppercase()) && rest.contains(" { ") && rest.contains(")?")) {
        return Some("`?` で抜ける欄を持つ構造体を Some にして変数へ入れ直すと Flux が ICE で止まる (impossible case reached。見つけた所で返す関数に分ける)");
    }
    if filtered_twice(line) {
        return Some("繰り返しを filter で二度続けて絞ると Flux が ICE で止まる (impossible case reached。for 文と if で書く)");
    }
    let returned = line.split_once(": Fn(i32, i32) -> ").and_then(|(_, rest)| rest.bytes().next());
    if returned.is_some_and(|byte| byte.is_ascii_uppercase()) {
        return Some("座標から構造体を返す総称の閉包を取ると Flux が制約を解く段で止まる (Cannot unify。値の並びを渡す)");
    }
    if line.split_once(": Fn(").and_then(|(_, rest)| after_arguments(rest)).is_some_and(|answer| answer.starts_with(" -> Option<[")) {
        return Some("配列の Option を返す総称の閉包を取ると Flux が制約を解く段で止まる (Cannot unify。合わせ方を列挙にして方法で合わせる)");
    }
    if line.split_once("if let ").is_some_and(|(_, rest)| rest.contains("([]) = ")) {
        return Some("列挙の中の空のスライスを型紙で分けると Flux が ICE で止まる (unexpected type with free vars。match で出して is_empty で確かめる)");
    }
    None
}

/// 引数の並びの始まりの `(` の後ろ `rest` の、対になる `)` より後ろ。
///
/// # 契約
/// - 拒む: 対になる `)` が無ければ `None`
/// - 後: 中の括弧の組を飛ばした後ろ
fn after_arguments(rest: &str) -> Option<&str> {
    let mut depth = 1_usize;
    for (at, byte) in rest.bytes().enumerate() {
        match byte {
            b'(' => depth = depth.saturating_add(1),
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return rest.get(at.saturating_add(1)..);
        }
    }
    None
}

/// 繰り返しの filter のすぐ後に filter を続ける行か。
///
/// # 契約
/// - 後: 「.iter()」の後にある「.filter(」の、対になる括弧のすぐ後が「.filter(」か
fn filtered_twice(line: &str) -> bool {
    let Some((_, chain)) = line.split_once(".iter()") else { return false };
    chain.match_indices(".filter(").any(|(at, mark)| {
        let mut open = 1_usize;
        let rest = chain.get(at.saturating_add(mark.len())..).unwrap_or("");
        let closing = rest.char_indices().find_map(|(at, letter)| {
            match letter {
                '(' => open = open.saturating_add(1),
                ')' => open = open.saturating_sub(1),
                _ => {}
            }
            (open == 0).then_some(at)
        });
        closing.and_then(|at| rest.get(at..)).is_some_and(|after| after.starts_with(").filter("))
    })
}

/// 行の字下げの幅。
fn indent(line: &str) -> usize {
    line.len().saturating_sub(line.trim_start().len())
}

/// 関数の始まりの行か。
pub(super) fn starts_function(line: &str) -> bool {
    let body = line.trim_start();
    !body.starts_with("//") && (body.starts_with("fn ") || body.contains(" fn "))
}

/// 小文字の変数の名前か。
pub(super) fn variable(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// 行 `at` を包む行の頭の並び (内側から、関数の始まりの手前まで)。
///
/// # 契約
/// - 後: `at` より上の、字下げが順に浅くなる行の、字下げを除いた中身
pub(super) fn enclosing<'a>(lines: &[&'a str], at: usize) -> Vec<&'a str> {
    let mut depth = lines.get(at).map_or(0, |line| indent(line));
    let mut found = Vec::new();
    for outer in lines.iter().take(at).rev().filter(|outer| !outer.trim().is_empty()) {
        if indent(outer) >= depth {
            continue;
        }
        depth = indent(outer);
        if starts_function(outer) {
            break;
        }
        found.push(outer.trim_start());
    }
    found
}

/// 繰り返しの始まりの行か。
pub(super) fn starts_loop(body: &str) -> bool {
    ["for ", "while ", "loop {"].iter().any(|word| body.starts_with(word))
}

/// 二重より深い繰り返しの中で、`?` で抜けるメソッドの答えを変数へ入れ直す行の番号。
///
/// # 契約
/// - 後: 「名前 = self.」で始まり「)?;」で終わり、同じ関数の中で二つ以上の繰り返しの内側にある行の番号 (0 始まり)
fn reassigned_in_nested_loop(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((name, rest)) = line.trim().split_once(" = self.") else { continue };
        if variable(name) && rest.ends_with(")?;") && enclosing(lines, at).into_iter().filter(|body| starts_loop(body)).count() >= 2 {
            found.push(at);
        }
    }
    found
}

/// 欄の `Some` を分けた後、同じ関数の中で同じ欄へ入れる行の番号。
///
/// # 契約
/// - 後: 「let 名前 = if let Some(..) = 欄 {」か、次の行に条件の続く「if let Some(..) = 欄」か、`self` の欄か、`self` から三つより深い欄を分ける
///   「if let Some(..) = self.欄 {」の行のうち、
///   関数の終わりまでに「欄 = 」で始まる行があるものの番号 (0 始まり)
fn matched_then_assigned(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let body = line.trim();
        let bound = body.starts_with("let ") && body.contains(" = if let Some(");
        let Some((_, rest)) = body.split_once("if let Some(") else { continue };
        let Some((_, rest)) = rest.split_once(") = ") else { continue };
        let guarded = lines.get(at.saturating_add(1)).is_some_and(|next| next.trim_start().starts_with("&& "));
        let ending = if guarded { "" } else { " {" };
        let Some(field) = rest.strip_suffix(ending) else { continue };
        let steps = field.split('.').count();
        if steps < 2 || !field.split('.').all(variable) || !(bound || guarded || (field.starts_with("self.") && (steps == 2 || steps > 4))) {
            continue;
        }
        let write = format!("{field} = ");
        let rest = lines.iter().skip(at.saturating_add(1)).take_while(|next| !starts_function(next));
        if rest.map(|next| next.trim_start()).any(|next| next.starts_with(&write)) {
            found.push(at);
        }
    }
    found
}

/// 借りた先を分ける match の腕の中で、同じ借りた先へ入れる match の行の番号。
///
/// # 契約
/// - 後: 「match *名前 {」を含む行のうち、それより深い字下げの続く行に「*名前 = 」で始まるものがある行の番号 (0 始まり)
fn matched_then_written(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(name) = line.split_once("match *").and_then(|(_, rest)| rest.trim_end().strip_suffix(" {")) else { continue };
        if !variable(name) {
            continue;
        }
        let write = format!("*{name} = ");
        let arms = lines.iter().skip(at.saturating_add(1)).take_while(|next| next.trim().is_empty() || indent(next) > indent(line));
        if arms.map(|arm| arm.trim_start()).any(|arm| arm.starts_with(&write)) {
            found.push(at);
        }
    }
    found
}

/// 組の形の閉包の filter で束ねた名前 (`let sizes = rows.filter(|(tag, _)| ..);`) に、組の形の閉包の map を続ける行の位置。
///
/// # 契約
/// - 後: 該当する行の位置 (0 から) の並び
fn bound_then_mapped(lines: &[&str]) -> Vec<usize> {
    let mut names: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if starts_function(line) {
            names.clear();
        }
        if names.iter().any(|name| line.contains(&format!("{name}.map(|("))) {
            found.push(at);
        }
        let bound = line.trim_start().strip_prefix("let ").and_then(|rest| rest.split_once(" = "));
        // 繰り返しだけを見る。Option の filter と map は止まらない (user32/input/raw.rs)。
        if let Some((name, rest)) = bound.filter(|(name, rest)| variable(name) && rest.contains("iter()") && rest.contains(".filter(|(")) {
            names.extend(rest.ends_with(';').then_some(name));
        }
    }
    found
}

/// 閉包の filter の後に閉包の flat_map を続ける行の位置: 同じ行に続けるか、`let 名前 = ..filter(|` で束ねた名前に
/// `名前.flat_map(` を続ける。
///
/// # 契約
/// - 後: 該当する行の位置 (0 から) の並び
fn filtered_flat_maps(lines: &[&str]) -> Vec<usize> {
    let mut names: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let body = line.trim_start();
        if let Some((name, rest)) = body.strip_prefix("let ").and_then(|rest| rest.split_once(" = "))
            && rest.contains(".filter(|")
            && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            names.push(name);
        }
        let chained = line.split_once(".filter(|").is_some_and(|(_, rest)| rest.contains(".flat_map(|"));
        if chained || names.iter().any(|name| line.contains(&format!("{name}.flat_map(|"))) {
            found.push(at);
        }
    }
    found
}

/// `text` に、この部品の扱う止まる形が無い。
///
/// # 契約
/// - 後: 止まる形の行ごとに一つの違反を足す
/// - 変える: report
pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for (at, line) in lines.iter().enumerate() {
        if let Some(why) = chained(line) {
            report.add(path, at.saturating_add(1), why);
        }
    }
    for at in bound_then_mapped(lines) {
        report.add(path, at.saturating_add(1), "組の形の閉包の filter で束ねた繰り返しに組の形の閉包の map を続けると Flux が ICE で止まる (impossible case reached。filter_map で書く)");
    }
    for at in filtered_flat_maps(lines) {
        report.add(path, at.saturating_add(1), "閉包の filter の後に閉包の flat_map を続けると Flux が ICE で止まる (for 文と if で書く)");
    }
    for at in reassigned_in_nested_loop(lines) {
        report.add(path, at.saturating_add(1), "二重の繰り返しの中で `?` で抜けるメソッドの答えを変数へ入れ直すと Flux が ICE で止まる (impossible case reached。探す関数と一重の繰り返しに分ける)");
    }
    for at in matched_then_assigned(lines) {
        report.add(path, at.saturating_add(1), "欄の Some を分けた後に同じ欄へ入れると Flux が止まる (error jumping to join point か assignment might be unsafe。欄を変数へ写してから分ける)");
    }
    for at in matched_then_written(lines) {
        report.add(path, at.saturating_add(1), "借りた先を分ける match の腕の中で同じ借りた先へ入れると Flux が止まる (error jumping to join point。写した値を if で分け、入れるのは分けた後にする)");
    }
}

/// スライスの繰り返しに、一つの名前を取る閉包の filter と map を続ける行。cargo flux が見る所だけに使い、
/// ファイルの終わりの試験 (`#[cfg(test)]`) は見ない (clippy の `filter_map_bool_then` は、閉包で作る値なら filter と map を求める)。
///
/// # 契約
/// - 後: 続ける行ごとに一つの指摘 @test(each_shape_is_found_once)
/// - 変える: report
pub(super) fn chosen_then_mapped(path: &str, lines: &[&str], report: &mut Report) {
    for (at, line) in lines.iter().take_while(|line| **line != "#[cfg(test)]").enumerate() {
        if line.split_once(".iter().filter(|").is_some_and(|(_, rest)| !rest.starts_with('(') && rest.contains(").map(|")) {
            report.add(path, at.saturating_add(1), "スライスの繰り返しに閉包の filter と閉包の map を続けると Flux が ICE で止まる (impossible case reached。一つの filter_map で書く)");
        }
    }
}

const SELECTED: &str = "
fn broken(edges: &[(bool, u32)]) -> Vec<usize> {
    edges.iter().enumerate().filter(|(_, (root, _))| *root).map(|(index, _)| index).collect()
}
";

const PICKED: &str = "
fn broken(tags: &[u32], tag: u32) -> Vec<u32> {
    tags.iter().filter(|other| **other != tag).copied().collect()
}
";

const PARTED: &str = "
fn broken(text: &[u16]) -> Vec<Vec<u16>> {
    text.split(|unit| *unit == 47).map(<[u16]>::to_vec).collect()
}
";

const EXTRACTED: &str = "
fn broken(askers: &mut BTreeMap<u32, u32>, thread: u32) -> Vec<u32> {
    askers.extract_if(.., |_, asker| *asker == thread).map(|(ticket, _)| ticket).collect()
}
";

const LOOKED_UP: &str = "
fn broken(container: &Container, tag: u32) -> Vec<Chunk> {
    container.chunks.iter().filter(|chunk| chunk.tag != tag).filter_map(|chunk| container.find(&[chunk.tag])).collect()
}
";

const ZIPPED: &str = "
fn broken(token: u32) -> String {
    [1, 2].into_iter().zip(19..).filter(|&(_, bit)| token >> bit & 1 != 0).map(|(name, _)| name).collect()
}
";

const CHOSEN: &str = r"
fn broken(tags: &[(u32, u32)], tag: u32) -> Option<u32> {
    tags.iter().filter(|known| known.0 == tag).map(|known| known.1).max()
}
";

const BOUND: &str = "
fn broken(rows: &[(u32, u32)], tag: u32) -> Option<u32> {
    let sizes = rows.iter().filter(|(known, _)| *known == tag);
    sizes.map(|(_, size)| *size).max()
}
";

const FLATTENED: &str = "
fn broken(open: &mut Vec<usize>, edges: &[Vec<usize>], at: usize) {
    open.extend(edges.get(at).into_iter().flatten().copied());
}
";

const DIVIDED: &str = "
fn broken(place: &[u16]) -> usize {
    place.split_inclusive(|&unit| unit == 47).count()
}
";

const PREFIXED: &str = "
fn broken(scheme: &str, url: &[u16]) -> Vec<u16> {
    scheme.encode_utf16().chain(url.iter().skip(1).copied()).collect()
}
";

const COLOURED: &str = "
fn broken<F: Fn(i32, i32) -> Rgb>(pixel: F) -> Rgb {
    pixel(0, 0)
}
";

const COMBINED: &str = "
fn broken<F: Fn([u8; 4], [u8; 4]) -> Option<[u8; 4]>>(mix: F) -> Option<[u8; 4]> {
    mix([0; 4], [1; 4])
}
";

const EMPTIED: &str = "
fn broken(depths: Depths<'_>) -> bool {
    if let Depths::Table([]) = depths {
        return true;
    }
    false
}
";

const NUMBERED: &str = "
impl Broken {
    fn number(&mut self, rows: &[Vec<usize>]) -> Result<u32, End> {
        let mut last = 0;
        for row in rows {
            for at in row {
                last = self.number_after(*at, last)?;
            }
        }
        Ok(last)
    }
}
";

const JOINED: &str = "
fn broken(lock: &mut Lock, made: ObjectId) -> ObjectId {
    let wake = if let Some(wake) = lock.wake {
        wake
    } else {
        lock.wake = Some(made);
        made
    };
    wake
}
";

const DEEP: &str = "
impl Broken {
    fn wake(&mut self, made: ObjectId) -> ObjectId {
        if let Some(wake) = self.kernel32.loader.lock.wake {
            return wake;
        }
        self.kernel32.loader.lock.wake = Some(made);
        made
    }
}
";

const FATAL: &str = "
impl Reader {
    fn broken(&mut self, at: Place) -> Option<Place> {
        if let Some(place) = self.fatal {
            return Some(place);
        }
        self.fatal = Some(at);
        None
    }
}
";

const REMEMBERED: &str = "
fn broken(slot: &mut Option<(u32, u32)>, raw: u32) -> u32 {
    match *slot {
        Some((seen, value)) if seen == raw => value,
        Some(_) | None => {
            *slot = Some((raw, raw));
            raw
        }
    }
}
";

/// 閉包で分けた名札に番号を付ける形。
const SEPARATED: &str = "fn broken(name: &[u16]) -> usize {\n    let mut last = 0;\n    for (index, _) in name.split(|unit| *unit == DOT).enumerate() {\n        last = index;\n    }\n    last\n}\n";
/// 詰め物を数える形 (crypt32/base64.rs で止まった形)。
const COUNTED: &str = "
fn broken(rest: &[u8], lacking: usize) -> bool {
    let mut units = rest.iter();
    units.by_ref().take(lacking).filter(|unit| **unit == PADDING).count() == lacking
}
";

/// 自己試験: 根の DLL を、組の形の filter と map で選ぶ。
pub(super) fn selected(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/dynamic/leave.rs", SELECTED);
}

/// 自己試験: 形式の大きさを、一つの名前を取る filter と map で選ぶ。
pub(super) fn chosen(repo: &mut Repo) {
    repo.append("crates/sake/src/win/msacm32/suggest.rs", CHOSEN);
}

/// 自己試験: 形式の大きさを、組の形の filter で束ねてから map で写す。
pub(super) fn bound(repo: &mut Repo) {
    repo.append("crates/sake/src/win/msacm32/suggest.rs", BOUND);
}

/// 自己試験: 局所変数に置く値を、filter で束ねた繰り返しの flat_map で集める。
pub(super) fn filtered_flat_map(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier.rs", |text| {
        format!("{text}\nfn broken(block: &Block) -> usize {{\n    let forcing = block.effects.iter(){}effect| !effect.touches_xmm());\n    forcing{}effect| effect.operands()).count()\n}}\n", ".filter(|", ".flat_map(|")
    });
}

/// 自己試験: 式を続けられない位置を、分けた後に欄へ入れる (PR #242 の flux の失敗)。
pub(super) fn fatal(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/preprocess/condition.rs", FATAL);
}

/// 自己試験: 残す区画を、filter の写しで選ぶ (PR #242 の flux の失敗)。
pub(super) fn picked(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", PICKED);
}

/// 自己試験: 名前を区切りで分けて写す (PR #377 の flux の失敗)。
pub(super) fn parted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", PARTED);
}

/// 自己試験: 終わったスレッドの呼び出しを、表から取り除いて写す (PR #377 の flux の失敗)。
pub(super) fn extracted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", EXTRACTED);
}

/// 自己試験: 残す区画を、filter の後の filter_map で引き直す (PR #242 の flux の失敗)。
pub(super) fn looked_up(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", LOOKED_UP);
}

/// 自己試験: 立っているビットの要素を、ビットの番号と組にして選ぶ。
pub(super) fn zipped(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/disassemble/instruction.rs", ZIPPED);
}

/// 自己試験: 辿る DLL を、平らにして写して積む。
pub(super) fn flattened(repo: &mut Repo) {
    repo.append("crates/sake/src/win/modules.rs", FLATTENED);
}

/// 自己試験: 借りた繰り返しの初めの幾つかを、filter で選んで数える。
pub(super) fn counted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/crypt32/base64.rs", COUNTED);
}

/// 自己試験: 閉包で分けた名札に番号を付ける。
pub(super) fn separated(repo: &mut Repo) {
    repo.append("crates/sake/src/win/dnsapi/names.rs", SEPARATED);
}

/// 自己試験: 道筋を、閉包で区切りごとに分ける (PR #237 の flux の失敗)。
pub(super) fn divided(repo: &mut Repo) {
    repo.append("crates/sake/src/win/shlwapi/url/rules.rs", DIVIDED);
}

/// 自己試験: 始まりの文字列に、URL の写しを続けて集める (PR #237 の flux の失敗)。
pub(super) fn prefixed(repo: &mut Repo) {
    repo.append("crates/sake/src/win/shlwapi/url.rs", PREFIXED);
}

/// 自己試験: 点の色を総称の閉包で受け取る。
pub(super) fn coloured(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/control.rs", COLOURED);
}

/// 自己試験: 画素の合わせ方を総称の閉包で受け取る。
pub(super) fn combined(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/draw/blend.rs", COMBINED);
}

/// 自己試験: 空の色表を型紙で分ける。
pub(super) fn emptied(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/syspalette.rs", EMPTIED);
}

/// 自己試験: 二重の繰り返しの中で番号を入れ直す。
pub(super) fn numbered(repo: &mut Repo) {
    repo.append("crates/sake/src/win/modules.rs", NUMBERED);
}

/// 自己試験: 錠の合図を、無いときに同じ欄へ入れて束ねる。
pub(super) fn joined(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/dynamic/lock.rs", JOINED);
}

/// 自己試験: 深い欄の合図を分けた後に入れる。
pub(super) fn deep(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/dynamic/lock.rs", DEEP);
}

/// 自己試験: 覚えた画素の色を、分けた match の腕の中で入れ直す (PR #225 の flux の失敗)。
pub(super) fn remembered(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/draw/pixel.rs", REMEMBERED);
}

const RUNS: &str = "
fn broken(colors: &[u32]) -> usize {
    let mut count = 0;
    for run in colors.chunk_by(|a, b| a == b) {
        count += run.len();
    }
    count
}
";

const GUARDED: &str = "
impl Broken {
    fn over(&mut self, value: u64) -> u64 {
        if let Some((key, answer)) = self.last
            && key == value
        {
            return answer;
        }
        self.last = Some((value, value));
        value
    }
}
";

const TWICE: &str = "
fn broken(window: &Window, visible: impl Fn(&&Hwnd) -> bool) -> usize {
    window.children.iter().filter(visible).filter(|child| child.0 != 0).count()
}
";

/// 自己試験: 見える子を、二度続けて絞る。
pub(super) fn twice(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/form.rs", TWICE);
}

/// 自己試験: 続く同じ色を、閉包で分ける。
pub(super) fn runs(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdiplus/paint/sixteen.rs", RUNS);
}

/// 自己試験: 前の画素の答えを、次の行の条件と分けた後に入れ直す。
pub(super) fn guarded(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdiplus/paint/mix.rs", GUARDED);
}

#[cfg(test)]
mod tests {
    use super::{BOUND, CHOSEN, COLOURED, COMBINED, COUNTED, DEEP, DIVIDED, EMPTIED, EXTRACTED, FATAL, FLATTENED, GUARDED, JOINED, LOOKED_UP, NUMBERED, PARTED, PICKED, PREFIXED, REMEMBERED, RUNS, SELECTED, TWICE, ZIPPED, check, chosen_then_mapped};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-ice");
        let lines = text.lines().collect::<Vec<_>>();
        check("sample.rs", &lines, &mut report);
        chosen_then_mapped("sample.rs", &lines, &mut report);
        report.findings.len()
    }

    #[test]
    fn each_shape_is_found_once() {
        for text in [SELECTED, CHOSEN, BOUND, FATAL, PICKED, PARTED, EXTRACTED, LOOKED_UP, FLATTENED, COLOURED, COMBINED, EMPTIED, COUNTED, NUMBERED, JOINED, DEEP, REMEMBERED, DIVIDED, PREFIXED, RUNS, GUARDED, TWICE, ZIPPED] {
            assert_eq!(count(text), 1, "{text}");
        }
    }

    #[test]
    fn shapes_flux_accepts_are_left_alone() {
        // Option を二つ絞る形、間に別の段を挟む形。
        assert_eq!(count("(from.width().filter(|wide| *wide > 0)?, from.height().filter(|high| *high > 0)?)"), 0);
        assert_eq!(count(&TWICE.replace(").filter(|", ").map(|child| child).filter(|")), 0);
        assert_eq!(count("face.cmap.get(at).filter(|(have, _)| *have == code).map(|(_, glyph)| *glyph)"), 0);
        // 一つの filter_map、別の関数の同じ名前。
        assert_eq!(count("let sizes = rows.iter().filter_map(|(known, size)| (*known == tag).then_some(*size));\nsizes.map(|(size)| size)"), 0);
        assert_eq!(count(&BOUND.replace("rows.iter()", "front")), 0);
        assert_eq!(count(&BOUND.replace("    sizes.map", "}\nfn after(sizes: Option<(u32, u32)>) {\n    sizes.map")), 0);
        assert_eq!(count(&COLOURED.replace("-> Rgb>", "-> u64>")), 0);
        // 整数の Option を返す閉包、中身を束ねる型紙。
        assert_eq!(count(&COMBINED.replace("-> Option<[u8; 4]>", "-> Option<u32>")), 0);
        // 配列の Option を答えるのは関数で、閉包は配列を答える形 (fixed3d/segment.rs)。
        assert_eq!(count(&COMBINED.replacen("-> Option<[u8; 4]>", "-> [u8; 4]", 1)), 0);
        assert_eq!(count(&EMPTIED.replace("([])", "(_)")), 0);
        assert_eq!(count(&PICKED.replace(").copied().collect", ").count")), 0);
        assert_eq!(count("rows.iter().filter_map(|row| row.get(0).copied()).collect()"), 0);
        // cargo flux が見ない、同じファイルの試験。
        assert_eq!(count(&format!("#[cfg(test)]\nmod tests {{{CHOSEN}}}")), 0);
        // 文字列を分ける形、終わりの 0 だけを続ける形。
        assert_eq!(count("rest.split_inclusive('\\n')"), 0);
        assert_eq!(count("text.encode_utf16().chain(core::iter::once(0)).collect()"), 0);
        // 一重の繰り返し、別の関数の繰り返し。
        assert_eq!(count(&NUMBERED.replace("for row in rows {", "if let Some(row) = rows.first() {")), 0);
        assert_eq!(count(&format!("{}{}", "fn before() {\n    for a in b {\n    }\n}\n", NUMBERED.replace("for at in row {", "if let Some(at) = row.first() {"))), 0);
        // 変数へ写してから分ける形、別の欄へ入れる形、浅い欄。
        assert_eq!(count(&DEEP.replace("if let Some(wake) = self.kernel32.loader.lock.wake {", "let known = self.kernel32.loader.lock.wake;\n        if let Some(wake) = known {")), 0);
        assert_eq!(count("lengths.chunk_by(|a, b| a == b).map(|run| run.len()).collect()"), 0);
        assert_eq!(count(&GUARDED.replace("= self.last\n", "= before\n")), 0);
        assert_eq!(count(&GUARDED.replace("self.last = Some", "self.next = Some")), 0);
        assert_eq!(count(&DEEP.replace("lock.wake = Some", "lock.other = Some")), 0);
        assert_eq!(count(&DEEP.replace("kernel32.loader.lock.", "shadow.")), 0);
        assert_eq!(count(&JOINED.replace("        lock.wake = Some(made);\n", "")), 0);
        // 分けた後に入れる形、別の借りた先へ入れる形。
        assert_eq!(count(&REMEMBERED.replace("            *slot = Some((raw, raw));\n", "").replace("    }\n}\n", "    };\n    *slot = None;\n}\n")), 0);
        assert_eq!(count(&REMEMBERED.replace("*slot = Some", "*other = Some")), 0);
    }
}
