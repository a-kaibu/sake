# imagehlp の測定

## CheckSumMappedFile (checksum.golden、CI の windows-2025、2026-12-22、masu の移植)

- 長さ 0 か NULL の像は 0 と ERROR_INVALID_PARAMETER で、出力先を変えない。
- 見出しは、長さ 0x40 以上、`MZ`、`PE\0\0`、見出し + 0x18 が長さより小さいとき。無ければ 0 を返し、欄は 0、和は全ての語の和 + 長さ。版が 0x10B・0x20B でなければ 0 を返し、欄も和も 0。
- 見出しがあれば、見出し + 0x58 の欄を除いて足す。見出しが奇数の番地なら、欄の直前の 1 バイトと像の終わりの半端な 1 バイトを足さない。
- 見出しがあり、欄の前で終わる像では、Windows は像の後ろを読んで access violation になる (ゲストの行から除いた)。sake は `HeaderCutShort` で止める。
- 読み込みも最後の放しも最後のエラーを 0 にする (smallload.golden)。

## 証明書の表の関数 (imagecert・imagecertwalk・imagecerttail・x64imagecert.golden、CI の windows-2025、2026-12-27、masu の移植)

ImageGetCertificateHeader・ImageGetCertificateData・ImageEnumerateCertificates・ImageAddCertificate・ImageRemoveCertificate。32 ビットと x64 で同じ答え。

- 像は `MZ`、`PE\0\0`、版が 0x10B か 0x20B。リンカの版が 3 より小さく小版が 5 より小さい像は受けない。失敗は全て ERROR_INVALID_PARAMETER。ディレクトリは NumberOfRvaAndSizes を見ない。
- 読むだけの関数はハンドルに読む向き、足すと外すは読み書きの両方が要る。失敗はファイルの位置を動かさない。成功した足すと外すは位置を新しい終わりにする。成功は最後のエラーを 0 にする。
- 数えるのは 8 の倍数へ上げた表の位置から。8 バイトに満たない表は 0 個で成功する。表がファイルの終わりより前で終われば ERROR_BAD_EXE_FORMAT。表がファイルより長ければ、何も並べずに 0 個で失敗する。長さ 0 の項目は、番号を書いてから失敗する (数は 0)。
- 見出しと中身は表の位置から歩き、項目の終わりを 8 の倍数へ上げて進む。表はファイルの終わりで終わり、項目は 12 バイトと全体が表に収まる。見出しは 12 バイトを写す。中身は短いと ERROR_INSUFFICIENT_BUFFER で長さを書き、成功したときは長さを書き換えない。
- 足すのは表の終わりに `dwLength` バイトを差し込み、後ろのバイトは後ろへずれる。表は 8 の倍数へ上げた分だけ伸び、ファイルも同じだけ伸びて 8 の倍数になる。表が無ければ 8 の倍数へ上げたファイルの終わりに作る。長さ 0 の項目のある表には足せず、番号に数えた項目の数を書き、検査和だけを書き直す。
- 外すのは項目の長さを 8 の倍数へ上げた分を詰め、表の終わりで切る。表が空になればディレクトリを 0 にする。長さ 0 の項目は何も詰めずに成功し、位置も動かさない。表がファイルの終わりで終わるのに外せないときも、検査和を書き直す。

## ImageGetDigestStream (imagedigest・imagedigest2〜6・x64imagedigest.golden、CI の windows-2025、2026-12-27)

- 順は、DOS の見出し (`e_lfanew` まで)、NT の見出し (PE32 は 0xF8、PE32+ は 0x108 バイト)、節の表、節ごとの中身 (表の順)。見出し以外の後ろの余りと証明書の表は呼ばない。
- NT の見出しは CheckSum と証明書のディレクトリを 0 にする。指定に資源 (2) が無ければ資源のディレクトリも 0。資源が無いか、デバッグ (1) が無くて `.debug` の節があれば、SizeOfInitializedData と SizeOfImage も 0。
- 資源が無ければ、資源のディレクトリ全体を仮想の範囲に持つ節は位置と大きさの 4 欄を 0 にし、中身からはディレクトリの範囲を抜く。抜く範囲はファイル全体の位置で、ほかの節の中身にも掛かる。
- デバッグが無ければ `.debug` の節は 4 欄を 0 にして呼ばない (資源の節なら資源の扱い)。
- 再配置のディレクトリが、外す資源の表か `.debug` の節より後ろなら、それを持つ節 (重なれば表の後ろ) の番地と位置、ディレクトリの番地を 0 にする。
- 取り込みの情報 (4) が無ければ、記述子の TimeDateStamp と ForwarderChain、そして IAT を抜く。IAT は IAT のディレクトリ (12) があればその範囲、無ければ FirstThunk から OriginalFirstThunk の列の長さ。大きさ 0 の範囲は中身を二つに分ける。
- 節の中身がファイルの長さを頁に上げた終わりを超えれば、そこまで呼んでから ERROR_INVALID_PARAMETER。
- 関数が FALSE を返すと ERROR_OPERATION_ABORTED。ファイルの位置は動かない。読み取りのハンドルでよい。

## ImageLoad・ImageUnload (guest/imageload.golden・x64imageload.golden)

- 読み込んだ像は一覧に持つ。渡した名前が一覧の ModuleName と ASCII の大小を区別せず同じなら、同じ構造体を返して最後のエラーを変えない。解放は一度でよい。
- 名前のとおりに開けなければ、DllPath を SearchPath で探す (拡張子の無い名前には .exe を足す)。探したときの ModuleName は道筋全部なので、拡張子の無い名前を二度読むと別の構造体になる。
- ファイルのハンドルは開いたままで、SizeOfImage の欄はファイルの大きさ。写しは読み取りだけで、読み込み中もファイルは書き込みでも削除でも開ける。
- 成功すれば最後のエラーは 0。無い名前は 2、PE でなければ 11、空のファイルは 1006、空の名前は 87。一覧に無い構造体の ImageUnload は 87。x86 の Windows は同じ構造体を二度解放するとヒープが壊れるので、ゲストは一度だけ解放する。
- sake はシステムの DLL の中身をファイルとして持たないので、それを指す名前の ImageLoad は拒む。

## UnDecorateSymbolName

実機の記録は `guest/undname.golden`。

- 入れ物の字の数より 2 少ない字まで書く。字の数が 2 以下は ERROR_INVALID_PARAMETER。
- プロセスで初めての呼び出しは、成功しても最後の誤りが 0 になる (2 回目からは変えない)。
- UNDNAME_NO_MS_THISTYPE (0x20) と NO_CV_THISTYPE (0x40) は、両方を指定したときだけ `this` の修飾を除く。
- NO_ALLOCATION_LANGUAGE (0x10) は宣言する関数の呼び出し規約だけを除き、型の中の関数の規約は残す。
- NO_ARGUMENTS (0x2000) は名前全体を型の符号化として読む。型でない修飾名の答えは、そのままの名前か壊れた字で、名前によって違う。
- 途中で終わる名前は欠けた所に ` ?? ` を書く。NAME_ONLY はそれを書かない。
- W の版は imagehlp.dll に無い (dbghelp.dll だけが持つ)。
