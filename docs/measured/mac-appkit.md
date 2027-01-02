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

## 文字列の検索と書き換え (`NSString`・`NSMutableString`)

実機の記録は `guest/mac/golden/appkit-string.stdout` (kikizake の `mac/objc/appkit-string.m`)。

- 端に付く検索 (`NSAnchoredSearch`) の置き換えは、端から続く一致を全て置き換える。後ろからの検索は、後ろから重ならない一致を取る。
- 空の文字列は見つからない (`NSNotFound`、長さ 0)。
- `stringByAppendingPathComponent:` は続く `/` を一つにし、終わりの `/` を除く。
- 辞書の鍵、標準の設定の値、`copy` は書き換えられる文字列の写しを持ち、配列は同じ物を持つ。

止める (測っていない) 形: 1・2・4・8 の他の検索の指定、`NSLiteralSearch` でない検索で結合する文字などを含む文字列、大文字と小文字が一文字どうしで対にならない文字を区別せず探すこと、2^20 を超える長さへの書き換え。

## 定数の文字列と矩形の関数

実機の記録は `guest/mac/golden/appkit-constants.stdout` (kikizake の `mac/objc/appkit-constants.m`)。

- 定数の文字列の中身は名前と同じとは限らない (`NSFontAttributeName` は `NSFont`、`NSWorkspaceRecycleOperation` は `recycle`)。
- `NSIntersectsRect` はどちらかに面積が無ければ偽。`NSPointInRect` は小さい側の辺を含み、大きい側の辺を含まない。
- `NSDivideRect` は辺の長さまでを切り取る。負の量はそのまま引く。

この定数で名指しできる窓と文字の知らせは、送る所を測っていないので、通知センターへの登録は止める。

## 実行時の関数と弱い参照 (kikizake `mac/objc/appkit-runtime.m`)

- `class_getName(nil)` は "nil"、`class_getInstanceSize(0)` は 0、`object_getClass(nil)` と `NSStringFromSelector(0)` は nil。
- 根のメタクラスの上は根のクラス、根のクラスの上は nil、メタクラスの `object_getClass` は根のメタクラス。
- `class_addMethod` は自分の表に無ければ足して YES、あれば NO で何も変えない。`class_replaceMethod` は無かったら足して NULL を返す。
- インスタンス変数の位置は 8 から詰める (`id` 二つと `int`・`char` の例で 8・20・24)。
- `objc_storeWeak` の後にオブジェクトを返すと変数は 0 になる。`objc_destroyWeak` した変数は書き換えない。

止める使い方 (測っていない): 実装の無いシステムのクラスやメソッドを「無い」と答えることになる問い合わせ、ARC の変数への `object_setIvar`、
片付けている途中のオブジェクトへの弱い参照、`retain` を定め直したオブジェクトの `objc_loadWeak`、`objc_getRequiredClass` の無い名前、nil のセレクタの `sel_getName`。

## データ・誤り・番号の集合・ロック (kikizake `mac/objc/appkit-data.m`)

- `dataUsingEncoding:` は表せない文字があると nil (ASCII・Latin-1)。`NSUnicodeStringEncoding` は先頭に `ff fe` を付け、UTF-16 の LE・BE の指定は付けない。
- 正しくない UTF-8 の `initWithBytes:length:encoding:` は nil。
- 無いファイルの `dataWithContentsOfFile:` は nil で、誤りは `NSCocoaErrorDomain` の 260。
- `userInfo` を渡さずに作った `NSError` は空の辞書を返し、`localizedDescription` は領域と番号を入れた一文になる。
- 空の `NSIndexSet` の `firstIndex` と `lastIndex` は `NSNotFound`。
- 持たれているロックの `tryLock` は NO。条件の違う `tryLockWhenCondition:` は NO。

止める使い方 (測っていない): 待ち続けるロックの呼び方と持っていないロックの `unlock`、UTF-8 以外の読み込み、システムの領域の誤りの説明、
無いファイルのほかの読み書きの失敗、無いファイルの誤りの `userInfo`。

## まだメソッドの無いクラス

取り込みを解くために、メソッドの無いクラスを置いている (`foundation/library/bare.rs` と、AppKit の `Class` のうちメソッドの無いもの)。
`NSObject` のメソッドのほかを送ると、そのセレクタの名前を付けて止まる。

## CoreFoundation の定数、ゾーン、時計

kikizake の `mac/objc/appkit-cfconstants.m` の記録 (macOS 26)。

- `kCFAllocatorDefault` は NULL。`kCFCoreFoundationVersionNumber` は 5026.60。
- `kUTTagClassFilenameExtension` は `public.filename-extension`、`kUTTypeConformsToKey` は `UTTypeConformsTo`、`kUTTypeDescriptionKey` は
  `UTTypeDescription`、`kSecCodeInfoEntitlementsDict` は `entitlements-dict`。
- `NSDefaultMallocZone` はいつも同じ番地で、`NSCreateZone` はそれと違うゾーンを返す。作っていないゾーンの `NSRecycleZone` は測っていないので止める。
- `CFAbsoluteTimeGetCurrent` は 2001 年の始めからの秒で、戻らない。`CFDictionaryGetValue` は鍵が無ければ NULL。

## `+load` と古い形の起動

kikizake の `mac/objc/appkit-load.m` の記録 (macOS 26)。

- `+load` は `main` の前に呼ぶ。後回しにしないクラスは上のクラスが先で、カテゴリはクラスの後。
- `initWithCapacity:` は可変の配列と辞書でも受ける。
- `LC_UNIXTHREAD` の動的リンクの実行ファイル (10.7 より前の形) は、`main` を持たず自分の `start` から、カーネルが積んだ形の
  スタック (先頭が引数の数) のまま始める。macOS 26 の SDK では作れないので、`LC_MAIN` を書き換えた試験で確かめる。
