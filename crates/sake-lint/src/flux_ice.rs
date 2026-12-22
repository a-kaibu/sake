//! 篩型の検査器 (Flux) が内部の誤り (ICE) で止まる書き方 (scripts/ci/flux.sh の CI で見つけたもの)。
//!
//! - 組の形の引数を取る閉包を `take_while` に渡す (`.take_while(|(_, x)| ..)`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (VirtualQuery の並びの長さ、vm.rs)。
//!   for 文と break で書く。
//! - 位置を比べる閉包の take_while の後に last を続ける (`heads(..).into_iter().take_while(|&i| i < t).last()`):
//!   flux-infer の projections.rs が「impossible case reached」で止まった (前の字の頭、shlwapi の path/rules.rs)。
//!   for 文と break で書く。
//! - 繰り返しの中で、`?` で抜ける呼び出しへの match の値を変数へ入れ直し、腕で書き換える
//!   (`at = match child(registry, ..)? { Some(id) => id, None => registry.add(..) }`): flux-infer の
//!   infer.rs が「impossible case reached」で止まった (RegCreateKeyExA の途中のキーを作る、registry.rs)。
//!   あるものをたどる繰り返しと、作る繰り返しに分ける。
//! - 組を並べる trait object の繰り返し (`&mut dyn Iterator<Item = (Value, u32)>`) を閉包の引数にする:
//!   flux-infer の infer.rs が組の篩の有無の違う二つの型の比較で止まった (入口の EFLAGS の要るビット、
//!   tier.rs)。具体的な型のまま渡して、結果だけを閉包で読む。
//! - 表の借り (`TABLE.get(i)`) への match の、条件付きの腕で中身を写す (`Some(m) if m.first <= x => *m,`):
//!   flux-refineck の type_env.rs が「unexpected types」で止まった (GetSystemMetrics、frame.rs)。
//!   `let Some(m) = TABLE.get(i).copied() else { .. }` で写してから比べる。
//! - 借りたスライスを配列の形で分ける (`let [a, b, c, d] = *table.words else { .. }`): flux-refineck の
//!   type_env.rs が「unexpected type with free vars」で止まった (作業の領域の 4 語、spi.rs)。`get(i)` で読む。
//! - 組の形の引数の閉包の filter の後に、組の参照の形の閉包の map を続ける
//!   (`.filter(|(holds, _)| *holds).map(|&(_, error)| error)`): flux-infer の projections.rs が
//!   「impossible case reached」で止まった (測った誤りの一つを選ぶ、ctype.rs)。組の参照でない形の閉包の map
//!   (`.filter(|(other, entry)| ..).map(|(_, entry)| entry.thread).collect()`) も、`.iter()` に同じ行で続ければ同じく止まった
//!   (他の見えるウィンドウを集める、user32/destroy.rs)。for 文で書く。
//! - 文字列を split で分けた繰り返しに閉包の filter を続ける
//!   (`path.split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect()`): 同じく projections.rs が
//!   「impossible case reached」で止まった (偽の記憶域の道筋、sake-host-fake)。for 文で集める。
//! - スライスの `get` に `..=` の範囲を渡す (`parts.get(..=depth)`): Flux が「associated refinement `in_bounds` is
//!   missing from implementation」で止まった (偽の記憶域の一覧、sake-host-fake)。`..depth.saturating_add(1)` で渡す。
//! - 他の crate から FXSAVE の像を読み込む (`cpu.fx_restore(&image)`) 結果を `?`・`.ok()`・`.is_err()` で読む:
//!   flux-middle の rty/expr.rs が「index out of bounds: the len is 0」で止まった (NtContinue の CONTEXT の
//!   拡張の部分、seh/context.rs)。match で分ける。
//! - match の腕の中で、組を並べた配列を回す for 文にもう一つの for 文を入れ子にする
//!   (`Mix::PackSigned(width) => { for (offset, source) in [(0, a), (per, b)] { for index in 0..per { .. } } }`):
//!   同じ match の別の腕の繰り返しと合わせて flux-infer の infer.rs が「impossible case reached」で
//!   止まった (PACKSSWB/PACKSSDW の詰め直し、exec/sse/lanes.rs)。関数の本体に直に書いたもの
//!   (registry.rs、icons.rs) は止まらない。内側の繰り返しを関数に分けて二度呼ぶ。
//! - スライスの形で残りを名前に束ねる (`let [verb, name, rest @ ..] = words.as_slice() else { .. }`): Flux が
//!   「unsupported statement」(unsupported place `(*_53)[2:]`) で止まった (MCI の文字列の命令、winmm/mci.rs)。
//!   `first()`・`get(1)`・`get(2..)` で読む。
//! - 閉包の filter の後に閉包の flat_map を続ける (`let forcing = effects.iter().filter(|e| !matches!(..));` と
//!   `forcing.flat_map(|e| e.operands()).chain(..)`、または一つの行で `.filter(|..| ..).flat_map(|..| ..)`):
//!   flux-infer の projections.rs が「impossible case reached」で止まった (最適化の段の局所変数に置く値、tier.rs)。
//!   for 文と if で書く。
//! - BTreeMap の values に閉包の filter と閉包の map を一行で続ける (`parked.values().filter(|parked| ..).map(|parked| ..)`): 同じく
//!   projections.rs で止まった (終わっていないプロセスの一覧、win/kernel32/process.rs)。for 文と if で書く。
//! - 閉包の filter の行のすぐ次の行に閉包の filter_map を続ける (`.filter(|loaded| ..)` と次の行の
//!   `.filter_map(|loaded| loaded.entry.map(..))`): flux-infer の projections.rs が「impossible case reached」で
//!   止まった (DLL の入口の通知、modules.rs)。for 文と if で集める。
//! - 整数を並べる trait object の繰り返し (`&mut dyn Iterator<Item = u16>`) を回す: flux-infer の infer.rs が篩の有無の
//!   違う二つの `Item` の型の比較で止まった (UTF-16 の名前を置く、process.rs。chain を外しても止まった)。
//!   集めたスライス (`&[u16]`) を渡す。
//! - 組の形の引数の閉包の filter の後に、組の参照の形の閉包の all を続ける
//!   (`pieces.iter().filter(|(_, _, bytes)| *bytes != 0).all(|&(position, from, bytes)| ..)`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (互換層のメモリアクセスを速い経路の表で済ませる、
//!   mem/through.rs)。組の参照でない形の閉包の all (`.filter(|(stem, module)| ..).all(|(stem, _)| ..)`) も同じく止まった
//!   (読み込んだ DLL が測った組だけか、kernel32/dynamic/paths.rs)。for 文と名前のある関数で書く。
//! - 関数の引数に閉包の trait object を取って呼ぶ (`fn float_definitions(.., v: &dyn Fn(Value) -> String)` の中の `v(low)`):
//!   flux-infer の infer.rs が閉包の引数と結果の篩の有無の違う二つの型の比較 (assertion `left == right`) で止まった
//!   (SSE の未解釈の関数の値、smt/outcome.rs)。閉包は呼ばれる関数の中で作る。
//! - `loop` の中で、欄を可変で借りて分ける (`if let Some(last) = &mut self.observed.last_sample { .. }`): flux-refineck が
//!   「error jumping to join point」で止まった (プロファイラの標本の間隔、run/metered.rs)。`take()` で取り出して
//!   書き換え、入れ直す。
//! - 列挙の腕を可変で借りて中身へ書く (`if let Time::Virtual(now) = &mut self.time { *now = .. }`): flux-refineck の
//!   place_ty.rs が「cannot unfold in `NoUnfold` mode」で止まった (仮想の時計、sake-host-native)。値で取り出して
//!   腕ごと入れ直す (`if let Time::Virtual(now) = self.time { self.time = Time::Virtual(..) }`)。
//! - 借りたスライスを `Option` の中の配列の型紙で分ける (`let Some(&[low, high]) = self.bytes.get(a..b) else { .. }`):
//!   flux-refineck の type_env.rs が「unexpected type with free vars」で止まった (ダイアログのテンプレートの語、
//!   user32/dialog/template.rs)。`<[u8; 2]>::try_from(..)` で配列にしてから読む。
//! - 参照の参照の型紙の閉包を take_while に渡す (`.take_while(|&&unit| unit != 0).map(..).collect()`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (書体の名前の ASCII、gdi32/text/mod.rs)。for 文と break で書く。
//! - `Some(列挙::列挙子(..))`・`Some(型 { .. })`・`Some((..))` で中身を分ける腕と条件付きの `None if ..` の腕を一つの match に並べる
//!   (`match handles.get(h) { Some(Object::Section(key, rights)) => .., None if h == 0 => .., .. }`): flux-refineck の
//!   place_ty.rs が「index out of bounds: the len is 0」で止まった (MapViewOfFile、kernel32/mapping.rs。ReleaseDC と EndPaint、user32/paint.rs)。
//!   `None` の腕の `| None` を分けても止まった。条件を match の前に判定する。
//! - 逆にした繰り返しを写して集める (`w.children.iter().rev().copied().collect()` と `pending.extend(w.children.iter().rev().copied())`):
//!   flux-infer の projections.rs が止まった (子孫をたどる、user32/family.rs)。添字を減らす while 文で積む。
//! - Option を並べた繰り返しを flatten して写す (`self.slots.iter().flatten().copied()`): flux-infer の projections.rs が
//!   止まった (開いているハンドル、win/handles.rs)。for 文で Vec に積む。
//! - self のメソッドに self の欄の欄を渡して `?` で抜ける (`self.switch_to(self.procs.root)?;`): flux-refineck の
//!   place_ty.rs が止まった (プロセスを捨てる、win/procs/mod.rs)。先に `let root = self.procs.root;` で写す。
//! - 外の変数を進めながら借りを `Option` で返す閉包 (`let mut section = |id: u8| -> Option<&'a [u8]> { .. rest = ..; }`):
//!   止まらないが、解く条件が膨らむ (module を section に分ける、sake-wasm の batch.rs。この関数一つで crate の検査の
//!   半分)。読む位置を持つ型 (`Reader`) のメソッドにする。
//! - `Option` を可変で借りて返す関数ポインターを引数に取る (`kept: fn(&mut Handed) -> &mut Option<Handle>`): 借りた先を match で
//!   分けると「error jumping to join point」、先に返してから書くと「assignment might be unsafe」で止まった (覚えたハンドル、
//!   user32/station.rs)。どの欄かを列挙で渡し、読むのと書くのをメソッドに分ける。
//! - 同じ関数の名前を一つの呼び出しの二つの引数に渡す (`exchange(ctx, target, increased, increased)`): flux-middle の rty/mod.rs
//!   が「assertion `left == right` failed」で止まった (不可分の増減、kernel32/interlocked.rs)。違う関数や閉包なら通る。
//!   書き換え方を列挙で渡す。

mod calls;
mod guards;
mod loops;

use crate::{Repo, Report, Rule};

/// 条件付きの腕で、借りた中身を写す行 (`        Some(metric) if metric.first <= index => *metric,`)。
///
/// # 契約
/// - 後: 字下げの後に「Some(名前) if」で始まり「=> *名前,」で終わる行か
fn guarded_copy(line: &str) -> bool {
    let body = line.trim_start();
    let Some(rest) = body.strip_prefix("Some(") else { return false };
    let Some((name, rest)) = rest.split_once(") if ") else { return false };
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_') && rest.ends_with(&format!("=> *{name},"))
}

/// 欄の列挙の腕を可変で借りた名前 (`if let 型::腕(名前) = &mut self.欄 {`) へ、続く 3 行のうちに `*名前 =` で書く行の番号。
///
/// # 契約
/// - 後: 「if let 」で始まり「(名前) = &mut self.」を含む行の後 3 行に「*名前 = 」で始まる行があれば、その借りる行の番号 (0 始まり)
fn written_through_variant(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let body = line.trim_start();
        let Some(rest) = body.strip_prefix("if let ") else { continue };
        let Some((pattern, _)) = rest.split_once(") = &mut self.") else { continue };
        let Some((_, name)) = pattern.rsplit_once('(') else { continue };
        let write = format!("*{name} = ");
        if lines.iter().skip(at.saturating_add(1)).take(3).any(|next| next.trim_start().starts_with(&write)) {
            found.push(at);
        }
    }
    found
}

/// `loop {` の後 (同じ関数の中) で、欄を可変で借りて分ける行 (`if let Some(x) = &mut self.欄 {`) の番号。
///
/// # 契約
/// - 後: 最後の `fn ` の行より後に `loop {` の行があり、その後の「if let Some(」と「 = &mut self.」を含む行の番号 (0 始まり)
fn borrowed_in_loop(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut looping = false;
    for (at, line) in lines.iter().enumerate() {
        let body = line.trim_start();
        if body.starts_with("fn ") || body.contains(" fn ") {
            looping = false;
        }
        if body.starts_with("loop {") || body.contains("= loop {") {
            looping = true;
        }
        if looping && body.starts_with("if let Some(") && body.contains(" = &mut self.") {
            found.push(at);
        }
    }
    found
}

/// 外の変数を書き換えながら借りを返す閉包の宣言の行 (`let mut section = |id: u8| -> Option<&'a [u8]> {`)。
///
/// # 契約
/// - 後: 字下げの後に「let mut 名前 = |」で始まり、結果の型が `Option<&` か `Result<&` で始まる行か
fn advancing_closure(line: &str) -> bool {
    let Some((_, closure)) = line.trim_start().strip_prefix("let mut ").and_then(|rest| rest.split_once(" = |")) else { return false };
    closure.contains("| -> Option<&") || closure.contains("| -> Result<&")
}

/// 止まる書き方の印と、その理由。
const PATTERNS: [(&str, &str); 5] = [
    (".take_while(|&i| i < ", "位置を比べる閉包の take_while の後に last を続けると Flux が ICE で止まる (impossible case reached、shlwapi の PathRemoveFileSpec。for 文と break で書く)"),
    (".take_while(|(", "組の形の引数の閉包を take_while に渡すと Flux が ICE で止まる (for 文と break で書く)"),
    (".take_while(|&&", "参照の参照の型紙の閉包を take_while に渡すと Flux が ICE で止まる (impossible case reached。for 文と break で書く)"),
    ("let Some(&[", "借りたスライスを Option の中の配列の型紙で分けると Flux が ICE で止まる (unexpected type with free vars。<[u8; N]>::try_from で配列にしてから読む)"),
    ("dyn Iterator<Item = (", "組を並べる trait object の繰り返しを渡すと Flux が ICE で止まる (具体的な型のまま渡す)"),
];

/// 閉包の trait object を引数に取る関数の宣言の行 (`fn f(.., v: &dyn Fn(Value) -> String) -> .. {`)。
///
/// # 契約
/// - 後: 字下げと可視性の後に「fn 」で始まり「&dyn Fn」を含む行か
fn dyn_fn_parameter(line: &str) -> bool {
    let body = line.trim_start();
    let body = body.strip_prefix("pub ").or_else(|| body.strip_prefix("pub(crate) ")).or_else(|| body.strip_prefix("pub(super) ")).unwrap_or(body);
    body.starts_with("fn ") && (body.contains("&dyn Fn(") || body.contains("&dyn FnMut("))
}

/// 配列の長さに定数の名前を書いた型 (`[u8; SLIST_HEADER]`) を含む行。
///
/// # 契約
/// - 後: 「; 」の後が大文字で始まり、大文字・数字・`_` だけの 2 文字以上が続いて「]」で閉じる所があるか (一文字の `N` などは
///   総称の定数の引数で、Flux はそのまま読む)
fn named_array_length(line: &str) -> bool {
    line.split("; ").skip(1).any(|rest| {
        let Some((length, _)) = rest.split_once(']') else { return false };
        length.len() >= 2 && length.bytes().next().is_some_and(|byte| byte.is_ascii_uppercase()) && length.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// 変数へ入れ直す、`?` で抜ける呼び出しへの match の行 (`    at = match f(..)? {`)。
///
/// # 契約
/// - 後: 字下げの後に「名前 = match」で始まり「? {」で終わる行か
fn reassigned_match(line: &str) -> bool {
    let body = line.trim_start();
    let Some((name, rest)) = body.split_once(" = match ") else { return false };
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_') && rest.ends_with("? {")
}

/// 借りたスライスを配列の形で分ける行 (`    let [a, b] = *x.words else {`)。
///
/// # 契約
/// - 後: 字下げの後に「let [」で始まり、「] = *」を含み「else {」で終わる行か
fn sliced_array(line: &str) -> bool {
    let body = line.trim_start();
    body.starts_with("let [") && body.contains("] = *") && body.ends_with("else {")
}

/// match の腕の中の、組を並べた配列を回す for 文の行で、その本体に入れ子の for 文があるもの。
///
/// # 契約
/// - 後: `lines[at]` が「for (」で始まり「) in [(」を含む行で、すぐ外の字下げの浅い行が「=> {」で終わり、
///   同じ字下げの閉じ括弧までに字下げの深い for 文の行があるか
fn nested_tuple_loop(lines: &[&str], at: usize) -> bool {
    let Some(line) = lines.get(at) else { return false };
    let body = line.trim_start();
    if !body.starts_with("for (") || !body.contains(") in [(") {
        return false;
    }
    let indent = line.len().saturating_sub(body.len());
    let outer = lines.iter().take(at).rev().find(|outer| {
        let rest = outer.trim_start();
        !rest.is_empty() && outer.len().saturating_sub(rest.len()) < indent
    });
    if !outer.is_some_and(|outer| outer.trim_end().ends_with("=> {")) {
        return false;
    }
    for inner in lines.iter().skip(at.saturating_add(1)) {
        let rest = inner.trim_start();
        let depth = inner.len().saturating_sub(rest.len());
        if depth <= indent && !rest.is_empty() {
            return false;
        }
        if rest.starts_with("for ") {
            return true;
        }
    }
    false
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

/// `first` で始まる行のすぐ次の行が `second` で始まる位置。閉包の filter の次の閉包の filter_map と、組の形の
/// 閉包の filter の次の組の形の閉包の map (BTreeMap の iter を選んで写す形。Windows の DLL の読み込みの
/// unmeasured_loads で projections.rs の impossible case reached) を探す。
///
/// # 契約
/// - 後: 次の行の位置 (0 から) の並び
fn line_then_line(lines: &[&str], first: &str, second: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, pair) in lines.windows(2).enumerate() {
        let (Some(one), Some(two)) = (pair.first(), pair.get(1)) else { continue };
        if one.trim_start().starts_with(first) && two.trim_start().starts_with(second) {
            found.push(at.saturating_add(1));
        }
    }
    found
}

/// 整数を並べる trait object の繰り返しの型を書いた行か (`dyn Iterator<Item = u16>` など)。
///
/// # 契約
/// - 後: 「dyn Iterator<Item = 」の後に整数の型の名前と「>」が続く所があるか
fn dyn_integer_iterator(line: &str) -> bool {
    line.match_indices("dyn Iterator<Item = ").any(|(at, mark)| {
        let rest = line.get(at.saturating_add(mark.len())..).unwrap_or("");
        ["u8>", "u16>", "u32>", "u64>", "usize>", "i8>", "i16>", "i32>", "i64>", "isize>"].iter().any(|ty| rest.starts_with(ty))
    })
}

/// self のメソッドに self の欄の欄を渡して `?` で抜ける行 (`self.switch_to(self.procs.root)?;`)。
///
/// # 契約
/// - 後: 行が `self.名前(self.名前.名前)?;` の形なら真
#[must_use]
fn self_field_argument(line: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix("self.") else { return false };
    let Some(open) = rest.find("(self.") else { return false };
    let Some(inner) = rest.get(open.saturating_add(6)..) else { return false };
    let Some(close) = inner.strip_suffix(")?;") else { return false };
    let name = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let fields: Vec<&str> = close.split('.').collect();
    rest.get(..open).is_some_and(name) && fields.len() == 2 && fields.iter().all(|part| name(part))
}

/// 製品のクレートに、Flux が止まる書き方が無い。
pub fn flux_ice(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        // sake の build script (build.rs と build/ 以下) も Flux が確かめる。
        let checked = path.contains("/src/") || path.starts_with("crates/sake/build");
        if !checked || path.starts_with("crates/sake-lint/") {
            continue;
        }
        guards::check(path, text, report);
        let lines: Vec<&str> = text.lines().collect();
        calls::check(path, text, report);
        loops::check(path, &lines, report);
        for at in filtered_flat_maps(&lines) {
            report.add(path, at.saturating_add(1), "閉包の filter の後に閉包の flat_map を続けると Flux が ICE で止まる (for 文と if で書く)");
        }
        for at in written_through_variant(&lines) {
            report.add(path, at.saturating_add(1), "列挙の腕を可変で借りて中身へ書くと Flux が ICE で止まる (cannot unfold in NoUnfold mode。値で取り出して腕ごと入れ直す)");
        }
        for at in borrowed_in_loop(&lines) {
            report.add(path, at.saturating_add(1), "loop の中で欄を可変で借りて分けると Flux が ICE で止まる (error jumping to join point。take() で取り出して入れ直す)");
        }
        for at in line_then_line(&lines, ".filter(|(", ".map(|(") {
            report.add(path, at.saturating_add(1), "組の形の閉包の filter の次の行に組の形の閉包の map を続けると Flux が ICE で止まる (impossible case reached。for 文で集める)");
        }
        for at in line_then_line(&lines, ".filter(|", ".filter_map(|") {
            report.add(path, at.saturating_add(1), "閉包の filter の次の行に閉包の filter_map を続けると Flux が ICE で止まる (impossible case reached。for 文と if で集める)");
        }
        for (at, line) in lines.iter().enumerate() {
            if dyn_integer_iterator(line) {
                report.add(path, at.saturating_add(1), "整数を並べる trait object の繰り返し (dyn Iterator<Item = u16> など) を回すと Flux が ICE で止まる (篩の違う Item の比較。集めたスライスを渡す)");
            }
            if nested_tuple_loop(&lines, at) {
                report.add(path, at.saturating_add(1), "match の腕で、組を並べた配列を回す for 文に for 文を入れ子にすると Flux が ICE で止まる (内側を関数に分けて二度呼ぶ)");
            }
            for (mark, why) in PATTERNS {
                if line.contains(mark) {
                    report.add(path, at.saturating_add(1), why);
                }
            }
            if dyn_fn_parameter(line) {
                report.add(path, at.saturating_add(1), "関数の引数に閉包の trait object (&dyn Fn) を取って呼ぶと Flux が ICE で止まる (閉包は呼ばれる関数の中で作る)");
            }
            if advancing_closure(line) {
                report.add(path, at.saturating_add(1), "外の変数を進めながら借りを返す閉包は Flux の解く条件が膨らむ (読む位置を持つ型のメソッドにする)");
            }
            if guarded_copy(line) {
                report.add(path, at.saturating_add(1), "借りた中身を条件付きの腕で写すと Flux が ICE で止まる (`let Some(x) = ..copied() else` で写してから比べる)");
            }
            if line.contains(".split(|") && line.contains(".peekable()") {
                report.add(path, at.saturating_add(1), "閉包で分けたスライスの繰り返しを peekable にすると Flux が ICE で止まる (projections.rs の impossible case reached。collect した Vec を添字つきで回す)");
            }
            if line.contains(".flatten().copied()") {
                report.add(path, at.saturating_add(1), "Option を並べた繰り返しを flatten して copied で写すと Flux が ICE で止まる (projections.rs。for 文で Vec に積む)");
            }
            if self_field_argument(line) {
                report.add(path, at.saturating_add(1), "self のメソッドに self の欄の欄をそのまま渡して ? で抜けると Flux が ICE で止まる (place_ty.rs。先に let で写してから渡す)");
            }
            if line.contains(".rev().copied()") {
                report.add(path, at.saturating_add(1), "逆にした繰り返しを copied で写すと Flux が ICE で止まる (projections.rs。添字を減らす while 文で積む)");
            }
            if sliced_array(line) {
                report.add(path, at.saturating_add(1), "借りたスライスを配列の形で分けると Flux が ICE で止まる (get(i) で読む)");
            }
            if line.trim_start().starts_with('[') && line.contains(" @ ..]") && line.contains("=>") {
                report.add(path, at.saturating_add(1), "match の腕の型紙で残りを名前に束ねる (`[a, b, rest @ ..] =>`) と Flux が止まる (unsupported statement。get(..n)・get(n..) で読む)");
            }
            if line.trim_start().starts_with("let [") && line.contains(" @ ..] = ") {
                report.add(path, at.saturating_add(1), "スライスの形で残りを名前に束ねる (`rest @ ..`) と Flux が止まる (unsupported statement。first・get(i)・get(i..) で読む)");
            } else if rest_binding_elsewhere(line) {
                report.add(path, at.saturating_add(1), "スライスの型紙の途中か while let・if let・let-else で残りを名前に束ねる (`[head @ .., last]`・`while let [first, tail @ ..]`) と Flux が止まる (unsupported statement。first・last・get(i..j) で読む)");
            }
            if inclusive_range_get(line) {
                report.add(path, at.saturating_add(1), "スライスの get に ..= の範囲を渡すと Flux が止まる (associated refinement `in_bounds` が無い。..n.saturating_add(1) か ..n.checked_add(1)? で渡す)");
            }
            if line.contains(".split(") && line.contains(").filter(|") {
                report.add(path, at.saturating_add(1), "文字列を split で分けた繰り返しに閉包の filter を続けると Flux が ICE で止まる (for 文で集める。道筋は sake-host-fake の slashed)");
            }
            if line.trim_start().starts_with("Some(") && line.contains(") if ") && line.contains("=> return win.fail(") {
                report.add(path, at.saturating_add(1), "借りたオブジェクトの match の条件付きの腕から win.fail で抜けると Flux が止まる (uncaught panic。match の前の if で確かめる)");
            }
            if line.contains("= |") && line.contains(".iter().filter(|(") {
                report.add(path, at.saturating_add(1), "閉包の中で、組の形の閉包の filter で繰り返しを選ぶと Flux が ICE で止まる (impossible case reached。名前のある関数の for 文で集める)");
            }
            if line.split_once(".values().filter(|").is_some_and(|(_, rest)| rest.contains(").map(|")) {
                report.add(path, at.saturating_add(1), "BTreeMap の values に閉包の filter と閉包の map を続けると Flux が ICE で止まる (impossible case reached。for 文と if で集める)");
            }
            if line.contains(".filter(|(") && (line.contains(".all(|&(") || line.contains(".all(|(")) {
                report.add(path, at.saturating_add(1), "組の形の閉包の filter の後に組 (か組の参照) の形の閉包の all を続けると Flux が ICE で止まる (for 文と名前のある関数で書く)");
            }
            if (line.contains(".filter(|(") && line.contains(".map(|&(")) || (line.contains(".iter().filter(|(") && line.contains(".map(|(")) {
                report.add(path, at.saturating_add(1), "組の形の閉包の filter の後に組 (か組の参照) の形の閉包の map を続けると Flux が ICE で止まる (for 文で書く)");
            }
            if !path.starts_with("crates/sake-cpu/") && line.contains("fx_restore(") && [")?", ".ok()", ".is_err()", ".is_ok()", ".is_none()", ".is_some()"].iter().any(|read| line.contains(read)) {
                report.add(path, at.saturating_add(1), "他の crate から FXSAVE の像を読み込む結果を ? や .ok()・.is_err() で読むと Flux が ICE で止まる (match で分ける)");
            }
            if (line.contains("flux_rs::spec") || line.contains("flux_rs::sig")) && named_array_length(line) {
                report.add(path, at.saturating_add(1), "注釈の配列の長さに定数の名前 (`[u8; LEN]`) を書くと Flux が止まる (`constant` not supported in this position。`[u8; _]` と書く)");
            }
            if (line.contains("flux_rs::spec") || line.contains("flux_rs::sig")) && line.contains("impl ") {
                report.add(path, at.saturating_add(1), "注釈の中に impl Trait を書くと Flux の desugar が ICE で止まる (総称の引数 `<F: Fn(..) -> ..>` にして注釈には F と書く)");
            }
            if line.trim_start().starts_with("#[flux_rs::sig(") && line.contains("&'") {
                report.add(path, at.saturating_add(1), "篩型の注釈の参照に寿命 (&'static など) を書くと Flux の構文の誤り (E0999) で止まる (寿命を書かずに &T と書く)");
            }
            if reassigned_match(line) {
                report.add(path, at.saturating_add(1), "`?` で抜ける呼び出しへの match を変数へ入れ直すと Flux が ICE で止まる (たどる繰り返しと作る繰り返しに分けるか、別の変数で受ける)");
            }
        }
    }
}

/// 自己試験: module を section に分ける閉包で、残りを進める。
fn advancing(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/batch.rs", |text| {
        text.replacen("        let types = sections.section(TYPES)?;", "        let mut rest = module;\n        let mut section = |id: u8| -> Option<&'a [u8]> {\n            let (_, after) = rest.split_at_checked(usize::from(id))?;\n            rest = after;\n            Some(after)\n        };\n        let types = section(TYPES)?;", 1)
    });
}

/// 自己試験: 借りたオブジェクトの match の条件付きの腕から win.fail で抜ける。
fn guarded_fail(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdi32/api.rs", |text| {
        text.replacen("        Some(Object::Font(_, Life::Live)) =>", "        Some(Object::Palette(_)) if win.gdi32.is_stock(object) => return win.fail(env, at.thread, WinError::INVALID_FUNCTION, 0),\n        Some(Object::Font(_, Life::Live)) =>", 1)
    });
}

/// 自己試験: build script の閉包の中で、組の形の閉包の filter で選ぶ。
fn closure_tuple_filter(repo: &mut Repo) {
    repo.edit("crates/sake/build/fontlist.rs", |text| {
        format!("{text}\nfn broken(rows: &[(String, u32)]) -> usize {{\n    let count = |label: &str| rows{}name, _)| name == label).count();\n    count(\"x\")\n}}\n", ".iter().filter(|(")
    });
}

/// 自己試験: VirtualQuery の並びの長さを take_while で数える。
fn take_while_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/vm.rs", |text| format!("{text}\nfn broken(runs: &[(u32, bool)]) -> usize {{ runs.iter(){}_, kept)| *kept).count() }}\n", ".take_while(|("));
}

/// 自己試験: パスの前の字の頭を take_while と last で探す。
fn take_while_last(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/shlwapi/path/rules.rs", |text| format!("{text}\nfn broken(heads: Vec<usize>, t: usize) -> Option<usize> {{ heads.into_iter(){}t).last() }}\n", ".take_while(|&i| i < "));
}

/// 自己試験: 途中のキーを作る繰り返しで、match の値を入れ直す。
fn reassigned(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/advapi32/registry.rs", |text| {
        format!("{text}\nfn broken(registry: &mut Registry, at: KeyId) -> Result<KeyId, End> {{\n    let mut at = at;\n    at = match child(registry, \"x\", at, \"y\")? {{\n        Some(id) => id,\n        None => registry.add(at, \"y\", Known::All),\n    }};\n    Ok(at)\n}}\n")
    });
}

/// 自己試験: 入口の EFLAGS の要るビットを、組を並べる trait object を取る閉包で求める。
fn dyn_tuples(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier.rs", |text| format!("{text}\nfn broken(roots: &mut {}Value, u32)>) -> usize {{ roots.count() }}\n", "dyn Iterator<Item = ("));
}

/// 自己試験: 測った表の行を、条件付きの腕で写す。
fn guarded(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/frame.rs", |text| {
        format!("{text}\nfn broken(index: i32) -> Option<Metric> {{\n    match MEASURED_METRICS.first() {{\n        Some(metric) if metric.first <= index => Some(*metric),\n        Some(metric) if metric.last >= index => *metric,\n        _ => None,\n    }}\n}}\n")
    });
}

/// 自己試験: 測った誤りの一つを filter と map の続きで選ぶ。
fn filter_then_map(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/ctype.rs", |text| {
        format!("{text}\nfn broken(errors: &[(bool, WinError)]) -> Option<WinError> {{ errors.iter(){}holds, _)| *holds){}_, error)| error).next() }}\n", ".filter(|(", ".map(|&(")
    });
}

/// 自己試験: 表の組を filter と map の行に分けて選んで写す。
fn filter_then_map_lines(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/ctype.rs", |text| {
        format!("{text}\nfn broken(rows: &[(u32, bool)]) -> Vec<u32> {{\n    rows.iter()\n        {}_, kept)| *kept)\n        {}row, _)| *row)\n        .collect()\n}}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 局所変数に置く値を、filter で束ねた繰り返しの flat_map で集める。
fn filtered_flat_map(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier.rs", |text| {
        format!("{text}\nfn broken(block: &Block) -> usize {{\n    let forcing = block.effects.iter(){}effect| !effect.touches_xmm());\n    forcing{}effect| effect.operands()).count()\n}}\n", ".filter(|", ".flat_map(|")
    });
}

/// 自己試験: 終わっていないプロセスの番号を、filter と map の続きで一行に集める。
fn filter_values(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/process.rs", |text| {
        format!("{text}\nfn broken(exits: &std::collections::BTreeMap<u32, Option<u32>>) -> Vec<u32> {{ exits.values(){}exit| exit.is_some()){}exit| exit.unwrap_or(0)).collect() }}\n", ".filter(|", ".map(|")
    });
}

/// 自己試験: 偽の記憶域のファイルの道筋を split と filter で分ける。
fn split_filter(repo: &mut Repo) {
    repo.edit("crates/sake-host-fake/src/lib.rs", |text| text.replace("self.spell(&spelled_path(path));", "self.spell(&HostPath::new(path.split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect()));"));
}

/// 行に、スライスの `get` の引数の中に `..=` の範囲を持つ呼び出しがあるか (`get(..=n)` も `get(a..=b)` も)。
fn inclusive_range_get(line: &str) -> bool {
    line.match_indices(".get(").any(|(at, call)| {
        let mut depth = 0usize;
        let mut argument = String::new();
        for c in line.get(at.saturating_add(call.len())..).unwrap_or("").chars() {
            match c {
                '(' | '[' => depth = depth.saturating_add(1),
                ')' | ']' if depth == 0 => break,
                ')' | ']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            argument.push(c);
        }
        argument.contains("..=")
    })
}

/// 自己試験: 翻訳器の XMM の欄の読み出しの並びを `a..=k` の範囲で切る。
fn inclusive_get_between(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier/xmm.rs", |text| text.replacen(".checked_add(1)?..k.checked_add(1)?)?", ".checked_add(1)?..=k)?", 1));
}

/// 自己試験: 偽の記憶域の一覧で子の道筋を ..= の範囲で切る。
fn inclusive_get(repo: &mut Repo) {
    repo.edit("crates/sake-host-fake/src/namespace.rs", |text| text.replacen(".get(..depth.saturating_add(1))", ".get(..=depth)", 1));
}

/// 自己試験: 閉包で分けたスライスの繰り返しを peekable にする。
fn split_peekable(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/inifile.rs", |text| format!("{text}\nfn broken(text: &[u16]) -> bool {{ text{}unit| *unit == 10).peekable().peek().is_some() }}\n", ".split(|"));
}

/// 自己試験: 作業の領域の 4 語を配列の形で分ける。
fn sliced(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/spi.rs", |text| format!("{text}\nfn broken(words: &[u32]) -> Option<u32> {{\n    let [left, _, _, _] = *words else {{\n        return None;\n    }};\n    Some(left)\n}}\n"));
}

/// 自己試験: CONTEXT の拡張の部分を読み込む結果を `.ok()?` で読む。
fn restore_read(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/seh/context.rs", |text| format!("{text}\nfn broken(cpu: &mut Cpu, image: &[u8; FX_BYTES]) -> Option<()> {{\n    cpu.{}image).ok()?;\n    Some(())\n}}\n", "fx_restore("));
}

/// 自己試験: 符号付きで詰める演算を、組の配列の for 文の中の for 文で書く。
fn nested_tuples(repo: &mut Repo) {
    repo.edit("crates/sake-cpu/src/exec/sse/lanes.rs", |text| {
        format!("{text}\nfn broken(op: Mix, a: u128, b: u128, per: u32) -> u128 {{\n    let mut value = 0u128;\n    match op {{\n        Mix::PackUnsigned => {{\n            for (offset, source) in [(0, a), (per, b)] {{\n                for index in 0..per {{\n                    value = with_lane(value, Lane::B, offset + index, lane(source, Lane::B, index));\n                }}\n            }}\n        }}\n        _ => {{}}\n    }}\n    value\n}}\n")
    });
}

/// 自己試験: DLL の入口の通知を、filter と次の行の filter_map で集める。
fn filter_lines(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/modules.rs", |text| {
        format!("{text}\nfn broken(rows: &[Option<u32>]) -> Vec<u32> {{\n    rows.iter()\n        {}row| row.is_some())\n        {}row| *row)\n        .collect()\n}}\n", ".filter(|", ".filter_map(|")
    });
}

/// 自己試験: UTF-16 の名前を整数の trait object の繰り返しで受ける。
fn dyn_integers(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/process.rs", |text| {
        format!("{text}\nfn broken(units: &mut {}u16>) -> usize {{ units.count() }}\n", "dyn Iterator<Item = ")
    });
}

/// 自己試験: 空の SLIST_HEADER の注釈の配列の長さに定数の名前を書く。
fn named_length(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/interlocked.rs", |text| text.replacen("#[flux_rs::sig(fn() -> [u8; _])]", "#[flux_rs::sig(fn() -> [u8; SLIST_HEADER])]", 1));
}

/// 自己試験: 欄ごとの演算の注釈に impl Trait を書く。
fn impl_in_spec(repo: &mut Repo) {
    repo.edit("crates/sake-cpu/src/exec/sse/lanes.rs", |text| {
        text.replacen("#[flux_rs::spec(fn(Lane, u128, u128, F) -> u128)]", "#[flux_rs::spec(fn(Lane, u128, u128, impl Fn(u64, u64) -> u64) -> u128)]", 1)
    });
}

/// 自己試験の壊し方。
/// 自己試験: ダイアログのテンプレートの語を、Option の中の配列の型紙で読む。
fn optional_array(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/dialog/template.rs", |text| format!("{text}\nfn broken(bytes: &[u8]) -> Option<u16> {{\n    {}low, high]) = bytes.get(0..2) else {{ return None }};\n    Some(u16::from_le_bytes([low, high]))\n}}\n", "let Some(&["));
}

/// 自己試験: 書体の名前の ASCII を、参照の参照の型紙の take_while で読む。
fn take_while_double_ref(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdi32/text/mod.rs", |text| format!("{text}\nfn broken(units: &[u16]) -> usize {{ units.iter(){}unit| unit != 0).count() }}\n", ".take_while(|&&"));
}

/// 自己試験: 開いているハンドルの指すものを、flatten して写して返す。
fn flattened_copy(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/handles.rs", |text| format!("{text}\nfn broken(slots: &[Option<u32>]) -> Vec<u32> {{ slots.iter(){}.collect() }}\n", ".flatten().copied()"));
}

/// 自己試験: プロセスを入れ替える self のメソッドに、self の欄の欄を渡して ? で抜ける。
fn self_field_call(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/procs/mod.rs", |text| text.replacen("            self.switch_to(root)?;", "            self.switch_to(self.procs.root)?;", 1));
}

/// 自己試験: 子孫をたどる山に、逆にした子の並びを写して積む。
fn collected_default(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/family.rs", |text| format!("{text}\nfn broken(pending: &mut Vec<Hwnd>, children: &[Hwnd]) {{ pending.extend(children.iter(){}) }}\n", ".rev().copied()"));
}

pub(crate) const BREAKS: &[fn(&mut Repo)] = &[
    advancing,
    borrowed_loop,
    calls::function_twice,
    closure_tuple_filter,
    collected_default,
    dyn_fn_argument,
    dyn_integers,
    dyn_tuples,
    filter_lines,
    filter_then_all,
    filter_then_all_tuple,
    filter_then_map,
    filter_then_map_lines,
    filter_then_map_tuple,
    loops::bound_filter_then_map,
    loops::fallible_range,
    filter_values,
    filtered_flat_map,
    flattened_copy,
    guarded,
    guarded_fail,
    guards::borrowed_option_pointer,
    guards::braced_variants,
    guards::field,
    guards::guarded_none,
    guards::guarded_none_fields,
    guards::guarded_none_tuple,
    guards::variants,
    impl_in_spec,
    inclusive_get,
    inclusive_get_between,
    lifetime_in_sig,
    named_length,
    nested_tuples,
    optional_array,
    reassigned,
    rest_arm,
    rest_binding,
    rest_middle,
    rest_while_let,
    restore_read,
    self_field_call,
    sliced,
    split_filter,
    split_peekable,
    take_while_double_ref,
    take_while_last,
    take_while_tuple,
    variant_write,
];

/// 自己試験: 他の見えるウィンドウのスレッドを、組の形の閉包の filter と map で一行に集める。
fn filter_then_map_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/destroy.rs", |text| {
        format!("{text}\nfn broken(windows: &[(u32, u32)]) -> Vec<u32> {{ windows.iter(){}other, _)| *other != 0){}_, thread)| *thread).collect() }}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 速い経路の表で引いた頁の部分を、filter と all の続きで写す (PR #104 の flux の失敗)。
fn filter_then_all_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/dynamic/paths.rs", |text| {
        format!("{text}\nfn broken(modules: &[(String, u32)]) -> bool {{ modules.iter(){}_, loads)| *loads != 0){}stem, _)| stem.is_empty()) }}\n", ".filter(|(", ".all(|(")
    });
}

/// 自己試験: 互換層のメモリアクセスの断片を、組の形の filter と組の参照の形の all で確かめる。
fn filter_then_all(repo: &mut Repo) {
    repo.edit("crates/sake/src/mem/through.rs", |text| {
        format!("{text}\nfn broken(pieces: &[(u64, usize, usize)]) -> bool {{ pieces.iter(){}_, _, bytes)| *bytes != 0){}position, _, _)| position != 0) }}\n", ".filter(|(", ".all(|&(")
    });
}

/// 自己試験: 篩型の注釈の参照に寿命を書く (PR #95 の flux の失敗)。
fn lifetime_in_sig(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/ddraw/api.rs", |text| text.replace(&["#[flux_rs::sig(fn(&Ddraw, ", "&str, u32)"].concat(), &["#[flux_rs::sig(fn(&Ddraw, &", "'static str, u32)"].concat()));
}

/// 自己試験: SSE の未解釈の関数の値の名前を、閉包の trait object の引数で受け取る。
fn dyn_fn_argument(repo: &mut Repo) {
    repo.edit("crates/sake-ssa/src/smt/outcome.rs", |text| format!("{text}\nfn broken(value: Value, v: {}Value) -> String) -> String {{ v(value) }}\n", "&dyn Fn("));
}

/// 行が、既に他の検査が拾う形 (`let [..., rest @ ..] = `・腕の `[..., rest @ ..] =>`) の他で、スライスの型紙の中で
/// 残りを名前に束ねるか (`x @ ..` が `[` か `,` の後にある)。
///
/// # 契約
/// - 後: 注釈でない行の `[` か `, ` の直後の名前に ` @ ..` が続き、他の二つの検査の形でなければ真
fn rest_binding_elsewhere(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") || (code.starts_with('[') && line.contains(" @ ..]") && line.contains("=>")) {
        return false;
    }
    let bytes = line.as_bytes();
    let mut at = 0;
    while let Some(found) = line.get(at..).and_then(|rest| rest.find(" @ ..")) {
        let end = at.saturating_add(found);
        let start = line.get(..end).map_or(0, |head| head.rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |i| i.saturating_add(1)));
        let before = line.get(..start).map(str::trim_end).and_then(|head| head.as_bytes().last().copied());
        if start < end && matches!(before, Some(b'[' | b',')) && bytes.get(start).is_some_and(|b| !b.is_ascii_digit()) {
            return true;
        }
        at = end.saturating_add(5);
    }
    false
}

/// 自己試験: 空白を除く繰り返しを、while let のスライスの型紙で残りを束ねて書く (PR #119 の flux の失敗、inifile.rs)。
fn rest_while_let(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(mut rest: &[u8]) -> usize {{\n    while let [_, {}] = rest {{\n        rest = tail;\n    }}\n    rest.len()\n}}\n", "tail @ .."));
}

/// 自己試験: 末尾を外すのに、スライスの型紙の途中で残りを束ねる (PR #119 の flux の失敗、inifile.rs)。
fn rest_middle(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(line: &[u8]) -> &[u8] {{\n    let [{}, 13] = line else {{ return line }};\n    head\n}}\n", "head @ .."));
}

/// 自己試験: MCI の文字列の命令の語を、残りを束ねるスライスの形で分ける。
fn rest_binding(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/winmm/mci.rs", |text| format!("{text}\nfn broken(words: &[&str]) -> usize {{\n    let [_, {}] = words else {{ return 0 }};\n    rest.len()\n}}\n", "rest @ .."));
}

/// 自己試験: 消えたデバイスの名前を、match の腕の型紙で残りを束ねて比べる (PR #119 の flux の失敗)。
fn rest_arm(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(name: &[u8]) -> bool {{\n    match name {{\n        [b'a', {}] => rest.is_empty(),\n        _ => false,\n    }}\n}}\n", "rest @ .."));
}

/// 自己試験: プロファイラの標本の間隔を、loop の中で欄を可変で借りて書き換える (PR #108 の flux の失敗)。
fn borrowed_loop(repo: &mut Repo) {
    repo.edit("crates/sake/src/run/metered.rs", |text| {
        text.replacen(
            "if let Some(mut last) = self.observed.last_sample.take() {\n                last.since = last.since.saturating_add(ran.steps);\n                self.observed.last_sample = Some(last);\n",
            &["if let Some(last) = ", "&mut self.observed.last_sample {\n                last.since = last.since.saturating_add(ran.steps);\n"].concat(),
            1,
        )
    });
}

/// 自己試験: 仮想の時計を、列挙の腕を可変で借りて進める (PR #108 の flux の失敗)。
fn variant_write(repo: &mut Repo) {
    repo.edit("crates/sake-host-native/src/lib.rs", |text| {
        text.replacen(
            "if let Time::Virtual(now) = self.time {\n            self.time = Time::Virtual(now.max(at));\n",
            &["if let Time::Virtual(now) = ", "&mut self.time {\n            *now = (*now).max(at);\n"].concat(),
            1,
        )
    });
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-ice",
    kind: crate::Kind::Structure,
    about: "製品のクレートに、篩型の検査器 (Flux) が内部の誤りで止まる書き方 (組の形の引数の閉包を take_while に渡す、? で抜ける呼び出しへの match を入れ直す、組を並べる trait object の繰り返しを渡す、借りた中身を条件付きの腕で写す、同じ値の欄や複数の列挙子のガードを合流させる、列挙子を束ねる Some の腕と条件付きの None の腕を並べる、組の形の閉包の filter の後に組の参照の形の閉包の map や all を続ける、split で分けた文字列に閉包の filter を続ける、スライスの get に ..= の範囲を渡す、借りたスライスを配列の形で分ける、match の腕で組の配列の for 文に for 文を入れ子にする、他の crate から FXSAVE の像を読み込む結果を ? や .ok() で読む、注釈の中に impl Trait を書く、注釈の配列の長さに定数の名前を書く、match の腕の型紙で残りを名前に束ねる、篩型の注釈の参照に寿命を書く、関数の引数に閉包の trait object を取る、filter の次の行に filter_map を続ける、整数を並べる trait object の繰り返しを回す、同じ関数の名前を一つの呼び出しの二つの引数に渡す) と、解く条件が膨らむ書き方 (外の変数を進めながら借りを返す閉包) を書かない",
    check: flux_ice,
    breaks: BREAKS,
};
