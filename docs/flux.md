# 篩型 (Flux)

製品の crate (sake、sake-cli、sake-cpu、sake-crt、sake-guestmem、sake-host-fake、sake-host-native、sake-jit、sake-meter、sake-node、sake-ssa、sake-wasm、sake-wasmi) は全て
`[package.metadata.flux] enabled = true` を持ち、`scripts/ci/flux.sh` が CI で `cargo flux` を走らせる。
sake-lint の `flux-scope` が、全ての製品の crate で有効なこと、検査を外す属性が
`docs/exceptions.toml` の例外だけなこと、Flux が確かめられない trait object の持ち主
(`Box<dyn ..>`、`Rc<dyn ..>`、`Arc<dyn ..>`) と、組の欄を持つ構造体の導いた `Clone` (Copy でない) を
持たないことを照合する。Flux で確かめる crate の根 (lib.rs・main.rs) は全て `#[cfg(flux)] extern crate flux_core;`
で Flux の標準ライブラリの篩型 (`TryFrom`・`Range`・`checked_add` など) を読む (これも `flux-scope`)。読む crate と
読まない crate が混じると、`Option` などの篩型の形が crate ごとに食い違い、他の crate の関数を呼ぶ所で Flux が
内部の誤り (expr.rs の位置の範囲外) で止まる。整数の算術を篩型で確かめる crate は
`[package.metadata.flux] check-overflow = "strict"` で型の範囲を Flux に教える (sake-guestmem)。
trait のメソッドの篩型を絞ったら、全ての実装にも同じかより強い注釈を書く (書かない実装は Flux が拒む)。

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
| `windows(n)` の幅を `!v.is_empty()` で確かめる | 幅を変数にして `width > 0` で比べる |
| 組の欄 (`(i32, i32)`) を持つ型の導いた `Clone` | 写せる欄は写して作る `Clone` の実装 |
| 可変の借りを含む組の型紙 (`if let (Stream::Out, Some(b)) = (stream, &mut self.bench)`) | 条件を分けて `matches!(..) && let Some(b) = self.bench.as_mut()` |
| 借りた欄を `match` で読みながら、同じ欄へ書く | 先に `let owner = section.owner;` で写す |
| 同じ値の別の欄を `Some` の条件で読み、腕の本体でその値のメソッドを呼ぶ (`match b.playing { Some(p) if b.active => b.advance(p), .. }`) | 条件を先に判定し、`let Some(p) = b.playing else { .. };` で取り出す。通知走査は読み取りだけの関数に分けた (lint flux-ice) |
| 同じ列挙型の複数の種類を同じ条件の有無で二度ずつ分ける (`Brush::Solid(c) if mono` と `Brush::Solid(c)` など) | 種類を一度ずつ分け、各腕の中で `if mono` を判定する。ブラシの配列をバイト列に変えても型の合流で止まった (lint flux-ice) |
| 写せる値の待ちを `&mut` で型紙に分けて、枝を進めた後で書く | 写して書き換えた全体を置き直す |
| `self.f(.., self.g, ..)` (受け手を借りたまま引数で同じ値の欄を読む) | 先に `let stack = win.default_stack;` |
| 同じ関数の中で、`self` の欄を腕の条件 (`Lazy(lazy) if !self.loop_full`) で読み、後で `self.op(.. local(self.block, v) ..)` | 欄を先に写し (`let block = self.block;`)、積む局所変数を集めてから `self.op` を呼ぶ |
| 組を並べる trait object の繰り返し (`&mut dyn Iterator<Item = (Value, u32)>`) を閉包の引数にする | 具体的な型のまま `demand(block, ..)` へ渡し、結果だけを閉包で読む (lint flux-ice) |
| 表の借りへの match の条件付きの腕で中身を写す (`Some(metric) if metric.first <= index => *metric,`) | `let Some(metric) = TABLE.get(i).copied() else { .. }` で写してから比べる (lint flux-ice) |
| 箱の中身を `*self.inner` で分ける | `let Session { inner, .. } = self;` で取り出してから分ける |
| `a >> BITS` (固定した版は右シフトを知らない) | `a / PAGE` (2 の冪の定数で割る) |
| `if x == Enum::V { a } else { b }` を呼び出しの引数の中に直接書く (UnsolvedEvar) | 比べた結果を先に `let down = x == Enum::V;` に入れる |
| 切れ端の `get(a..=b)` (`in_bounds` の篩型が無い) | `get(a..b.checked_add(1)?)` (lint flux-ice) |
| `(1 << BITS) - 1` を式の中で | 名前のある定数 (`PAGE_LAST`) |
| 閉包の中で `?` を続ける (`env.mem(.., \|mem\| { ..?; ..? })`) | 名前のある関数 (`push_frame`) を閉包から呼ぶ |
| 借りたオブジェクトの型紙の枝の中から `return` で抜ける | 枝で止める理由 (`Option<End>`) を決め、`match` の後で抜ける |
| 借りたオブジェクトの `match` の条件付きの腕 (`Some(..) if ..`) から `win.fail` で抜ける (uncaught panic) | `match` の前の `if` で確かめて抜ける (lint flux-ice) |
| 関数の引数に閉包の trait object (`v: &dyn Fn(Value) -> String`) を取って呼ぶ (assertion `left == right`) | 閉包は呼ばれる関数の中で作る (lint flux-ice) |
| build script の閉包の中で組の形の閉包の `.iter().filter(\|(..)\| ..)` (impossible case reached) | 名前のある関数の `for` 文で集める (lint flux-ice) |
