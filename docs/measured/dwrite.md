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
- 形式は工場でなく書体の集まりの参照を一つずつ持ち、集まりが工場の参照を一つ持つ (guest/dwowner.golden・dwcollect.golden)。だから形式がいくつあっても工場の参照は一つだけ増え、最後の形式を放すと減る。描画の設定と数字の置き換えは持たない。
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

## 書体のファイルと鍵 (guest/dwkey.golden・dwobj.golden)

- Windows のフォルダの書体の鍵は、更新の時刻 8 バイト、`*`、名前と 0。他の場所の書体は、時刻、道筋と 0。読めない鍵 (短い、奇数の長さ、0 で終わらない) は 0x88985007。
- Analyze は、一つの書体のファイルなら種類 2・実体 1・数 1、書体の集まりのファイルなら種類 3・実体 2・数はファイルの中の書体の数。
- 名前を写すとき、NULL と大きさ 0 なら HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)、大きさが 0x80000000 以上なら空の名前を書いて E_INVALIDARG。

## 書体の実体 (guest/dwface.golden・dwmode.golden・dwedge.golden・dwoutline.golden)

- GetGdiCompatibleMetrics: 画素の数 (大きさ × 比 × 縦の倍率) が 2^-16 より小さいか無限大なら、設計の寸法のまま。縦の倍率は、行列が点 (0, 1) を移す先の長さで、NaN を含む行列は E_INVALIDARG。
- 表の区画は、同じ表なら何度取っても同じポインタ。渡す印はいつも NULL で、ReleaseFontTable は何もしない。
- GetDesignGlyphMetrics と GetGlyphIndices は、NULL の入力なら出力を全て 0 にして E_INVALIDARG。

## 書体の選び方 (guest/dwmatch・dwbold・dwsim・dwtypomatch・dwpick・dwfirstpick の golden と ja-golden)

- 候補は模倣していない書体だけ。太さ 550 を超えて頼まれ、550 以下の書体との差が 100 を超えれば太く模倣し (太さ 700)、傾きを頼まれて立った書体なら斜めに模倣する。
- 模倣した書体の英語の名前は、元の名前から語 Regular と Roman (太く模倣するなら Light・ExtraLight・Medium も) を除いて、Bold と Oblique を終わりに足したもの (日本語版の Lucida Sans は "Demibold Roman" から "Demibold Oblique")。
- 近さは、幅の差の 1100 倍・傾きの差の 700 倍・太さの差の 5 倍の矢の長さの二乗。同じなら頼まれた矢との内積が大きい方、次に幅・傾き・太さの大きい方。形も同じなら、模倣の印の小さい方 (本物の斜体が、斜めに模倣した書体より先。日本語版の Lucida Sans Typewriter)。幅と傾きが同じで、片方だけが太い模倣なら、550 を超える太さの本物が、遠くても先。
- 並べ替えの手順は MSVC の std::sort と同じ: 32 以下なら差し込み、多ければ先頭・中央・末の中央値で三つに分ける。比べ方が推移的でないので、手順が答えを変える。Sitka の 36 の書体の全ての組が一致する。
- 並べる前の並びは GetFont の番号の順ではない。初めの集まりは Windows のフォルダの書体、配布物の書体の順で、その中は、形ごとの一つ目、二つ目、の順。更新を確かめた後は、配布物が先で、ファイルごとに同じ順。

- GetFirstMatchingFont は、並べ替えずに、もとの並びの順に、それまでの一番より合うものへ替えていく。家族が斜めに模倣した行を持つ集まり (太さ・幅・傾きの方式) では、斜めに模倣する書体を、しないものの後に見る。比べ方が推移的でないので、GetMatchingFonts の先頭と違うことがある: 日本語版 Windows 11 では Franklin Gothic・Bookman Old Style・Lucida Bright・Lucida Fax・Lucida Sans の太い斜体で、本物の斜体でなく、太い立体を斜めに模倣した書体を返す。活字の家族の方式では違わない。

## 書体の集まり (guest/dwfonts.golden・dwfresh.golden・dwtypo.golden・dwtypofresh.golden・dwcollect.golden)

- システムの集まりは、落とせる書体を含むかと、家族の分け方 (太さ・幅・傾きの方式か、活字の家族の方式) の組ごとに、生きている間だけ一つを分け合う。集まり・家族・書体は、作るたびに親の参照を一つ持つ。
- 更新を確かめる呼び出し (checkForUpdates が 0 でない) の初めの一度は、集まりを読み直して新しいポインタを返す。読み直すと、配布物 (Windows Terminal) の書体の家族が先頭へ移る。
- システムの書体は機械ごとに違う。CI の Windows Server 2025 (1252) と日本語版 Windows 11 (932、808 の PC) の二つの表を持ち、プロセスのコードページで選ぶ。自分で入れた書体は、ゲストが数えない。
- 更新を二度目から確かめる呼び出しは、CI の Windows Server では最後のエラーを変えず、日本語版 Windows 11 では 3 (ERROR_PATH_NOT_FOUND) を残す。
- GetFontCollection は、書き先へ書く前に参照を増やす。書けない書き先でも参照は増えたまま。
- 実体は、模倣を除いた書体と模倣の組ごとに、工場の中で一つを分け合う。家族の分け方が違う集まりの間でも同じポインタ。

## 最後のエラー (guest/dwfirst.golden・dwfirstloc.golden・dwfirstmon.golden)

- 四つの準備 (失敗を投げる仕組み・形式・描画の設定・画面の描画の設定) のどれかがプロセスで初めてなら、最後のエラーが 0 になる。二度目からは変わらない。
- 形式の準備は投げる仕組みを、画面の準備は描画の設定の準備を済ませる。値の範囲の失敗と E_NOINTERFACE は準備をしない。

## 読み込みと export (guest/loaddw.golden・loaddwu.golden・exportsdw.golden)

- LoadLibraryA("dwrite.dll") で初めて読み込むと、user32 が先にあってもなくても最後のエラーは ERROR_INSUFFICIENT_BUFFER。user32 と gdi32 は一緒に読み込まれない。
- 一緒に読み込まれるのは msvcp_win・rpcrt4・ucrtbase・bcryptPrimitives だけ (プロセスの全てのモジュールを列挙して確かめた)。FreeLibrary で放すと bcryptPrimitives だけが残る (guest/dwmods.golden)。
- export は DWriteCreateFactory の一つだけ。
