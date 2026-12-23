# 篩型 (Flux)

製品の crate (sake、sake-arm64、sake-cli、sake-cpu、sake-crt、sake-gl、sake-guestmem、sake-host-fake、sake-host-native、sake-image、sake-isa、sake-jit、sake-linux、sake-meter、sake-macho、sake-files、sake-mac、sake-process、sake-mpeg1、sake-node、sake-ssa、sake-wasm、sake-wasmi、sake-win16、sake-win64、sake-x64) は全て
`[package.metadata.flux] enabled = true` を持ち、`scripts/ci/flux.sh` が CI で `cargo flux` を走らせる。
sake-lint の `flux-scope` が、全ての製品の crate で有効なこと、検査を外す属性が
`docs/exceptions.toml` の例外だけなこと、Flux が確かめられない trait object の持ち主
(`Box<dyn ..>`、`Rc<dyn ..>`、`Arc<dyn ..>`) と、組の欄を持つ構造体の導いた `Clone` (Copy でない) を
持たないことを照合する。Flux で確かめる crate の根 (lib.rs・main.rs) は全て `#[cfg(flux)] extern crate flux_core;`
で Flux の標準ライブラリの篩型 (`TryFrom`・`Range`・`checked_add` など) を読む (これも `flux-scope`)。読む crate と
読まない crate が混じると、`Option` などの篩型の形が crate ごとに食い違い、他の crate の関数を呼ぶ所で Flux が
内部の誤り (expr.rs の位置の範囲外) で止まる。整数の算術を篩型で確かめる crate は
`[package.metadata.flux] check-overflow = "strict"` で型の範囲を Flux に教える (sake-crt を除く全て。sake-crt は関数を持たない入れ物なので対象外)。
trait のメソッドの篩型を絞ったら、全ての実装にも同じかより強い注釈を書く (書かない実装は Flux が拒む)。

`cargo flux` は cargo の指紋で手抜きをする — Cargo.toml の metadata だけを変えても crate は再検査されず、
前の結果のまま "Finished" と出る (偽の緑)。check-overflow などの設定を変えたら crate のファイルに
触れて (touch) から走らせ、最初の strict の測定は必ず新しい検査が走ったことを時間と出力で確かめる。

## 全ての関数に篩型の注釈

製品の crate の、整数か切れ端・配列を引数か戻り値に持つ全ての関数 (試験と Kani の証明を除く) は `#[flux_rs::sig(..)]` か `#[flux_rs::spec(..)]` を持つ
(sake-lint の `flux-signed`)。整数を受けるか返す関数の注釈は、値の範囲や関係を `{v: ..}`・`[..]`・`requires`・
`ensures` で絞る (絞らない注釈は違反。どの値もありうるなら、文書に「篩型で絞らない: 理由」の行を書く)。まだ書いていない関数は docs/flux-pending.txt (`cargo run -q -p sake-lint -- flux-pending`
の出力の形) に載せたものだけで、台帳は減る一方: 注釈を書いたら行を消し、新しい関数は台帳に足せない。

台帳は篩型を書く順の節に分かれる (レビュー 4db864a F08。sake-lint の `flux_sigs::Priority` がファイルを節に振り、
行が別の節にあれば違反)。上の節から減らす。

1. ゲストのメモリの境界と番地の変換 (mem・PE の配置・Env の ABI・VirtualAlloc/Heap/Global・sake-wasm の abi/fast・wasmi・Node の import/export)
2. CPU の状態と例外からの戻り (sake-cpu・SEH・例外・コールバック・スレッド)
3. GDI・COM・カーネルのオブジェクトの寿命 (ハンドルの表・kernel32・gdi32・ole32・oleaut32・ddraw・dsound)
4. JIT の無効化と予算 (sake-wasm・sake-ssa)
5. 残り
契約 (docs/contracts.md) の「前」を篩型が守るなら `@flux` を付ける。

## 算術の桁あふれ (check-overflow = "strict")

`check-overflow = "strict"` の crate では、Flux が整数の算術 (`+`・`-`・`*`・負の符号) に桁あふれの
無いことを要求する。値の範囲が篩型で見えればそのまま通る。見えなければ、次の流儀で書く (sake-cpu):

- **整数の広げ方は信頼済みの変換を使う**。`From::from` は flux-core に extern spec が無く、Flux が値を
  追えない。`u8_to_usize`・`u16_to_i32`・`count_to_i32` など (sake-cpu の lib.rs) は値と範囲を仕様に持ち、
  試験が全入力で確かめる。`as` は clippy の as_conversions で禁じてあるので使わない。
- **取り出す関数の戻り値に範囲を書く**。例: `F80::unpack` は指数を `-63` から `32767` に絞る。下流の
  指数の足し引き (積・商の指数の合成など) は、その範囲から Flux が桁あふれの無いことをそのまま証明する。
- `leading_zeros`・`trailing_zeros` は flux-core が `BITS` 以下と述べるので、`count_to_i32` に通せば
  範囲が残る。`try_from(..).unwrap_or(..)` の連鎖は `unwrap_or` の extern spec が値を落とすので途切れる。
- **右シフトは Flux が知らない**。桁の取り出しには 2 の冪での除算・剰余を使うと範囲が残る (下の表参照)。
- **割り算の結果の範囲は Flux が追わない**。半分にした指数など、割り算の後の加減は `wrapping_*` にする。
- **ビットの並びの算術は `wrapping_*` で書く**。仮数の分解した積やずらした和は、桁あふれが数学的に
  無くても (例: 64 ビットずつの部分の積は 128 ビットに収まる)、ビットの取り出しを Flux が追えないので
  証明できない。値はビットの入れ物で実際には決して回らない — 正規化の不変条件はコメントと試験
  (x86-oracle・testfloat) が持ち、`wrapping_*` はその旨を明示した形。
- 結果の範囲が入力だけで決まる場所では、`i32` の算術を `i64` に広げてから行うと桁あふれを証明できる
  (`i32_to_i64` に通せば値が残る)。
- **定数どうしの算術は `const` の初期化へ移す**。`u64::from(SYSTEM_LAST - SYSTEM_FIRST) + 1` のような
  定数の式は、Flux が名前のある定数の値を追えないので関数の中では証明できない。`const SYSTEM_SPAN: u32 = SYSTEM_LAST - SYSTEM_FIRST + 1;`
  のように小さい型のまま定数にすると rustc の定数の評価が桁あふれを確かめ (定数の評価はあふれると誤りになる)、
  使う所で `u64::from(SYSTEM_SPAN)` と広げるだけなので Flux は算術を検査しない
  (`u64::from` は定数の中では呼べない — 条件つき定数の関連関数)。

## Flux が扱えない書き方

固定した版の Flux は、次の書き方で内部の誤り (ICE) を出すか、正しいのに拒む。同じ意味の別の書き方に
してある。CI の `cargo flux` が落ちるので、同じ書き方を戻せば見つかる。

| 書き方 | 代わり |
| --- | --- |
| `Box<T>` から `Box<dyn Trait>` への変換 | 持ち主は具体的な型 (実行器の関連型 `Executor::Region`)、渡すときは借り (`&mut dyn Region`) |
| trait object の呼び出しの結果へ `Result::is_err` | `match` で `Ok`・`Err` を見る |
| 他の crate の `Bus` のメモリの読み (`bus.fetch(..)`・`bus.load(..)`) の結果へ `.ok()?`・`.is_err()` | `match` で `Ok`・`Err` を見る (名前のある関数 `word_at`) |
| 計測器の借り (`self.executor.meter()` の `Option<&mut dyn Meter>`) を閉包 (`and_then`) で読む | `match` で `Some`・`None` を見る |
| 内容を置く領域の借り (`region: &mut dyn Region`) のメソッドを閉包の中で呼ぶ (`.map(|end| region.reserve(end))`) | `let .. else` で値を先に取り出してから呼ぶ |
| 引数に生の関数の型 (`for<'a> fn(..)`) を持つ欄のある構造体の、他の欄を読む | 関数を名前のある型 (`Handler`) に包む |
| 総称の trait の上の、全ての寿命についての境界 (`for<'a> Engine<Memory<'a>>`) を通した関連型 | 寿命を持つ型をメソッドの総称へ移す (`fn call<B: Backing>`) |
| 閉包で選ぶ繰り返し (`filter`、`min_by_key`、`take_while`) を続けたもの | `for` で数える・集める、集めてから `retain` で残す。条件を一つの閉包にまとめた `any` は通る |
| 繰り返しの中で、`?` で抜ける呼び出しへの match の値を変数へ入れ直し、腕で `&mut` のメソッドを呼ぶ (`at = match child(..)? { .. None => registry.add(..) }`) | あるものをたどる繰り返しと、作る繰り返しに分ける (lint flux-ice) |
| 切れ端の型紙 (`[first, tail @ ..]`、`Some([unit])`) | `split_first`、`first`・`get` で位置を読む |
| ビットごとの演算の範囲の性質 (`x & mask <= mask`、小さい値を `|`・`<<` で組み立てた番号の収まり) | 収まることは文書と試験の約束にし、注釈は値を素通しにする (篩型で絞らない理由に書く) |
| `windows(n)` の幅を `!v.is_empty()` で確かめる | 幅を変数にして `width > 0` で比べる |
| 組の欄 (`(i32, i32)`) を持つ型の導いた `Clone` (写せる型でも、総称なら欄ごとに写すので同じ) | 写せる欄は写して作る `Clone` の実装か、組の代わりに名前のある構造体 |
| 可変の借りを含む組の型紙 (`if let (Stream::Out, Some(b)) = (stream, &mut self.bench)`) | 条件を分けて `matches!(..) && let Some(b) = self.bench.as_mut()` |
| 借りた欄を `match` で読みながら、同じ欄へ書く | 先に `let owner = section.owner;` で写す |
| 同じ値の別の欄を `Some` の条件で読み、腕の本体でその値のメソッドを呼ぶ (`match b.playing { Some(p) if b.active => b.advance(p), .. }`) | 条件を先に判定し、`let Some(p) = b.playing else { .. };` で取り出す。通知走査は読み取りだけの関数に分けた (lint flux-ice) |
| 同じ列挙型の複数の種類を同じ条件の有無で二度ずつ分ける (`Brush::Solid(c) if mono` と `Brush::Solid(c)` など) | 種類を一度ずつ分け、各腕の中で `if mono` を判定する。ブラシの配列をバイト列に変えても型の合流で止まった (lint flux-ice) |
| 欄の名前で分ける列挙子を条件付きの腕で分け、後の条件なしの腕で欄の型の違う他の列挙子と `\|` でまとめる (`Effect::XmmLoad { xmm, lane } if lane == want => ..` の後の `Effect::XmmLoad { .. } \| Effect::LoadLane { .. } => ..`、`(Kind::Key { .. } \| Kind::Mouse { .. }, true) if .. =>` の後の同じ組; incompatible base types) | 列挙子を一度だけ分け、腕の中で `if` を判定する (lint flux-ice) |
| `Some` の中身を型紙で分ける腕と、条件付きの `None` の腕を一つの `match` に並べる (`Some(WindowDc { kind: DcKind::Own, .. }) => ..`・`Some((true, kind)) => ..` と `None if released => ..`; place_ty.rs の index out of bounds) | `let Some(window) = .. else { .. };` で `None` を先に片付け、条件はその中の `if` で判定する (lint flux-ice) |
| `Some` の中の複数の列挙子を、同じ条件の腕と条件なしの腕で二度分ける (`Some(Object::Brush(_)) if in_use`・`Some(Object::Palette(_)) if in_use` と後の `Some(Object::Brush(_) \| Object::Palette(_))`; place_ty.rs の index out of bounds) | `let Some(object) = object else { .. };` で `None` を先に片付け、列挙子を一度だけ分けて腕の中で `if` を判定する (lint flux-ice) |
| 自分を可変で借りる方法の引数で自分の欄を読み、同じ並びの後で自分の欄へ直に書く (`self.moved(self.at.x); self.at = to;`; place_ty.rs の cannot unfold in `NoUnfold` mode か invalid field projection。書き込みが無いか、欄の中の欄へ書くなら止まらない) | 欄を先に変数へ読む (`let from = self.at; self.at = to; self.moved(from.x);`) |
| `Some` の中身を型紙で選んだ真偽値を直に欄へ書く (`cur.stack_based = matches!(base, Some(Reg::Esp \| Reg::Ebp));`)。前の分かれ道の全ての組を場合分けし、一つの関数に 10 GB と 7 分を使う | 名前のある関数の戻り値を書く (`on_the_stack(base)`) |
| 自分を可変で借りる方法の引数の中で、自分の欄の先の欄を読む (`self.push(width, self.old.cpu.flags.pushed())`)。腕の多い `match` の合流で type_env.rs の unexpected types: `Run` - `Run { .. }` | 引数の値を先に変数へ読む (`let flags = self.old.cpu.flags.pushed(); self.push(width, flags)`) |
| 写せる値の待ちを `&mut` で型紙に分けて、枝を進めた後で書く | 写して書き換えた全体を置き直す |
| `self.f(.., self.g, ..)` (受け手を借りたまま引数で同じ値の欄を読む) | 先に `let field = win.field;` |
| 同じ関数の中で、`self` の欄を腕の条件 (`Lazy(lazy) if !self.loop_full`) で読み、後で `self.op(.. local(self.block, v) ..)` | 欄を先に写し (`let block = self.block;`)、積む局所変数を集めてから `self.op` を呼ぶ |
| 組を並べる trait object の繰り返し (`&mut dyn Iterator<Item = (Value, u32)>`) を閉包の引数にする | 具体的な型のまま `demand(block, ..)` へ渡し、結果だけを閉包で読む (lint flux-ice) |
| 表の借りへの match の条件付きの腕で中身を写す (`Some(metric) if metric.first <= index => *metric,`) | `let Some(metric) = TABLE.get(i).copied() else { .. }` で写してから比べる (lint flux-ice) |
| 箱の中身を `*self.inner` で分ける | `let Session { inner, .. } = self;` で取り出してから分ける |
| `a >> BITS` (固定した版は右シフトを知らない) | `a / PAGE` (2 の冪の定数で割る) |
| `if x == Enum::V { a } else { b }` を呼び出しの引数の中に直接書く (UnsolvedEvar) | 比べた結果を先に `let down = x == Enum::V;` に入れる |
| 外の変数を進めながら借りを返す閉包 (`let mut f = |..| -> Option<&..>`。止まらないが解く条件が膨らむ) | 読む位置を持つ型のメソッド (lint flux-ice) |
| 二重の繰り返しの中で、`?` で抜けるメソッドの答えを変数へ入れ直す (`last = self.number_after(needed, last)?;`) | 次の対象を探す関数と、一重の繰り返しに分ける (`number_needs`・`number_next`、lint flux-ice) |
| 借りた先を分ける `match` の腕の中で、同じ借りた先へ入れる (`match *slot { Some((seen, value)) if seen == *raw => value, Some(_) \| None => { .. *slot = Some(..); value } }`; `error jumping to join point`) | 写した値を `if` で分け、入れるのは分けた後にする (gdi32/draw/pixel.rs、lint flux-ice) |
| 欄の `Some` を分けた後、無いときに同じ欄へ入れる (`let wake = if let Some(wake) = lock.wake { .. } else { .. lock.wake = .. }`) | 欄を変数へ写してから分け、作って覚える関数にする (`loader_wake`、lint flux-ice) |
| `Option` の並びを平らにして写す (`edges.get(at).into_iter().flatten().copied()`) | `if let` と `for` で積む (lint flux-ice) |
| 座標から構造体を返す総称の閉包 (`plot<F: Fn(i32, i32) -> Rgb>`) | 色の並び (`&[Vec<Rgb>]`) を渡す (lint flux-ice) |
| 切れ端の `get(a..=b)` (`in_bounds` の篩型が無い) | `get(a..b.checked_add(1)?)` (lint flux-ice) |
| `(1 << BITS) - 1` を式の中で | 名前のある定数 (`PAGE_LAST`) |
| 閉包の中で `?` を続ける (`env.mem(.., \|mem\| { ..?; ..? })`) | 名前のある関数 (`push_frame`) を閉包から呼ぶ |
| 借りたオブジェクトの型紙の枝の中から `return` で抜ける | 枝で止める理由 (`Option<End>`) を決め、`match` の後で抜ける |
| 借りたオブジェクトの `match` の条件付きの腕 (`Some(..) if ..`) から `win.fail` で抜ける (uncaught panic) | `match` の前の `if` で確かめて抜ける (lint flux-ice) |
| flat_map の中で別の表を参照の型紙の閉包で写す (`a.iter().flat_map(\|&x\| b.iter().map(move \|&y\| (x, y))).nth(n)` — ambiguous substitution) | 番号を割った商と余りで二つの表を引く (lint flux-ice) |
| `Some(列挙::列挙子(..))`・`Some(型 { .. })`・`Some((..))`・`Some(&x)`・`Some(0)` で中身を分ける腕と、条件付きの `None if ..` の腕を一つの `match` に並べる (place_ty.rs の index out of bounds) | `None` の条件を `match` の前の `if` で判定する (lint flux-ice) |
| 列挙子の中の構造体の欄をさらに列挙子で分ける腕 (`Kind::Surface(Surface { chain: Chain::Back { .. }, .. })`) と条件付きの腕を一つの `match` に並べる (place_ty.rs の index out of bounds) | 判定を関数に分けて `match` の前の `if` で分ける (lint flux-ice) |
| 注釈の中の定数の総称の宣言 (`fn<const N: usize>(&[u8; N])` — 構文の誤り) | 宣言を書かずに `N` を使う (lint flux-signed) |
| 組の同じ所を `Some(列挙::列挙子)`・`Some(定数)` で分ける腕と、条件付きの `None` の腕を一つの `match` に並べる (`(WM_LBUTTONUP, Some(Hold::Mouse)) => ..` と `(WM_KEYDOWN, None) if .. => ..`; place_ty.rs の index out of bounds) | 条件を真偽値にして組に加える (lint flux-ice) |
| `Some(列挙::列挙子)` で分ける腕と、条件付きの `None if ..` の腕を一つの `match` に並べる (place_ty.rs の index out of bounds) | `None` を `let .. else` で先に分ける (lint flux-ice) |
| 関数の引数に閉包の trait object (`v: &dyn Fn(Value) -> String`) を取って呼ぶ (assertion `left == right`) | 閉包は呼ばれる関数の中で作る (lint flux-ice) |
| build script の閉包の中で組の形の閉包の `.iter().filter(\|(..)\| ..)` (impossible case reached) | 名前のある関数の `for` 文で集める (lint flux-ice) |
| 注釈の中に `impl Trait` (`#[flux_rs::spec(fn(.., impl Fn(..) -> ..) -> ..)]` — flux-desugar の desugar.rs が unwrap で止まる) | 総称の引数にする (`fn f<F: Fn(..) -> ..>(..)`、注釈には `F` と書く) (lint flux-ice) |
| 注釈の中に寿命つきの参照 (`&'static str`) | 寿命を書かない (`&str`) — 実装の型は `&'static str` のまま (lint flux-ice) |
| 注釈の中の型に寿命の引数 (`Ctx<'_, '_, Kernel32>`・`abi::Batch<'_, '_>`・`Env<'_>` — 構文の誤り) | 寿命を書かない (`Ctx<Kernel32>`・`abi::Batch`・`Env`。型の総称の引数は書く — `Ctx` だけだと generic argument が足りないと拒む) |
| 注釈の中に `dyn Trait` (構文の誤り) | 実装を総称の引数 (`<R: Region + ?Sized>`、`?Sized` で `dyn` の呼び出し側も通る) にして注釈には `R` と書く。注釈の中に `impl Trait` と書くのも引数・戻り値のどちらでも desugar の unwrap で止まるので駄目 (lint flux-ice) |
| 注釈の配列の大きさに 16 進 (`[u8; 0x2CC]` — `expected usize`) | 10 進にする (`[u8; 716]`) |
| 注釈の配列の大きさに定数やその式 (`[u8; FACE_LEN - 1]`・`[i32; BLOCK]`・`[u8; Message::LEN]` — 「`constant` not supported」か構文の誤り。10 進の値に書き換えても、注釈は定義と形が同じことを求められるので「expected a refinement of `[u8; FACE_LEN - 1]`」と拒む) | 大きさを `_` にする (`[u8; _]` — どの大きさにも合う。総称の大きさ `[u32; N]` はそのままでよい) |
| 組を返す条件の枝の合流 (`if let Some((next, end)) = ..` の中で更に `if let` を重ね、組の `Option` を枝ごとに変える — `error jumping to join point`。連鎖を条件だけに直しても、入れ子の `if` に分けても同じ) | 判定を一つの小さい関数に閉じる (`fn fits_in(..) -> Option<(..)>` — 検査は関数ごとなので、合流を関数の中に隔離する) |
| 注釈の受け手に `mut self` (構文の誤り) | `Self` と書く (`&self` は `&Self`、`&mut self` は `&mut Self`) |
| `match` の腕が一方は `get(..).unwrap_or(x)` の連鎖、一方は裸の値 (`error jumping to join point` — 腕ごとに違う篩型の合流を組めない) | 腕を無くして一本の連鎖にする: 分岐の中身を `map_or` で先に計算し、`get(..).unwrap_or(..)` は一回だけ書く |
| 借りた引数を取り、`impl Iterator` を返す関数の注釈の戻り値を `_` にする (`#[flux_rs::spec(fn(&Outline) -> _)]` — struct_compat.rs の index out of bounds) | 写せる値は値で渡す (`fn(Outline) -> _`) (lint flux-ice) |
| `Vec::extend` に閉包の `filter` の繰り返しを渡す (`roots.extend(regs.into_iter().filter(\|value\| ..))` — projections.rs の impossible case reached) | `for` 文で `push` する (lint flux-ice) |
| CPU の種類を決めた所 (`Block<X86>`) で、種類ごとの型の欄を直に読むか書く (`step.after.flags`・`builder.effects.push(..)` — `implicit downcast of non-struct: Alias`・`incompatible base types: .. as Isa>::State`) | 種類を総称の引数にした関数を通す (`step.after().flags`・`builder.effect(..)`)。関数の戻り値の型は Flux が実際の型に直す |
| 参照を受け取って `impl Iterator` を返す関数の注釈で、戻り値を `_` と書く (`fn(&Self) -> _` — struct_compat.rs の index out of bounds。参照を受け取らなければ通る) | スライスか集めた `Vec` を返す (lint flux-ice) |
| for の中で `&mut` で貸した変数を、後の `if let` の中で欄へ移す (`error jumping to join point`) | `Option::take` で先に取り出し、貸した後で条件なしに戻す (lint flux-ice) |
| 特性の関数の戻り値に `impl Iterator` (`unexpected opaque type found in desugaring`) | 関連型にして、実装が名前のある型を書く (`type Operands: Iterator<Item = Value>`) |
