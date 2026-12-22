# usp10 を Windows 実機で測った規則

## 表とフォント (guest/dxfont.golden は CI の 1252、dxfont.ja-golden は 808 の 932、体験版 4907)

- ScriptGetProperties は 225 種類の SCRIPT_PROPERTIES の表と数を返す。表はプロセスに一つで、どの呼び出しも同じ番地
- ScriptRecordDigitSubstitution の答えは既定のロケールの LOCALE_IDIGITSUBSTITUTION と桁の文字から決まる
- ScriptGetFontProperties は選んだフォントの空白・既定・無い文字の番号を書く。初めて使う SCRIPT_CACHE は 0 から番地になり、
  ScriptFreeCache で 0 に戻る
