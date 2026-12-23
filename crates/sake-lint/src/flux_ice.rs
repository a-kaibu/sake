//! 篩型の検査器 (Flux) が内部の誤り (ICE) で止まる書き方 (scripts/ci/flux.sh の CI で見つけたもの)。
//!
//! - 組の形の引数を取る閉包を `take_while` に渡す (`.take_while(|(_, x)| ..)`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (VirtualQuery の並びの長さ、vm.rs)。
//!   for 文と break で書く。
//! - 組を作る map の後に組の形の閉包の filter を続ける (`.map(|(x, y)| (..)).filter(|(_, y)| ..`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (字の画素を行の範囲に絞る gdi32 の draw.rs)。for 文と if で書く。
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
//! - スライスの `get`・`get_mut` に `..=` の範囲を渡す (`parts.get(..=depth)`): Flux が「associated refinement `in_bounds` is
//!   missing from implementation」で止まった (偽の記憶域の一覧、sake-host-fake)。`..depth.saturating_add(1)` で渡す。
//! - 他の crate から FXSAVE の像を読み込む (`cpu.fx_restore(&image)`) 結果を `?`・`.ok()`・`.is_err()` で読む:
//!   flux-middle の rty/expr.rs が「index out of bounds: the len is 0」で止まった (NtContinue の CONTEXT の
//!   拡張の部分、seh/context.rs)。match で分ける。
//! - match の腕の中で、組を並べた配列を回す for 文にもう一つの for 文を入れ子にする
//!   (`Mix::PackSigned(width) => { for (offset, source) in [(0, a), (per, b)] { for index in 0..per { .. } } }`):
//!   同じ match の別の腕の繰り返しと合わせて flux-infer の infer.rs が「impossible case reached」で
//!   止まった (PACKSSWB/PACKSSDW の詰め直し、sse/lanes.rs)。関数の本体に直に書いたもの
//!   (registry.rs、icons.rs) は止まらない。内側の繰り返しを関数に分けて二度呼ぶ。
//! - スライスの形で残りを名前に束ねる (`let [verb, name, rest @ ..] = words.as_slice() else { .. }`): Flux が
//!   「unsupported statement」(unsupported place `(*_53)[2:]`) で止まった (MCI の文字列の命令、winmm/mci.rs)。
//!   `first()`・`get(1)`・`get(2..)` で読む。
//! - 閉包の filter の後に閉包の flat_map を続ける (`let forcing = effects.iter().filter(|e| !matches!(..));` と
//!   `forcing.flat_map(|e| e.operands()).chain(..)`、または一つの行で `.filter(|..| ..).flat_map(|..| ..)`):
//!   flux-infer の projections.rs が「impossible case reached」で止まった (最適化の段の局所変数に置く値、tier.rs)。
//!   for 文と if で書く。
//! - 参照の型紙の閉包の flat_map の中で、もう一つの表を参照の型紙の閉包で写して組にする
//!   (`MODES.iter().flat_map(|&mode| rates.iter().map(move |&rate| (mode, rate))).nth(n)`): flux-infer の projections.rs が
//!   「ambiguous substitution」で止まった (画面のモードとレートの組、ddraw/query.rs)。番号を割った商と余りで二つの表を引く。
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
//! - `Some(列挙::列挙子(..))`・`Some(型 { .. })`・`Some((..))`・`Some(0)` で中身を分ける腕と条件付きの `None if ..` の腕を一つの match に並べる
//!   (`match handles.get(h) { Some(Object::Section(key, rights)) => .., None if h == 0 => .., .. }`): flux-refineck の
//!   place_ty.rs が「index out of bounds: the len is 0」で止まった (MapViewOfFile、kernel32/mapping.rs。ReleaseDC と EndPaint、user32/paint.rs。
//!   メニューの字詰めの行、build/menu.rs)。
//!   `None` の腕の `| None` を分けても止まった。組の中の `Some(定数)` (`(Some(ERROR), _)` と `(None, None) if cut`、write の行き先、
//!   sake-mac/src/calls.rs) でも止まった。条件を match の前に判定する。
//! - 列挙子の中の構造体の欄をさらに列挙子で分ける腕と、条件付きの腕を一つの match に並べる
//!   (`Kind::Surface(Surface { chain: Chain::Back { .. }, .. }) => ..` と `Kind::Device(device) if .. => ..`): flux-refineck の
//!   place_ty.rs が「index out of bounds: the len is 7 but the index is 9」で止まった (連鎖の裏の面の Release、ddraw/api.rs)。
//!   判定を関数に分けて match の前の if で分ける。
//! - `Some` の中の複数の列挙子を、同じ条件の腕と条件なしの腕で二度分ける (`Some(Object::Brush(_)) if in_use => .., Some(Object::Palette(_)) if in_use => ..,
//!   Some(Object::Brush(_) | Object::Palette(_)) => ..`): flux-refineck の place_ty.rs が「index out of bounds: the len is 1」で止まった
//!   (DeleteObject の答え、gdi32/deletion.rs)。`let Some` で `None` を先に片付け、列挙子を一度だけ分けて腕の中で if を使う。
//! - 何にも合う条件付きの腕と条件付きの Some の腕を一つの match に並べる (`match length { _ if !existed => .., Some(n) if how == X => .., .. }`):
//!   flux-refineck の type_env.rs が内部の誤りで止まった (CreateFileA、kernel32/open.rs)。組の中の Some の腕
//!   (`(Some(axis), place) if ..`、dinput8/mouse.rs) と、何にも合う組の腕 (`(a, b) if a == b`、user32/dialog/show.rs) でも
//!   止まった。条件を match の前の if で判定する。
//! - self の欄を写す if let に && で条件を続け、中で self のメソッドを呼ぶ (`if let Some(c) = self.coming && c.0 == h.0 { self.replace(..); }`):
//!   合流で E0999 で止まった (user32/input/activation.rs)。欄を先に写し、真偽値を作ってから分ける。
//! - 逆にした繰り返しを写して集める (`w.children.iter().rev().copied().collect()` と `pending.extend(w.children.iter().rev().copied())`):
//!   flux-infer の projections.rs が止まった (子孫をたどる、user32/family.rs)。添字を減らす while 文で積む。
//! - 表の値の繰り返しに、外の値を持ち込む閉包の filter を付けて返す (`fn f(&self, p: &P) -> impl Iterator<Item = &S>` の
//!   `self.sections.values().filter(move |s| ..)`): flux-infer の projections.rs が「impossible case reached」で止まった
//!   (ファイルを裏にする写像、kernel32/mapping.rs)。for 文と if で書く。
//! - 引数で受けた閉包を参照で `Option` の `and_then` に渡す (`fn f(change: impl Fn(P) -> Option<P>)` の `x.and_then(&change)`):
//!   flux-middle の queries.rs が「cannot generate default assoc refinement for extern trait」で止まった (写像の裏の
//!   道筋の付け替え、kernel32/mapping.rs)。名前のある関数で書く。
//! - 列挙の中の列挙と配列を一緒に分ける腕に条件を付けて並べる (`Packed::Bin(VectorBin::And | .., [a, b]) if a == b => ..` と
//!   `Packed::Pick(_, [a, b]) if a == b => ..`): flux-refineck の type_env.rs が「unexpected types」で止まった (128 ビットの値の簡約、
//!   sake-ssa の ir/vector.rs)。演算ごとの関数に分け、腕の中の if で分ける。
//! - 繰り返しを `Result` に入れて返す (`fn checked(text: &str) -> Result<impl Iterator<Item = &str>, String>`): flux-infer の projections.rs が
//!   「impossible case reached」で止まった (実機の出力の行、build/fold.rs)。集めた `Vec` を返す。
//! - Option を並べた繰り返しを flatten して写す (`self.slots.iter().flatten().copied()`): flux-infer の projections.rs が
//!   止まった (開いているハンドル、win/handles.rs)。for 文で Vec に積む。
//! - self のメソッドに self の欄の欄を渡して `?` で抜ける (`self.switch_to(self.procs.root)?;`): flux-refineck の
//!   place_ty.rs が止まった (プロセスを捨てる、win/procs/mod.rs)。先に `let root = self.procs.root;` で写す。
//! - 整数の範囲を、引数を写した閉包の filter で絞って返す (`fn members(set: Set) -> impl Iterator<Item = u8> { (0u8..8).filter(move |mm| ..) }`):
//!   flux-infer の projections.rs が「impossible case reached」で止まった (MM の集まりの番号、sake-wasm の tier/mmx.rs)。
//!   呼ぶ側で for 文と if で書く。
//! - 外の変数を進めながら借りを `Option` で返す閉包 (`let mut section = |id: u8| -> Option<&'a [u8]> { .. rest = ..; }`):
//!   止まらないが、解く条件が膨らむ (module を section に分ける、sake-wasm の batch.rs。この関数一つで crate の検査の
//!   半分)。読む位置を持つ型 (`Reader`) のメソッドにする。
//! - `Option` を可変で借りて返す関数ポインターを引数に取る (`kept: fn(&mut Handed) -> &mut Option<Handle>`): 借りた先を match で
//!   分けると「error jumping to join point」、先に返してから書くと「assignment might be unsafe」で止まった (覚えたハンドル、
//!   user32/station.rs)。どの欄かを列挙で渡し、読むのと書くのをメソッドに分ける。
//! - 同じ関数の名前を一つの呼び出しの二つの引数に渡す (`exchange(ctx, target, increased, increased)`): flux-middle の rty/mod.rs
//!   が「assertion `left == right` failed」で止まった (不可分の増減、kernel32/interlocked.rs)。違う関数や閉包なら通る。
//!   書き換え方を列挙で渡す。
//! - 自分を可変で借りる方法の引数で自分の欄を読み、その後で自分の欄へ直に書く
//!   (`self.moved(Travel { x: to.x.wrapping_sub(self.at.x), .. }); self.at = to;`): flux-refineck の place_ty.rs が
//!   「cannot unfold in `NoUnfold` mode」か「invalid field projection」で止まった (ホストのポインタの動き、
//!   user32/input/pointer.rs)。欄を先に変数へ読む。
//! - 組にまとめた `if let` の中で、切れ端の要素を名前で受ける (`if let (Some(slot), Some([_, unit])) = (..)`): flux-refineck の
//!   type_env.rs が「unexpected type with free vars」で止まった (UUID の文字列、ole32/guidtext.rs)。`get(i)` で一つ取り出す。
//! - if の合流で止まる形は `joins` に書いた。
//! - 借りた値の欄へ、`Some` の中身を型紙で選んだ真偽値を直に書く (`cur.stack_based = matches!(base, Some(Reg::Esp | Reg::Ebp));`):
//!   止まらないが、前の分かれ道の全ての組を場合分けして解き、メモリを 10 GB 使う (ModRM の読み取り、sake-cpu の decode.rs。
//!   CI の runner が途中で落ちた。PR #254)。名前のある関数の戻り値を書く。
//! - 参照を受け取って `impl Trait` を返す関数の注釈で、戻り値を `_` と書く (`#[flux_rs::spec(fn(&Self) -> _)]
//!   fn later(&self) -> impl Iterator<Item = u32>`): flux-fhir-analysis の struct_compat.rs が「index out of bounds」で止まった
//!   (装置の二つ目からの裏の面、win/d3d9/device.rs)。スライスか集めた `Vec` を返す。
//! - for の中で `&mut` で貸した変数を、後の `if let` の中で欄へ移す (`for .. { swap(.., &mut carried); } if let Some(flip) = .. { flip.front = carried; }`):
//!   「error jumping to join point」で止まった (裏の面の画素を回す、win/d3d9/present.rs)。`Option::take` で取り出し、条件なしに戻す。

mod apart;
mod arms;
mod breaks;
mod calls;
mod carried;
mod chains;
mod closures;
mod copies;
mod guards;
mod joins;
mod loops;
mod fielded;
mod mapped;
mod kept;
mod lending;
mod parts;
mod picks;
mod ranges;
mod slices;
mod lines;
mod picked;
mod nested;
mod nones;
mod opaque;
mod twice;

use self::lines::{matched_into_field, rest_binding_elsewhere, self_field_argument};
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
const PATTERNS: [(&str, &str); 13] = [
    (".map(Cow::Owned)", "Result の中身を列挙子の名前だけで Cow に包むと Flux が ICE で止まる (projections.rs の cannot infer substitution。? で取り出して Ok(Cow::Owned(..)) と書く)"),
    (".flatten().copied()", "Option を並べた繰り返しを flatten して copied で写すと Flux が ICE で止まる (projections.rs。for 文で Vec に積む)"),
    (".rev().copied()", "逆にした繰り返しを copied で写すと Flux が ICE で止まる (projections.rs。添字を減らす while 文で積む)"),
    (", [a, b]) if a == b =>", "列挙の中の列挙と配列を一緒に分ける腕に条件を付けると Flux が ICE で止まる (unexpected types。腕の中の if で分ける)"),
    (")).filter(|(_", "組を作る map の後に組の形の閉包の filter を続けると Flux が ICE で止まる (impossible case reached、gdi32 の字の画素の並べ方。for 文と if で書く)"),
    ("8).filter(move |", "整数の範囲を move の閉包の filter で絞った繰り返しを返すと Flux が ICE で止まる (impossible case reached。呼ぶ側で for 文と if で書く)"),
    (".and_then(&", "引数の閉包を参照で and_then に渡すと Flux が ICE で止まる (cannot generate default assoc refinement for extern trait。名前のある関数か if で書く)"),
    (".values().filter(move |", "表の値の繰り返しに外を持ち込む閉包の filter を付けて impl Iterator で返すと Flux が ICE で止まる (impossible case reached。呼ぶ側の for 文と if で選ぶ)"),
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

/// 二つの表の組を、参照の型紙の閉包の flat_map と map で作る行か。
///
/// # 契約
/// - 後: 「.flat_map(|&」の後に「.iter().map(move |&」がある行か
fn paired_tables(line: &str) -> bool {
    line.split_once(".flat_map(|&").is_some_and(|(_, rest)| rest.contains(".iter().map(move |&"))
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

/// `path` のファイルの crate を cargo flux が検査するか (Cargo.toml に `[package.metadata.flux]` がある)。
fn fluxed(repo: &Repo, path: &str) -> bool {
    path.split('/').nth(1).is_some_and(|name| repo.text(&format!("crates/{name}/Cargo.toml")).contains("[package.metadata.flux]"))
}

/// 製品のクレートに、Flux が止まる書き方が無い。
pub fn flux_ice(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        // sake の build script (build.rs と build/ 以下) も Flux が確かめる。
        let checked = path.contains("/src/") || path.starts_with("crates/sake/build");
        if checked && !path.starts_with("crates/sake-lint/") {
            report.of_file(path, text, fluxed(repo, path), one_file);
        }
    }
}

/// 一つのファイルを部分の規則へ渡す。`fluxed` は、crate を cargo flux が検査するか。
fn parsed(path: &str, text: &str, fluxed: bool, report: &mut Report) {
    guards::check(path, text, report);
    fielded::check(path, text, report);
    apart::check(path, text, report);
    nested::check(path, text, report);
    nones::check(path, text, report);
    twice::check(path, text, report);
    // cargo flux が見るのは印のある crate の、試験でない所だけ。
    if fluxed && !path.ends_with("/tests.rs") {
        copies::check(path, text, report);
        chains::chosen_then_mapped(path, &text.lines().collect::<Vec<_>>(), report);
        for (at, _) in text.lines().enumerate().filter(|(_, line)| line.contains(") -> Result<impl ")) {
            report.add(path, at.saturating_add(1), "繰り返しを Result に入れて返すと Flux が ICE で止まる (impossible case reached。集めた Vec を返す)");
        }
    }
    lending::check(path, text, report);
    closures::check(path, text, report);
    parts::check(path, text, report);
    slices::check(path, text, report);
    joins::check(path, text, report);
    opaque::check(path, text, report);
    carried::check(path, text, report);
    picks::check(path, text, report);
}

/// 一つのファイルの、Flux が止まる書き方。`fluxed` は、crate を cargo flux が検査するか。
fn one_file(path: &str, text: &str, fluxed: bool, report: &mut Report) {
    parsed(path, text, fluxed, report);
    let lines: Vec<&str> = text.lines().collect();
    calls::check(path, text, report);
    chains::check(path, &lines, report);
    mapped::check(path, &lines, report);
    arms::check(path, &lines, report);
    kept::check(path, &lines, report);
    picked::check(path, &lines, report);
    loops::check(path, &lines, report);
    for (at, _) in lines.iter().enumerate().filter(|(_, line)| paired_tables(line)) {
        report.add(path, at.saturating_add(1), "flat_map の中で別の表を参照の型紙の閉包で写すと Flux が ICE で止まる (ambiguous substitution。番号の商と余りで二つの表を引く)");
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
        if matched_into_field(line) {
            report.add(path, at.saturating_add(1), "Some の中身を型紙で選んだ真偽値を直に欄へ書くと Flux の解く条件が膨らみ、メモリを使い切る (名前のある関数の戻り値を書く)");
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
        if line.contains(".split(|") && line.contains(").skip(") {
            report.add(path, at.saturating_add(1), "閉包で分けたスライスの繰り返しに skip を続けると Flux が ICE で止まる (projections.rs の impossible case reached。for 文で部分を数える)");
        }
        if self_field_argument(line) {
            report.add(path, at.saturating_add(1), "self のメソッドに self の欄の欄をそのまま渡して ? で抜けると Flux が ICE で止まる (place_ty.rs。先に let で写してから渡す)");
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
            report.add(path, at.saturating_add(1), "スライスの get・get_mut に ..= の範囲を渡すと Flux が止まる (associated refinement `in_bounds` が無い。..n.saturating_add(1) か ..n.checked_add(1)? で渡す)");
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
        if line.contains("flux_rs::spec(fn(&") && line.trim_end().ends_with("-> _)]") {
            report.add(path, at.saturating_add(1), "借りた引数を取り、戻り値の型を `_` に任せる注釈で Flux が ICE で止まる (隠した型が借りた寿命を持つ。写せる値は値で渡す)");
        }
        if line.split_once(".extend(").is_some_and(|(_, rest)| rest.contains(".filter(|")) && !path.ends_with("/tests.rs") {
            report.add(path, at.saturating_add(1), "Vec::extend に閉包の filter の繰り返しを渡すと Flux が ICE で止まる (for 文で push する)");
        }
        if reassigned_match(line) {
            report.add(path, at.saturating_add(1), "`?` で抜ける呼び出しへの match を変数へ入れ直すと Flux が ICE で止まる (たどる繰り返しと作る繰り返しに分けるか、別の変数で受ける)");
        }
    }
}

/// 行に、スライスの `get`・`get_mut` の引数の中に `..=` の範囲を持つ呼び出しがあるか (`get(..=n)` も `get(a..=b)` も)。
fn inclusive_range_get(line: &str) -> bool {
    line.match_indices(".get(").chain(line.match_indices(".get_mut(")).any(|(at, call)| {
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

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-ice",
    kind: crate::Kind::Structure,
    about: "製品のクレートに、篩型の検査器 (Flux) が内部の誤りで止まる書き方 (組の形の引数の閉包を take_while に渡す、? で抜ける呼び出しへの match を入れ直す、組を並べる trait object の繰り返しを渡す、借りた中身を条件付きの腕で写す、同じ値の欄や複数の列挙子のガードを合流させる、欄の値を比べる型紙と条件付きの腕を並べる、列挙子を束ねる Some の腕と条件付きの None の腕を並べる、組の形の閉包の filter の後に組の参照の形の閉包の map や all を続ける、split で分けた文字列に閉包の filter を続ける、スライスの get に ..= の範囲を渡す、借りたスライスを配列の形で分ける、match の腕で組の配列の for 文に for 文を入れ子にする、他の crate から FXSAVE の像を読み込む結果を ? や .ok() で読む、注釈の中に impl Trait を書く、注釈の配列の長さに定数の名前を書く、match の腕の型紙で残りを名前に束ねる、篩型の注釈の参照に寿命を書く、関数の引数に閉包の trait object を取る、filter の次の行に filter_map を続ける、表の値に外を持ち込む閉包の filter を付けて返す、引数の閉包を参照で and_then に渡す、整数を並べる trait object の繰り返しを回す、同じ関数の名前を一つの呼び出しの二つの引数に渡す、組を直に持つ型へ Clone だけを導く、skip_while の後に take_while か skip を続ける、組の中で借りた切れ端を配列の型紙で分ける、注釈の配列の長さを数字で書く、self を可変で借りる方法の引数で self の欄を読んだ後で self の欄へ書く、スライスを chunk_by で分けて for で回す、欄の Some を次の行の条件と分けた後に同じ欄へ入れる、繰り返しの中でまだ無いことと ? で抜ける呼び出しをつないで同じ変数へ入れる、借りた値の欄を if let で分けて中で貸し手を使う、if と else の値の組の列挙子の引数で ? を使う、借りた引数を取る関数の戻り値の型を注釈で `_` に任せる、extend に閉包の filter を渡す) と、解く条件が膨らむ書き方 (外の変数を進めながら借りを返す閉包、Some の中身を型紙で選んだ真偽値を直に欄へ書く) を書かない",
    check: flux_ice,
    breaks: self::breaks::BREAKS,
};

/// 行の列を見る検査 `check` が、`text` から見つける数 (下のモジュールの試験が使う)。
#[cfg(test)]
fn found_in(check: fn(&str, &[&str], &mut Report), text: &str) -> usize {
    let mut report = Report::new("flux-ice");
    check("sample.rs", &text.lines().collect::<Vec<_>>(), &mut report);
    report.findings.len()
}
