# 関数の契約

`# 契約` の節は書かなくてよい。守りは型・Flux・試験が持つ。試験や証明で確かめている約束を文書に残すときだけ、
確かめているものを印で添える。

```rust
/// 出した順で最も古い `Effect` を取り出す。
///
/// # 契約
/// - 後: 席を一つ空ける @test(apply_is_the_same_as_calling_the_method)
pub fn poll_effect(&mut self) -> Option<Effect> {
```

| 印 | 指すもの |
| --- | --- |
| `@test(名前)` | 試験の関数。`crate::binary module::name` でも指せる |
| `@kani(名前)` | Kani の証明 |

sake-lint の `evidence-marks` は、印の指す試験と証明が実在することだけを確かめる。文と本体が食い違わないかは
確かめない。

## 書かない行

何も言わない行は書けない。PR の CI (`sake-ci scope`) は、その PR が変えたファイルに足した行だけを落とす。main に残った行は、
後の削除の PR がまとめて消す。

- 「篩型で絞らない」で始まる段落
- 印の無い `変える:`・`拒む: なし`・`失敗: 何も変えない`・`失敗: 変えうる … 途中で止まる` (`# 契約` の節の中)
- 条項の無い `# 契約` の見出し

消すのは一つの命令で、他の行には触れない。

```sh
cargo run -q -p sake-lint -- strip ファイル...
```

まだ消していない crate は [filler-pending.txt](filler-pending.txt) に一行ずつ書き、検査しない。消した crate は行を消す。
消し終えていない枝は、自分の変更をコミットしてから、次の形で main を取り込む。合わせる三つの版を先に `strip` にかけるので、
消した行は衝突にならない。

```sh
git fetch origin main
git worktree add --detach /tmp/sm origin/main
cargo build -q --locked --profile test -p sake-lint --manifest-path /tmp/sm/Cargo.toml --target-dir /tmp/st
echo '*.rs merge=strip' > /tmp/sattr
git -c core.attributesFile=/tmp/sattr -c merge.strip.driver='/tmp/st/debug/sake-lint strip %O %A %B && git merge-file %A %O %B' merge --no-edit origin/main
git worktree remove --force /tmp/sm
```
