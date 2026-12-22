# oleaut32 の実機の測定

## BSTR (guest/bstr.golden、808、2026-12-21、体験版 b502)

- 返す番地は 8 で割って 4 余る。前の 4 バイトがバイトの長さ、終わりに 16 ビットの 0。中の 0 も写す。
- SysAllocStringLen は成功すると最後のエラーを 0 にする。長さ 0 も NULL でない BSTR。元が NULL なら場所だけを取る (中身は決まらない)。
- 長さ 0x80000000 と 0xFFFFFFFF は NULL で最後のエラーを変えない (バイトの数があふれる)。0x3FFFFFFF と 0x7FFFFFF0 は NULL と ERROR_NOT_ENOUGH_MEMORY。
- SysReAllocStringLen は TRUE で最後のエラーは 0。元が NULL なら前の中身を長さの分だけ残し、自分の中を指す元も正しく写す。NULL の BSTR には新しく作る。大きすぎる長さなら FALSE で前の BSTR と最後のエラーを保つ。
- SysFreeString は最後のエラーを 0 にし、NULL なら何もせず変えない。

## SAFEARRAY (samake.golden・sause.golden、windows-2025)

- 記述は CoTaskMemAlloc の一つのブロック。先頭の 16 バイトに IID (FADF_HAVEIID) か、その最後の語に型 (FADF_HAVEVARTYPE) を置き、
  返す番地は 16 バイト後ろ。範囲は次元の逆の順。データは別のブロックで、SafeArrayCreateVector だけは記述のすぐ後ろ
  (FADF_CREATEVECTOR)
- 要素になる型: 1 バイト 10・11、2 バイト 2・B・12、4 バイト 3・4・A・13・16・17・25・26、8 バイト 5・6・7・14・15、16 バイト E、
  BSTR (8)・IDispatch (9)・IUnknown (D) の 4 バイト、VARIANT (C) の 16 バイト。他は (VT_ARRAY や VT_BYREF の付いたものも、
  IRecordInfo の無い 24 も) NULL で、最後のエラーは変えない
- 大きさは要素の大きさから置いてある順に掛け、途中で 32 ビットを超えたら、後ろに 0 個の次元が在っても断る
- 最後のエラー: 確保か解放をした成功は 0。SafeArrayCreate のデータが取れない失敗も 0 (記述を放すため)。SafeArrayCreateVector と
  SafeArrayAllocData の取れない失敗は 8。引数で断る失敗は変えない
- SafeArrayGetUBound は、数が 0x7FFFFFFF を超えると何も書かず、和だけが超えると -1 を書く。どちらも DISP_E_OVERFLOW
- 錠の数が 0xFFFF のとき、SafeArrayPutElement は錠の数を変えず、SafeArrayGetElement は一つ減らす。どちらも E_UNEXPECTED
- SafeArrayRedim は、大きさを確かめる前に最後のエラーを 0 にする。断られた配列は元のまま。記述と同じブロックのデータは、
  増えなければ動かない
- SafeArrayDestroyData は、FADF_STATIC ならデータを 0 で埋めて残し、FADF_AUTO・FADF_EMBEDDED なら触れない
- FADF_RECORD の立った配列は、放すときに記述の前の IRecordInfo を呼ぶ (無ければ落ちる)

## スレッドのエラーの情報 (errinfo.golden・errgive.golden・errtouch.golden・errorder.golden、windows-2025)

- 情報はスレッドごとに一つ。SetErrorInfo は前の情報を Release してから新しい情報を AddRef する (同じ情報でも)。GetErrorInfo は IErrorInfo を QueryInterface で頼み、断られればその答えと NULL で情報は残り、受け取れば情報を Release して手放す。
- 予約の引数が 0 でなければ E_INVALIDARG。GetErrorInfo は NULL を書く。最後のエラーは変えない。
- スレッドで初めての呼び出しは最後のエラーを 0 にする。CoInitialize・OleInitialize を先に呼んでいれば (終わらせた後でも) 変えない。CoUninitialize だけ・CoGetMalloc・CoCreateGuid・CoTaskMemAlloc・予約の引数の誤りは数えない。
- 最後の CoUninitialize・OleUninitialize は情報を Release して手放す。COM を初期化したまま終わるスレッドも、FLS の後始末の後に Release する。COM を初期化していないスレッドは Release しない。
