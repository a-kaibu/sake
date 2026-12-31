# Public Suffix List

`rules.txt` は https://publicsuffix.org の一覧 (Mozilla Public License 2.0) の規則を一行に一つ並べたもので、crate `psl` 2.1.284 の
`data/rules.txt` をそのまま写した。`psl` は一覧を全て分岐のコードに展開して配る wasm を大きくするので、ここでは文字列のまま持ち、
`psl` は試験の相手 (dev-dependencies) にだけ使う。`psl` の版を上げるときは、このファイルも写し直す。
