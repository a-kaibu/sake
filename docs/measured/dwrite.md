# dwrite の Windows 実機の測り (CI の windows-2025、2026-12-22)

## テキストの形式 (guest/dwformat.golden)

- 太さ 1 から 999、傾き 0 から 2、幅 1 から 9、大きさは 0 より大きい数 (無限大も)。フォントのファミリーはどの名前でもよい。地域の名前は小文字にして覚える。
- タブの幅の初めの値は大きさの 4 倍 (単精度)。SetLineSpacing (三つの値) は、前に置く割合とフォントの間隔の使い方を 0 に戻す。
- 名前を写すとき、入れ物が足りなければ入るだけ書いて 0 で終え、HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。0x7FFFFFFF を超える大きさは 0 だけを書いて E_INVALIDARG。
- GetFontFamilyName と GetLocaleName は、写し先が NULL なら大きさが 0 でもプロセスを終わらせる (__fastfail) ので、行にしていない。

## 工場 (guest/dwfactory.golden)

- 出力先へまず NULL を書いてから引数を確かめる。知らない種類は E_INVALIDARG、IUnknown と IDWriteFactory から IDWriteFactory7 の他の IID は E_NOINTERFACE。
- 共有の工場はプロセスに一つで、DLL も参照を一つ持つ。作ったものを全て放しても Release は 1 を返し、作り直すと同じポインタになる。独立の工場は毎回新しい。
- どの版の工場も同じポインタ、IUnknown だけが別のポインタ。
- 工場の生きている形式は、いくつあっても合わせて一つだけ工場の参照を持つ (guest/dwowner.golden)。最初の形式で一つ増え、最後の形式を放すと一つ減る。描画の設定と数字の置き換えは持たない。
- 照会 (QueryInterface) も出力先へまず NULL を書く。書けない出力先の照会は参照を増やさない。

## 描画の設定 (guest/dwparams.golden)

- ガンマは 0 より大きく 256 以下、コントラストと ClearType の強さは 0 以上 (負の 0 と無限大も)、画素の並びと格子の合わせ方は 2 以下、描画の方法は IDWriteFactory3 の方法だけ 7 まで、他は 6 まで。
- 方法 7 は、古い GetRenderingMode では 5。機械の既定はガンマ 1.8、コントラスト 0.5、強さ 1、並び 1 (RGB)。
- 無効な HMONITOR は 0x800705B5 で、最後のエラーも 1461。

## 数字の置き換えと地域の名前 (guest/dwlocale.golden)

- 方法 2 (NONE) は名前を見ない。0 と 3 は NLS に尋ね、1 と 4 は名前の形を見て、伝統の数字を知る 29 の言語なら NLS に尋ねない。
- 形: `-` か `_` で区切った 1 から 8 文字の英数字で、最初の部分は英字だけ。長さの上限は無い。
- NLS: Windows の地域の表の名前 (並べ方だけが違う `de-DE_phoneb` など 15 の地域も) か、「言語 2・3 字、文字 4 字、国」の形の名前を受ける。`_` は一文字の部分か国の後だけに置ける。受けない名前は後ろの `-` から短くして探し、見つかれば成功で最後のエラーは ERROR_INVALID_PARAMETER。
- NLS は受けた名前を `-` と `_` を区別せずに覚えるので、`qa-bb` の後なら `qa_bb` も受ける。

## 最後のエラー (guest/dwfirst.golden・dwfirstloc.golden・dwfirstmon.golden)

- 四つの準備 (失敗を投げる仕組み・形式・描画の設定・画面の描画の設定) のどれかがプロセスで初めてなら、最後のエラーが 0 になる。二度目からは変わらない。
- 形式の準備は投げる仕組みを、画面の準備は描画の設定の準備を済ませる。値の範囲の失敗と E_NOINTERFACE は準備をしない。

## 読み込みと export (guest/loaddw.golden・loaddwu.golden・exportsdw.golden)

- LoadLibraryA("dwrite.dll") で初めて読み込むと、user32 が先にあってもなくても最後のエラーは ERROR_INSUFFICIENT_BUFFER。user32 と gdi32 は一緒に読み込まれない。
- 一緒に読み込まれるのは msvcp_win・rpcrt4・ucrtbase・bcryptPrimitives だけ (プロセスの全てのモジュールを列挙して確かめた)。FreeLibrary で放すと bcryptPrimitives だけが残る (guest/dwmods.golden)。
- export は DWriteCreateFactory の一つだけ。
