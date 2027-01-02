# AppKit の実機の値

## 開くパネルと保存のパネル (`NSOpenPanel`・`NSSavePanel`)

macOS 26 (GitHub の macos-26-intel)、2026-12-31。kikizake の workflow `macos.yml` の job `objc` で、パネルを走らせずに値を読んだ (run 52933820815)。

| | 保存 | 開く |
| --- | --- | --- |
| `title`・`prompt` | `Save` | `Open` |
| `message` | 空 | 空 |
| `nameFieldLabel` | `Save As:` | nil |
| `nameFieldStringValue` | `Untitled` | `Untitled` |
| `canCreateDirectories` | YES | NO |
| `canChooseFiles`・`canChooseDirectories`・`allowsMultipleSelection` | | YES・NO・NO |

CI の実機では `runModal` がパネルのサービスの起動に失敗し、その知らせの `NSAlert` がアイコンサービスを待って戻らない。走らせた後の値は測れていない。パネルのサービスは初めの起動が遅く、待たずに読んだ値は nil になる回がある。

### 実機で確かめていない動き

次は Apple の文書と macOS の画面の動きに従って作った。実機で測ったら直す。

- `runModal` は決めると 1、取り消すと 0。走っている間、ほかの窓は操作できず、共通のモードのタイマーだけが鳴る。
- 開くパネルは、種類の合わないファイルを選べない。何も選ばずに決められるのは、ディレクトリを選べるときだけで、開いているディレクトリを返す。
- 保存のパネルは、拡張子の無い名前に `allowedFileTypes` の初めの拡張子を足す。拡張子は大文字と小文字を区別しない。有る名前は置き換えるかを聞く。
- 画面の木: 一覧はディレクトリの名前の一覧の枠で、ディレクトリは後ろに `/`。上へは `Enclosing Folder` のボタン。ディレクトリは押すと中に入り、選べるディレクトリは一度で選び、もう一度で入る。複数を選べるときは押すたびに付け外しする。
- `directoryURL` が無いか無い道なら `~/Documents`。`~/Desktop`・`~/Documents`・`~/Downloads` は聞かれたときに作る。

止める (測っていない) 形: 許していない別の拡張子の付いた名前、`/` のある名前と点で始まる名前、ディレクトリと同じ名前、相対の道の `fileURLWithPath:`。

## 標準の設定 (`NSUserDefaults`)

実機の記録は `guest/mac/golden/appkit-defaults.stdout` (kikizake の `mac/objc/appkit-defaults.m`)。

- `boolForKey:` が文字列を真にするのは、大文字と小文字を区別せず `yes`・`true`・`1` そのもののときだけ。数は 0 でなければ真。
- `integerForKey:` が文字列を読むのは、空白と改行の後に符号・空白・数字だけが終わりまで続くときで、`int` の範囲に収める。そうでなければ 0。
- `floatForKey:`・`doubleForKey:` は空白とタブの後の十進の数の先頭を読む。改行・16 進・`inf`・`nan` は読まない。

始めの利用者のディレクトリは空なので、プロセスの初めに設定は無い。

止める (測っていない) 形: ASCII でない文字や `\r` を含む文字列を数として読むこと、プロパティリストの物でない値、64 より深い入れ子。
