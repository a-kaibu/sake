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
| `@test(名前)` | 試験の関数。試験の一覧 (docs/tests.txt) の行 `crate::binary module::name` でも指せる |
| `@kani(名前)` | Kani の証明 |

sake-lint の `evidence-marks` は、印の指す試験と証明が実在することだけを確かめる。文と本体が食い違わないかは
確かめない。
