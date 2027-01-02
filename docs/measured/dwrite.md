# dwrite の Windows 実機の測り (CI の windows-2025、2026-12-22)

## テキストの形式 (guest/dwformat.golden)

- 太さ 1 から 999、傾き 0 から 2、幅 1 から 9、大きさは 0 より大きい数 (無限大も)。フォントのファミリーはどの名前でもよい。地域の名前は小文字にして覚える。
- タブの幅の初めの値は大きさの 4 倍 (単精度)。SetLineSpacing (三つの値) は、前に置く割合とフォントの間隔の使い方を 0 に戻す。
- 名前を写すとき、入れ物が足りなければ入るだけ書いて 0 で終え、HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。0x7FFFFFFF を超える大きさは 0 だけを書いて E_INVALIDARG。
- GetFontFamilyName と GetLocaleName は、写し先が NULL なら大きさが 0 でもプロセスを終わらせる (__fastfail) ので、行にしていない。

## レイアウトの COM と参照の数 (guest/dwlayobj.golden・dwlayheld.golden・dwrange.golden)

- IDWriteTextLayout から IDWriteTextLayout4 は本体、IDWriteTextFormat から IDWriteTextFormat3 は別のポインター、IUnknown も別のポインター。
- 知っている IID の QueryInterface は、参照を増やしてから書く。書き先が NULL なら例外になり、増えた参照は残る。IID が NULL の例外では残らない。
- レイアウトは形式の書体の集まりの参照を一つ持つ。空でない範囲の書式の設定が初めて成功すると (同じ値でも、文字列の後ろの範囲でも)、書式の同じ範囲の、集まりが NULL でない一つごとに、さらに一つ持つ。空の範囲・収まらない範囲・無効な値・SetMaxWidth・取得は持たせない。
- 範囲の集まりを NULL にすれば GetFontCollection は NULL を返す。
- 範囲の始めと長さの和が 32 ビットに収まらなければ E_INVALIDARG、長さ 0 は S_OK で何もしない。
- 寸法を求めた後、Windows は書式 (集まり・家族・太さ・大きさなど) ごとに集まりの参照を二つ多く持ち、工場の参照も増える。内部の覚え書きで、四つまで残り、五つ目で古いものと替わる。ゲストは寸法を求めた後の参照の数を出力しない。

## レイアウトの折り返しと寸法 (guest/dwlines.golden・dwheight.golden・dwspacing.golden)

- まとまりは基底の文字と結合する文字。折り返せる所は Unicode の行分割 (UAX #14) から決まり、次の分類は同じに扱う: 曖昧な文字・ブラーフミー系の字母・複雑な文脈の文字・ヘブライ文字・表に無い文字は AL、小書きの仮名は NS、ハングルの音節と絵文字の基底は ID、絵文字の修飾と異体字の結合は CM、ZWJ は GL。U+FFFE と U+FFFF は U+2060 と同じ (全ての文字を挟んで測った)。
- 折り返せる所で切った行はそこで終わり、後ろの折り返さない空白 (U+00A0 など) は次の行になる。行より広い初めの字の後の折り返せる所でも切る (guest/dwlines.golden の glued)。
- 行の幅に入らない後ろの空白は次の行へ送らない。タブは書体の大きさの 4 倍ごとに止まり、後ろの空白に数えない。文字列が空か改行で終われば空の行が一つ続く。
- 切り詰めの単位が 0 でなければ、WRAP は WHOLE_WORD と同じに折り返す。
- 行の高さは上がり (行の間の余白を含む。余白の使い方 1 では含まない) と下がりの、行の中で最も大きいものの和。寸法の値は 設計の単位 × 大きさ ÷ em の単精度。
- 間隔の方法 1 は高さと基線を据える。方法 2 は、高さ h×H、余り h×H − (b×B + 下がり) を行の前と後ろに分ける。方法 3 と、割合が 0 から 1 の外と、負か NaN の高さは E_INVALIDARG。
- 切り詰めるとき、高さに入らない行は高さも基線も 0。初めの行は必ず残る。
- レイアウトの左端は 0 のとき -0。右から読む向きは後ろの空白を行の左に置く。読む向きと行の進む向きが両方とも横か両方とも縦なら、寸法は 0x8898500B。

## 両端揃え (guest/dwjustcl.golden・dwjustset.golden・dwjustset.ja-golden)

- 折り返しで終わった行だけを広げ、幅を超える行は縮める。行の最後のタブより後ろだけを動かし、行の終わりの空白は動かさない。
- 分ける所はまとまりの前と後ろの縁で、空白は後ろだけ。行の両端の縁には分けない。
- 広げるときは、初めに空白 (大きさの 1/2 まで) と漢字・かな (縁ごとに 1/4 まで)、次に他の字 (縁ごとに 1/8 まで) へ、限りに比例して分ける。まだ余れば初めの縁へ等しく分ける。U+3000 は広げない。
- 縮めるときは、空白と U+3000 は大きさの 1/4 まで (後ろだけ)、他は縁ごとに 1/32 まで。残りが 2^-23 以下なら次の段へ進まない。
- 広がり方は文字ごとに決まる。日本語版 Windows 11 では五つの文字だけ違う: U+17D3 と U+17DD は漢字と同じ、U+180E・U+1843・U+11A86 は動かない。

## 代わりの書体 (guest/dwfall.golden・dwfallrun.golden・dwfalljoin.golden・dwfallmap.golden・dwfallsame.golden と dwfall・dwfallrun・dwfallmap の ja-golden)

- MapCharacters は、もとの家族が集まりに在って初めの文字を持てばその家族の書体、無ければ文字の組の家族の書体を答える。組の表は言語の情報で替わる。
- 基底の文字の続きは、もとの家族の範囲なら、家族の中で同じ書体が選ばれる限り。代わりの範囲なら、もとの家族に無く、組が同じで、組の家族の中で同じ書体が選ばれる限り。
- 結合する文字と、つなぐ文字 (U+034F・U+200D・U+2D7F・U+1107F・U+11A47・U+11A99) の後の文字は、選んだ書体が持つときだけ続く。異体字の選択 (U+180B から U+180D・U+180F・U+FE00 から U+FE0F・U+E0100 から U+E01EF) は書体が持たなくても続くが、書体の無いモンゴル文字の一部の組の後では続かない。
- 集まりが NULL なら、もとの家族の名前は効かない。
- TranslateColorGlyphRun は、色の表の無い書体ではどの引数でも DWRITE_E_NOCOLOR (0x8898500C)。

## 切り詰めの幅 (guest/dwtrim.golden・dwjustcl.golden)

- 幅を超える行は、切ってよい所 (単位 1 はどのまとまりの後も、単位 2 は折り返せる所) までの、幅に入る最も広い初めを残す。切り口の空白とタブは幅に数えず、少なくとも初めの一つのまとまりを残す。
- 区切りの文字と数が 0 でなければ、終わりから数だけの区切り (足りなければ最も遠い区切り) の後ろを残す。区切りの後ろが幅に入れば、残りの幅に初めの部分を入れる (何も入らなくてもよい)。入らなければ、切ってよい所から始まる、幅に入る最も広い終わりを残し、初めの空白は数えない。
- 区切りを使わない切り方では、後ろの行が高さに入らない行も、幅に入っていても切り詰める。全て入る行は最後のまとまりを除く。区切りを使う切り方では、幅に入る行はそのまま。

## 右から読むときの並び (guest/dwturn.golden)

- 文字の向きの深さ (maxBidiReorderingDepth) は、入れ子の深さでなく、一つの行の中で同じ向きの続く並びの数の最大。
- 並びは Unicode の双方向の決まり (UAX #9) と同じ。改行とタブで区切った中で、字に挟まれた空白と字の後の数字は左から、他の空白と行の終わりの空白は右から並ぶ。タブの後の空白も右から並ぶ。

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

- GetGdiCompatibleMetrics: 画素の数 (大きさ × 比 × 縦の倍率) が 2^-16 より小さいか無限大なら、設計の寸法のまま。縦の倍率は、行列が点 (0, 1) を移す先の長さで、NaN を含む行列は E_INVALIDARG。上がりと下がりは、書体の VDMX の表の 1 対 1 の比の組に丸めた画素の数があればその yMax と -yMin を画素の数とする (行列の縦横の倍率が違っても同じ。guest/dwgdiline)。機械にファイルの無い書体は VDMX を読めないので、設計の寸法から合わせる。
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

## 最後の行 (guest/dwjustcl.golden の lastwrap)

- SetLastLineWrapping(FALSE) では、上の端が高さの内にあり (初めの行はいつも)、下の端が高さに届く行が最後の行になる。
- 最後の行は、空白も数えて初めて幅を超えるまとまりより後ろの、折り返せる所まで続く。文字ごとの方法では超えるまとまりで終わり、折り返さない方法では終わらない。

## 記号の合成 (guest/dwcluster.golden)

- ラテン・ギリシャ・キリル文字の字に続く記号が、書いた順に一つずつ正準の合成 (Unicode 16) で一つの字になり、書体がその字を持てば、その一つの字の幅になる。異体字の選択は飛ばす。一つでも合成できなければ、字と全ての記号を別々に書いて幅を足す。U+00A8 のような字でない記号には合成しない。
- 書体の替わる所をまたぐ合成はしない。仮名の濁点は書体の GSUB の ccmp が合成し、合成しない仮名の後では残る。清音の仮名などのすぐ後に無い濁点と半濁点には、同じ ccmp が破線の丸 (U+25CC) を足す。
- 書体の GDEF が結合する記号とするグリフ (MS ゴシックとメイリオでは濁点と半濁点だけ) は幅 0。用字系の決まる文字の無い段落 (数字・記号・ー だけ) では、GPOS の送りの調整 (MS ゴシックでは em の -200/256) が代わりに効く。sake はそこで `DwriteCase::UnsettledMark` で止まる。
- 結合する記号でも、用字系 (Unicode の Script) が前の字と違えば別のまとまりになる: ラテン文字の後の U+0483 など。数字や記号のような、用字系の決まらない字とは一つになる。

## 読み込みと export (guest/loaddw.golden・loaddwu.golden・exportsdw.golden)

- LoadLibraryA("dwrite.dll") で初めて読み込むと、user32 が先にあってもなくても最後のエラーは ERROR_INSUFFICIENT_BUFFER。user32 と gdi32 は一緒に読み込まれない。
- 一緒に読み込まれるのは msvcp_win・rpcrt4・ucrtbase・bcryptPrimitives だけ (プロセスの全てのモジュールを列挙して確かめた)。FreeLibrary で放すと bcryptPrimitives だけが残る (guest/dwmods.golden)。
- export は DWriteCreateFactory の一つだけ。

## 描画 (guest/dwdraw・dwdraw1・dwunder・dwruled・dwseams の golden)

- 順は IDWriteTextRenderer1 の照会、IsPixelSnappingDisabled、揃えるなら GetPixelsPerDip と GetCurrentTransform、全ての行の DrawGlyphRun、DrawUnderline、DrawStrikethrough。揃え方の問い合わせの失敗は Draw の答えになり、描く呼び出しの失敗は続きを変えない。
- 照会で IDWriteTextRenderer1 のポインタを受けたら、照会の答えの値に依らず、描く呼び出し (向き 0 度を渡す版) をそのポインタに送り、終わりに放す。揃え方の三つの問い合わせは渡された描き手へ送る。
- 字の並びは行・書式の範囲・書体・行の後ろの空白で分かれる。グリフごとのずらしを持つ文字列では、用字系と字を描かない文字でも分かれる。用字系の決まらない文字は前の文字に、初めなら後の文字に従う。制御文字と字を描かない文字の続きの後は初めからやり直す。
- 下線は、行の左から並べた並びのうち効果・地域・向きの同じ続きごとに一つで、太さと位置は幅で重みを付けた平均。行の後ろの空白と幅の無い並びには下線も取り消し線も引かない。
- 基線は、軸に沿う変換なら写した先の画素の境 (ちょうど半分は大きい方) に揃え、戻すときは逆の倍率を掛ける。下線のずれは同じく揃え、0 より大きいずれが 0 に丸まるときは一画素にする。取り消し線は揃えない。

## 描画と寸法の最後のエラー (guest/dwfirstdraw.golden)

- 文字と字を一対一に置けないレイアウト (改行・タブ・字の間隔・両端揃え・右から読む向き・結合する記号) を置くと、プロセスで初めての一回だけ最後のエラーが 0 になる。GetMetrics と Draw で共通。
- 書体の字を読む準備は Windows のプロセスの外に残り、MS P ゴシックや太字の初めての利用が 0 にする値は機械の前の使い方で変わる (測る前に同じ列を一度流す)。
- 字の組を初めて太字で使うレイアウトの値は、書体の貯えの係 (FontCache) がその字を持つかで 4660 のままか 0 になる (係の貯えを消して起こし直した
  CI の Windows で、持つまで何分も 0 のことがある)。guest/dwfirstdraw.c はこの値を `?` と書き、比べない。
- guest/dwunder.c の family と spaced の描画の後の値 (0 と 2) は、同じ関数を同じ順に呼ぶ別の実行ファイルでは 4660 と 0 になる。間の weight の描画の後の値も、同じ実行ファイルが回によって 4660 と 0 になる。呼び出しの並びで決まらないので、この三つは比べない。

## 行の中のオブジェクトと切り詰めの印 (guest/dwinline.golden)

- 性質を変えた後の初めの寸法か描画で測る。隣り合うオブジェクトの範囲の続きごとに、GetMetrics を全て呼んでから GetBreakConditions を呼び、
  その後でオブジェクトごとに GetMetrics をもう一度呼ぶ。失敗した寸法は 0、失敗した条件は中立。測った値は性質を変えるまで使う。
- 測った値がある間は、範囲ごとにオブジェクトとその描画の効果の参照を持つ。切り詰めの印は、行を切り詰めるときに参照を持ち、GetMetrics を二度呼ぶ。
- オブジェクトの範囲は一つのまとまりになる。幅はオブジェクトの幅と字の間隔、上がりは基線、下がりは高さの残り。空白の印は範囲が全て空白のとき。
- 条件の MUST_BREAK は前後の所で改行の印 (改行の数は 0) と折り返しを付け、MAY_NOT_BREAK は折り返しを消す。CAN_BREAK は何も変えない。
- 幅を超えるまとまりが MUST_BREAK で終われば、続く空白はその行に入らず次の行になる (guest/dwinline.golden の glued)。
- 単語を割らない折り返しで幅を超える行が改行で終わるときも、続く空白は次の行になる (guest/dwinline.golden の hard)。
- 切り詰めた行は、箱の幅から印の幅を引いた幅で切り、初めの部分・印・区切りから後ろの順に並ぶ。
- 描画は、全ての字の後で下線の前に、同じオブジェクトの続き (間の字は数えない) ごとに GetMetrics とその続きの全ての DrawInlineObject を呼ぶ。
  位置は画素に揃えた基線からオブジェクトの基線を引いた所で、字の間隔の前の分だけ右。測るときに二度目に呼ぶ GetMetrics も同じ続きごと
  (guest/dwover.golden)。

## はみ出し (IDWriteTextLayout::GetOverhangMetrics、guest/dwover.golden)

- 左・上・右・下は、インクと行の中のオブジェクトを囲む箱が、原点を左上にした箱の幅と高さから外へ出る長さ。内側に余れば負。
- 字は、描くときの位置 (画素に揃える前) に置いた設計の箱で数える。箱の無い字 (空白) と下線・取り消し線は数えない。
- 箱が一つも無ければ原点の点を数える。返る 0 は、左が正、上と右が負、下が正。
- 行の中のオブジェクトは、寸法の箱を GetOverhangMetrics の四つの長さだけ広げて数える。方法が失敗しても、書かれた値を使う。
- 呼び出しは、性質を変えた後の初めの GetOverhangMetrics だけで、範囲ごとに GetMetrics と GetOverhangMetrics。切り詰めた行がある自前の印は、
  行ごとの GetMetrics を全て呼んでから GetOverhangMetrics を呼ぶ。答えは性質を変えるまで使う。
- 行の中のオブジェクトと切り詰めの印の両方があるレイアウトは、呼び出しの順を決められるほど測っていないので拒む。

## GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout)

guest/dwgdilay.golden で測った。MS ゴシックと MS P ゴシック。

- 画素の比が 0 か負でもレイアウトは作られ、寸法の問いが E_INVALIDARG で失敗する。
- 画素の大きさは、字の大きさ×画素の比×縦の倍率を半分を上へ丸めた整数 (ppem)。単位の長さは、画素の数に一つの単位の画素の数の逆数を掛けた値。
- 行の上がりと下がりは、画素の数 (大きさ × 比 × 縦の倍率) に縦の倍率をもう一度掛けた大きさで決める。VDMX の表にその大きさの ppem があればその値、なければ設計の値を端数を含む画素の大きさで比例させて半分を上へ丸めた値を画素の数とし、em の単位へ戻して丸め、倍率を一度掛けた画素の数の大きさでもう一度丸める (guest/dwgdiline: Verdana・Segoe UI・Microsoft Sans Serif・MS Gothic、比 1・1.25・1.5、行列は無し・1.5 倍・2 倍)。
- 比例する送り幅は ppem で半分を上へ丸める。可変幅の書体の classic は、hdmx の表が無ければこれ。
- 等幅の書体の全角は半角の画素の数の 2 倍。ただし端数がちょうど半分の大きさと、ビットマップの無い大きさの自然な測り方は、比例 (guest の each 行)。
- 可変幅の書体の自然な測り方は、ビットマップのある大きさでは classic と同じ (下の行)。ビットマップの無い大きさでは字の命令を実行しない式の幅になる (下の行)。
- Verdana は hdmx の表を持たないが、classic の字の幅は LTSH と命令の幅で、比例と違う (CI の Windows の全グリフ、1 から 128 ppem の 178,816 件で一致。比例の幅は 5,079 件違う)。
- Segoe UI (hdmx の表を持つ書体) の classic は、表 hdmx の記録、次に表 LTSH がその大きさから比例と書くグリフは比例、どちらも無ければ字の命令 (白黒の版 35) の送り幅 (guest/dwgdiseg.golden の 6 から 64 画素の ASCII)。記録は LTSH より先で、50 画素の「'」「H」「X」は比例と 1 画素違う。表の無い大きさに比例と 1 画素違う字 (38 画素の W) がある。
- MS PGothic と MS UI Gothic の classic の字の幅 (6 から 64 ppem の全グリフ 2,630,338 件) は、LTSH の大きさ以上なら比例、そうでなければ埋め込みビットマップの像の送り幅、像が無ければ字の命令の幅。かなの一部は比例と違う。自然な測り方は、ビットマップのある大きさでは classic と同じ。
- 自然な測り方 (useGdiNatural) の、命令を持たない字の幅は、送り幅を 1/64 画素に丸め (s = round(送り幅 × ppem × 64 / em))、prep がグリフの命令を止める 2 ppem 以上なら round(s / 64)、他は round(round(s × 12 / 64) / 12) (どの丸めも半分は上へ)。ppem は大きさ × 画素の比を四捨五入した整数。
- 命令を持つ字は、prep が命令を止める大きさでは同じ式、他は ClearType の丸めで字の命令を実行し (点を白黒の幅へ寄せず、GETINFO の互換の幅は立てない)、送り幅の両端の間隔を 1/12 画素を経て画素にする。CI の Windows の Segoe UI と Microsoft Sans Serif と Verdana の 1 から 128 ppem の全グリフと、MS PGothic と MS UI Gothic の埋め込みビットマップの無い大きさで一致する。ビットマップのある大きさは classic の幅。
- Meiryo と Meiryo UI (6 から 64 ppem、日本語版 Windows で測った 1,478,481 件ずつ) は式の幅で、格子への合わせを飛ばすのは 6 から 8 ppem だけ (gasp が合わせない 9 と 10 ppem は経る)。classic の幅は比例。斜体は送り幅の表が同じ。
  他の書体の命令を持つグリフと、測った範囲の外の自然な測り方は断る。
- 命令を持たないグリフ (複合のグリフは全体と全ての部品) は、埋め込みビットマップの無い大きさなら、どの書体でも同じ式になる。round(s / 64) になるのは、書体の prep が INSTCTRL でグリフの命令を止める 2 ppem 以上で、他は 1/12 画素を経る。CI の Windows の 270 余りの面 (TrueType の輪郭) の約 300 万件で測り、式とも命令の幅とも違うものは無い。式と違うのはビットマップのある書体だけ。prep の切り替わりは、sake の解釈系で同じ CI の Windows の書体を実行して丸めの切り替わりと照合した (合わないのはビットマップのある大きさと、実行できない Sitka の prep。Sitka は断る)。glyf の表の無い書体 (CFF) は測っていないので断る。
- m12 のある行列は、等幅の書体の送り幅を変えない。可変幅の書体は端数の幅になる。
- Draw (guest/dwgdidraw.golden) は自然なレイアウトと同じ順で呼び、DrawGlyphRun と下線と取り消し線の測り方が 1 (classic) か 2 (useGdiNatural)。左から並ぶ行の字の並びの位置は、並びの中の幅を足した和を、前の並びから順に足したもの (まとまりを一つずつ足すと末尾の一桁がずれる)。

## 模した太字と斜体の字の寸法と輪郭 (guest/dwsimoutline.golden)

- 太字の模倣は、送り幅・縦の送り・縦の原点・箱の右と上を、em の単位の 1/50 (最も近い整数。256 で 5、2048 で 41) だけ増やす。輪郭の広げ方は分かっていないので GetGlyphRunOutline を断る。
- 斜体の模倣は、高さ y の点を右へ y * 87 / 256 (em の単位の 1/64 に丸める、半分は上へ) ずらす。箱は左を下端、右を上端の高さの分だけ (切り捨て) ずらす。両方の模倣は太字が先。

## 当たり判定と最小の幅 (guest/dwhit.golden)

- DetermineMinWidth は、折り返せる所で分けた並びの、後ろの空白を除く幅の最も大きいもの。折り返しの方法と切り詰めには関わらない。行の中のオブジェクトは一つのまとまり。
- 当たりの単位は文字のまとまりで、行の中のオブジェクトは一つの単位。上の端は行の基線からその書体の上がりを引いた位置で、高さは上がりと下がりの和。行の間隔を決めても字の箱は変わらない。
- HitTestPoint は、下の端が点より下の初めの行 (無ければ最後の行) の単位を答える。後ろ側は中ほどから右 (右から並ぶ単位は左) で、改行には無い。中かは、答える単位の箱の中か (縁を含む)。
- HitTestTextPosition の文字列より後ろの位置は、最後の単位の後ろ側に長さと幅の 0 の当たりを置き、書体と中身はその単位のまま。
- HitTestTextRange は、行と双方向の階層の変わり目と、行の中のオブジェクトで分ける。当たりの上の端と高さは行のもの。始めと終わりはまとまりの初めへ切り下げる。
  文字列の初めのオブジェクトから始まる範囲は、前に空の文字の当たりを置く。
- 切り詰めて描かない文字は合わせて一つの単位で、幅は切り詰めの印の幅 (印が無ければ 0)。後ろの改行は含めない。範囲は印の当たり (文字でない) と文字の当たりに分かれる。
  点が印に当たると、印の上下を持つ文字でない当たりになる。印の無い幅 0 の単位は点に当たらない。
- 高さに入らない行の単位は幅も高さも 0 で、点と位置には、その全ての行を合わせた一つの単位で答える。
- 次の行が高さに入らなくても、改行で終わる行は切り詰めない (印も足さない)。

## 切り詰めの「…」の印 (CreateEllipsisTrimmingSign、guest/dwsign.golden)

- 印は形式を写した文字列「…」のレイアウトと同じ。寸法は送り、高さ・基線・横倒しは 0。折り返せる条件は 0 と 0。参照は一つで、形式の参照は持たない。
- 描画はレイアウトの描画と同じ呼び出し。基線は渡された原点 (画素に揃える)。右から読む形式は原点を左の端にして右から左へ書く。効果・横倒し・向きの引数は使わない。後で形式を変えても印は変わらない。
- はみ出しは、インクの箱 (模した太字と斜体は箱を広げる) が、幅が寸法で高さ 0 の箱から出る長さ。
- 形式が NULL なら E_INVALIDARG で出力は NULL。
- 「…」だけの右から読むレイアウトは、階層 1 で並ぶ。
- 基線の画素への揃え方で、変換のずらし (dx・dy) は画素の数を掛けた後の画素の長さ。

## 字詰め (カーニング)

`guest/dwkern.c`。レイアウトは、書体の GPOS の kern の特徴 (無ければ kern の表) の詰め幅を、組の初めのグリフの送り幅に足す。足す数は設計の単位の数 × 大きさ ÷ unitsPerEm。

- 同じ書体・大きさ・地域の名前の続く並びを一つに組む。下線・取り消し線・描画の効果・字の間隔の範囲の境では切れない。書体の名前・大きさ・地域の名前の違う範囲の境、改行、タブ、幅の無い字では切れる。
- GDI に合わせたレイアウト (classic と natural) は、詰め幅を画素に丸めて (半分は大きい方) から足す。
- DrawGlyphRun の glyphOffsets は、レイアウトのどれかのグリフが詰める組の初めになれる (GPOS の kern の組の調整の収める範囲、kern の特徴の無い書体は kern の表の左の字) とき、全ての並びで NULL でない。組が無くて詰め幅が 0 でも同じ。どのグリフもなれないレイアウトは NULL。

## 太く模倣した書体の空白とゼロ幅非接合子

`guest/dwblank.c`。

- 太く模倣した書体の送り幅は em の 1/50 の単位だけ広い。輪郭の無いグリフ (空白) は広がらない。GDI に合わせたレイアウトは別 (GDI の太字の模倣は空白も 1 画素広がる)。
- U+200C (ゼロ幅非接合子) は結合する文字だが前の文字と分かれた一つのまとまりになり、幅が 0。

## 集まりに無い家族の名前を指定したレイアウト (guest/dwabs.golden)

- 失敗せず、行の寸法と空の行は Segoe UI の同じ形の書体になる。
- 字の書体は、元の家族を渡さない代わりの書体の表から選ぶ (欧字は Segoe UI、ja-JP の地域の矢印は別の書体)。
- 描く字の並びは、字の間隔などのあるレイアウトと同じ分け方になる: グリフのずれの並びが必ず渡り、用字系ごとに分かれる。

## 代わりの書体の混じるレイアウトの描く並び (guest/dwyugo.golden)

- 元の家族に無い字を代わりの書体で書くレイアウトは、グリフのずれの並びが渡り、用字系ごとに分かれる。
- 字の詰めでずれの並びを渡すレイアウトも、用字系ごとに分かれる。
- 欧米の版で Segoe UI の日本語の字は、Yu Gothic UI (YuGothM.ttc) になる。機械のフォントに置く。

## GDI との行き来 (guest/dwgdi.golden、guest/dwgdiname.golden と .ja-golden)

- GetGdiInterop は工場ごとに一つのオブジェクトを返す。参照のある間、工場の参照を一つ持つ。IDWriteGdiInterop・IDWriteGdiInterop1・IUnknown は同じポインタで、他は E_NOINTERFACE。
- CreateFontFromLOGFONT は lfFaceName を GDI の家族の名前か書体の名前 (どの地域の綴りでも) として、大文字と小文字を区別せずに引く。無い名前は DWRITE_E_NOFONT。lfCharSet は選び方に関わらない。
- 選ぶ書体は名前ごとに太さと傾きで決まる。太さ 0 から 1001 の変わる所を全ての名前について測った表で引く。負の太さは 0 と同じ。
- 選んだ書体を持つ家族と書体を新しく作る。書体と家族がそれぞれ、工場の分け合うシステムの集まりの参照を一つ持つ。
- ConvertFontToLOGFONT と ConvertFontFaceToLOGFONT は、高さ・幅・角度を 0、lfCharSet を 1、lfOutPrecision を 8 にする。太さの模倣を足した書体の lfWeight は元の書体の太さに 151 を足した値。
- NULL の書体・実体・LOGFONT は E_INVALIDARG で、書き出し先の LOGFONT は 0、システムの書体の印は FALSE。
- 日本語版の設定では、日本語版 Windows で測った表 (guest/dwgdiname.ja-golden) を引く。lfFaceName は日本語の名前がある家族ではその名前になる。
- CreateFontFaceFromHdc は DC に選んだ GDI の書体の実体を渡す (guest/dwhdc.golden)。GDI が本物の太字か斜体の面を選べばその面の実体で、GDI が太字を合成する太さ (docs/measured/gdi32.md の「太さと斜体で選ぶ書体」) なら太字の模倣を、直立の面に lfItalic を頼むと斜体の模倣を足す (guest/dwhdcb.golden)。NULL の DC は E_INVALIDARG、DC でないハンドルは E_FAIL、ビットマップの書体は DWRITE_E_FILEFORMAT。書体を引いた呼び出しは最後のエラーを 0 にする。
- IDWriteGdiInterop1 の CreateFontFromLOGFONT は NULL の集まりをシステムの集まりとして同じように引く。GetFontSignature は書体の OS/2 の表の ulUnicodeRange1〜4 と ulCodePageRange1・2 を書き、模倣の有無で変わらない。NULL の引数は 24 バイトを 0 にして E_INVALIDARG (guest/dwgdi1.golden)。

## 新しい版のインターフェイス (guest/dwnewer)

- 新しい版の呼び出し (Collection1・2 の GetFontFamily、Family1 と FontList1 の GetFont、Font3 の CreateFontFace) は、古い版と同じオブジェクトと結果 (並びの外は E_FAIL) を返す。Font3::CreateFontFace は CreateFontFace と同じ実体。
- DWRITE_FONT_METRICS1 の 10 語の後は、head の箱 (左・上・右・下)、OS/2 の下付きと上付きの位置と大きさ (下付きの縦は ySubscriptYOffset の符号を返す)、活字の寸法を持つか (fsSelection の bit 7)。斜体の模倣は、箱の左は下端の高さ、右は上端の高さ、添字の横は添字の縦の 87/256 (切り下げ) だけずらす。太字の模倣は変えない。
- 模倣した実体の書体の名前は、書体の名前と同じ作り (en-us だけの "Bold" や "Oblique")。家族の名前は模倣の前と同じ。
- IsMonospacedFont は post の isFixedPitch と PANOSE の字幅の型が同じことを言う書体だけを測った (機械の全ての面で同じ)。

## IDWriteFontFace1 の送り幅と字詰め (guest/dwadvance)

- GetKerningPairAdjustments と HasKerningPairs は、GPOS の kern の特徴でなく kern の表を読む (Segoe UI の組は GPOS と違う値、kern の表の無い Yu Gothic UI は詰める組を持たない)。レイアウトの詰め幅 (guest/dwkern) とは別。
- GetDesignGlyphAdvances と GetKerningPairAdjustments は、数が 0 なら何もせず S_OK。番号の並びが NULL なら書き出し先を 0 にして E_INVALIDARG。
- 太字の模倣は、輪郭の無い字 (空白など) の送りと箱を広げない。
- 斜体の模倣を縦に寝かせて組むと (isSideways)、箱の横はそのままで、上端は左端の位置の 87/256、下端は右端の位置の 87/256 (どちらも切り捨て) だけ下がり、原点は送りの 87/512 下がる。
- vmtx の無い書体 (Segoe UI・Verdana) の縦の送りは OS/2 の sTypoAscender − sTypoDescender、原点は sTypoAscender。
- 送りと寸法の呼び出しの最後のエラーは Windows の書体の読み込みの順で変わるので、ゲストは比べない。

## IDWriteFactory::CreateFontFace (guest/dwfiles)

- 模倣が 3 より大きい、ファイルの数が 1 でない、種類が BITMAP か 8 以上、番号がファイルに無いと E_INVALIDARG。集まりでないファイルに COLLECTION、集まりに CFF か TRUETYPE を頼むと DWRITE_E_FILEFORMAT。実体の種類は頼んだもの (UNKNOWN はファイルのもの)。
- 工場が作る実体は、書体から引く実体とは別に分け合う。同じ引数なら生きている間は同じポインタ。実体は渡されたファイルのオブジェクトと工場の参照を一つずつ持ち、GetFiles はそのファイルを返す。
- 太字の模倣は太さ 700、斜体の模倣は傾き OBLIQUE (1) を答える。太い書体に太字の模倣を頼んでも模倣は 1 のまま。

## 書体と実体の問い合わせ (guest/dwmore)

- GetUnicodeRanges の範囲は、cmap がグリフ 0 でない番号を割り当てる符号位置を、隣り合うものをまとめた並び。(3, 10) の形式 12 があればその組、無ければ基本の面の対応。Verdana と MS Gothic は全ての範囲の値が一致した。CI の Windows の Segoe UI と Microsoft Sans Serif は sake の書体と版が違い、範囲の数だけが一致した。
- 範囲の上限が足りないと E_NOT_SUFFICIENT_BUFFER で、数には全ての数、書き出し先には上限までを書く。書き出し先が NULL で上限が 0 でないと、数に 0 を書いて E_INVALIDARG。
- GetCaretMetrics は hhea の caretSlopeRise・caretSlopeRun・caretOffset。斜体の模倣は rise が unitsPerEm、run が unitsPerEm×87/256 (切り下げ)。
- HasVerticalGlyphVariants は GSUB に vert の特徴を持つ MS Gothic だけが TRUE。
- 色の表の無い書体は IsColorFont が FALSE、配色の数も色の数も 0。
- GetLocality は 2 (手元)。IsGlyphLocal はどの番号も TRUE、AreGlyphsLocal も TRUE。
- AreCharactersLocal は、U+10FFFF を超える番号を数えず、残りが全て書体にあれば TRUE。番号の並びが NULL で数が 0 でないと、FALSE を書いて E_INVALIDARG (AreGlyphsLocal も同じ)。

## GDI に合わせた送り幅と寸法 (guest/dwgca)

- IDWriteFontFace1::GetGdiCompatibleGlyphAdvances は、レイアウトと同じ決まりの画素の幅 (GDI の太字の模倣は 1 画素広い) を、em の画素の数 (ppem) で em の単位へ戻して丸める。
- 大きさが負か非数か、比が正でないか、番号の並びが NULL なら、送り幅を 0 にして E_INVALIDARG。画素の数が 0 になる大きさは 0 を書いて S_OK。数が 0 なら何も書かずに S_OK。
- IDWriteFontFace1::GetGdiCompatibleMetrics は、GetGdiCompatibleMetrics の 10 語に続けて、箱と添字の 12 語も画素の整数に合わせる。
- 横向きの送り幅と、回転やせん断のある行列は、規則が分かっていないので呼び出しを止める。回転の行列は Verdana で回転の無いときと違う幅になる。横向きは、Segoe UI・Verdana では縦の送りを画素に丸めた値 (8 ppem だけ 1/64 画素) で、MS PGothic は大きさにより 1 画素広い。

## 行の折り返しの分析 (guest/dwlbr)

- IDWriteFactory::CreateTextAnalyzer は呼ぶたびに新しいオブジェクトを作り、工場の参照は増やさない。IUnknown は別のポインタで、IDWriteTextAnalyzer から IDWriteTextAnalyzer2 は同じポインタで答える。
- AnalyzeLineBreakpoints は、渡し手か受け手が NULL なら (長さ 0 でも) E_INVALIDARG。長さ 0 は何も呼ばずに S_OK。
- 位置が 0 でなければ初めに GetTextBeforePosition を一度呼ぶ。範囲の文章は MapCharacters と同じ読み方で読み、終わりの単位を一つだけの答えで読んでいればもう一度尋ねる。範囲が CR でない改行で終わらなければ、後の位置を GetTextAtPosition で尋ねる。
- 渡し手と受け手の失敗の HRESULT はそのまま返す。受け手の S_FALSE は S_OK。
- 範囲の中の折り返しは範囲の文章だけで決まる。初めの単位の前は、文章の初めなら折り返さず、前の文字が改行なら必ず (CR と LF の間を除く)、他は NEUTRAL。終わりの単位の後は、改行なら必ず、文章の終わりなら折り返せて、他は NEUTRAL。
- 地域の印は幾つ並んでも折り返さない (UAX #14 の二つ組の規則は使わない)。
- 空白の印は Unicode の White_Space、ハイフンの印は U+00AD だけ。

## 用字系の区切り (guest/dwscr、guest/dwsct*)

- AnalyzeScript は、渡し手か受け手が NULL なら (長さ 0 でも) E_INVALIDARG。長さ 0 は何も呼ばずに S_OK。
- 範囲の前後の文章は読まない。GetTextAtPosition で範囲の文章を尋ね、区切りを順に SetScriptAnalysis に渡す。渡し手と受け手の失敗の HRESULT はそのまま返し、受け手の S_FALSE は S_OK。
- 字の形の無い字 (制御文字など) の続きは、用字系 1・shapes 1 (NO_VISUAL) の一つの区切りで、用字系はそこを越えて伝わらない。
- 共通の字は区切りの中の前の字の用字系に続き、前が無ければ次の字の用字系になる。どちらも無ければ 0。
- 異体字の選択 (U+180B〜U+180D、U+180F、U+FE00〜U+FE0F、U+E0100〜U+E01EF) は、字の形の無い字の後では字の形が無く、他 (文章の初めを含む) では共通の字。
- 割り当ての無い字と片方だけの代用は用字系 0 の字。
- 面 4〜13 と 15、16 の字は全て単独でも a の後でも用字系 0 だった。この面はゲストで回さない。
- 範囲の文章を分けて答える渡し手を、Windows は受け手の呼び出しを挟んで何度も尋ね直す。その順の決まりは分かっていないので、sake は呼び出しを止める。

## 双方向の階層 (guest/dwbdi、guest/dwbdc、guest/dwbde)

- AnalyzeBidi は、渡し手か受け手が NULL なら (長さ 0 でも) E_INVALIDARG。長さ 0 でも段落の向きは尋ねる。向きが 4 以上なら E_INVALIDARG。奇数は右から左。
- 呼ぶ順は、段落の向き、範囲の文章、地域 (長さ 0 か範囲の終わりまで区切りを尋ねる)、SetBidiLevel。範囲の前後の文章は読まない。受け手の失敗はすぐに返し、S_FALSE は S_OK。
- 規則は Unicode の UAX #9 のうち、分離 (LRI、RLI、FSI、PDI) を持たない形。分離の符号は BN と同じに扱う。重なりは 61 まで。
- 段落は段落の区切りで分ける。区切りの階層は、その並びの向きで決まる。
- タブ (S) の階層は段落の階層で、並びはタブと段落の区切りの前で分ける。タブと区切りで始まる並びの前の向きは、その字自身の階層から取る。
- 取り除く字は、前の字の解決した階層を取る。行末の空白の階層を戻す規則 (L1) は掛けない。
- 括弧は、正規等価を使わない。タブをまたぐ組は段落の向き。組は、中に埋め込みの向きの強い字があるものを内側から先に決める。数字は、AN だけを R の強い字に数え、EN は数えない。
- 中に逆の向きの強い字だけがある組は、前か後の最も近い強い字が逆の向きなら逆、そうでなければ埋め込みの向き。中に強い字が無い組は、前後が同じならその向き、違えば埋め込みの向き。
- 字の分類は Unicode 16 の DerivedBidiClass に書かれた字の通り。書かれていない字 (割り当ての無い字) は L。異体字の選択は BN。
- 埋め込みと上書きの符号 (U+202A〜U+202E) が、括弧かタブと同じ段落にあると、上の規則と合わない文章がある (約 4 万 3 千の乱数の文章のうち 97)。規則は分かっていないので、sake は呼び出しを止める。開き括弧が 63 を超えて重なる段落も同じ。
- 範囲の文章を分けて答える渡し手は、AnalyzeScript と同じで呼び出しを止める。

## 数字の置き換え (guest/dwnum、guest/dwnuml)

- AnalyzeNumberSubstitution は、渡し手か受け手が NULL なら E_INVALIDARG。段落の向き (値は確かめず、奇数が右から左)、範囲の文章の順に尋ね、置き換えは区切りごとに GetNumberSubstitution で尋ねる。長さ 0 の区切りは範囲の終わりまで。区切りの位置と長さの和が 32 ビットを超えると 0x80070216。
- 置き換える範囲を SetNumberSubstitution に渡してから、置き換えを Release する。受け手や渡し手の失敗と、長さの溢れでも放してから終わる。
- 置き換えるのは ASCII の数字と、数字の直後の %、同じ区切りの中で数字に挟まれた , と . だけ。
- 置き換え方は地域と方法で決まる (guest/dwnuml)。表に無い名前は後ろの部分を除いた地域と同じ。
- 文脈の置き換えは、範囲の初めから見て最も近い強い字が、その地域の用字系の字なら置き換える。強い字は一般分類が L で用字系が共通でも結合でもない字と、U+061C、U+202A、U+202B。U+000A〜U+000D、U+0085、U+2028、U+2029 で初めに戻る。初めは、アラビア文字の地域は右から左の段落だけ置き換え、他の地域はいつも置き換える。NULL の区切りの字も文脈を進める。
- CreateNumberSubstitution で作っていないオブジェクトを渡し手が答えると、Windows は中身を読んで壊れる。sake は呼び出しを止める。範囲の文章を分けて答える渡し手も同じ。

## 文字からグリフへ (IDWriteTextAnalyzer::GetGlyphs と GetGlyphPlacements)

CI の Windows で測った (guest/dwglyphs.golden)。

- まとまり: 結合する記号 (Unicode の M) と ZWJ は前の文字のまとまりに入り、他の文字はまとまりを始める。ハングル字母や結合する子音もまとまらない。
  まとまりの対応は、単位ごとにまとまりの初めの文字を持つグリフの番号。
- 記号は、まとまりの記号を全て順に合成できるときだけ合成した字のグリフになる。異体字の選択は前のグリフに入る。
- U+034F, U+061C, U+180B..180E, U+200B..200F, U+FEFF は空白のグリフで幅 0。
- 右から左では、鏡の字を持つ文字は鏡の字のグリフになる (BidiMirroring)。グリフの順は文章の順のまま。
- グリフの性質: 両端揃えの分類はまとまりの初めで幅を持つグリフだけが持ち、White_Space は 4、他は 2。まとまりの初め (0x10)、GDEF の記号
  のグリフ (0x20 と 0x40)、幅を持たない字 (0x40)。上の 8 ビットはグリフに合成した文字の数 (異体字の選択は数えない)。
- 単位の性質: 4 はグリフの持つ最後の単位、1 は U+0020。GetGlyphPlacements は、詰めたグリフと、後ろの記号の位置を決めたグリフの単位から 4 を
  落とす。
- GetGlyphs の上限が単位の数より少ないと E_NOT_SUFFICIENT_BUFFER で、数に 0 を書く。文章か書体が NULL なら E_INVALIDARG。用字系が NULL だと
  Windows は落ちる。
- 送り幅は詰め幅を足した設計の送り幅に大きさを掛けて em の単位で割る (負の大きさは負)。ずれは設計のずれを同じく大きさに合わせる。
- 横向きの送り幅は、測った Verdana ではどの字も OS/2 の sTypoAscender − sTypoDescender。
