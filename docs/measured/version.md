# version (ファイルの版の情報) の測定

## GetFileVersionInfoW・VerQueryValueW (verinfow.golden、808 日本語版、2026-12-20)

- GetFileVersionInfoSizeW は資源の長さの 2 倍 + 4 (0x138 → 0x274)。
- 全ての大きさの入れ物への GetFileVersionInfoW は GetFileVersionInfoA と全く同じバイトを書く (資源をそのまま写し、資源の長さの位置に "FE2X"、残りは触らない)。成功は最後のエラーを 0 にする。
- 資源の長さ - 1 (0x137) の入れ物への GetFileVersionInfoW は TRUE と最後のエラー 0 を返し、先頭の wLength を 0x98 (StringFileInfo の長さと同じ値) に縮める。縮め方の規則は測りきっていないので sake は止める (64 バイトの入れ物への GetFileVersionInfoA は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER、guest/krkrpaths.golden)。
- VerQueryValueW は道筋を大文字と小文字を区別せずに辿る。"\" は VS_FIXEDFILEINFO の位置 (0x28) と長さ 0x34、"\VarFileInfo\Translation" は値の位置と長さ 4、文字の値は木の中の UTF-16 の値そのものの位置と、終わりの 0 を含む文字数 ("1.2.3.4" → 8、"sake" → 5)。入れ物には何も書かない。成功は最後のエラーを 0。
- 無い道筋は FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND (0x715)、長さの出力に 0。

## 他のファイルの版の情報 (guest/verother.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- 実行ファイルを写したもの (拡張子 .exe・.dll) は、自分自身を尋ねるのと同じ大きさ (0x274) と中身。最後のエラーは 0。
- 版の情報の無いイメージは 0 と 0x715 (ERROR_RESOURCE_TYPE_NOT_FOUND)。文字のファイル・MZ で始まるだけのファイル・空のファイルは 0 と 0x714 (ERROR_RESOURCE_DATA_NOT_FOUND)。大きさの関数はハンドルの出力に 0 を書き、中身の関数は入れ物に触らない。

## 言語の選び方と読めないファイル (guest/verlangpick.golden、CI の windows-2025)

- 版の情報は種類 RT_VERSION・名前 1 の資源。言語は言語を指定しない FindResource と同じで、言語なし、画面の言語 (1033)、その主な言語 (9)、先頭の順。
- 版の情報が無い (名前が 1 でないだけでも) 実行ファイルは ERROR_RESOURCE_TYPE_NOT_FOUND。
- 無いファイル・無いディレクトリ・使えない名前は ERROR_FILE_NOT_FOUND。空の名前・ディレクトリ・書き手のいるファイル・共有を許さないファイルは ERROR_RESOURCE_DATA_NOT_FOUND。

## 全ての大きさより小さい入れ物 (guest/verroom.golden、CI の windows-2025)

- A 版も W 版も、書く資源の長さ n は (大きさ - 4) / 2 を 4 の倍数へ切り下げたもの。大きさが固定情報の終わり (92) より小さければ何も書かずに ERROR_INSUFFICIENT_BUFFER。
- 92 から 95 は根の wLength を n にして n バイトと "FE2X" を書き、FALSE と ERROR_INVALID_DATA。96 以上は同じものを書いて TRUE。n が 92 に届かなければ 92 バイトまで書き直す。
- 切り詰めた版の情報への VerQueryValue は、wLength が親を超える節を無いものとする (ERROR_RESOURCE_TYPE_NOT_FOUND)。
