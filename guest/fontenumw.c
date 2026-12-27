/*
 * 英語版の Windows (1252) の W の書体の列挙 EnumFontFamiliesExW: DEFAULT_CHARSET と空の名前 (Notepad++ の書体の一覧)。
 * 出力の書き方は guest/widefont.h。行は ROWS_FIRST 番目から ROWS_MAX 番目までで、二つのゲスト (初めの半分はこれ、残りは
 * guest/fontenumwrest.c) に分けて書く。32 ビットと x64 の両方から呼ぶ。
 */
#ifndef ROWS_MAX
#define ROWS_MAX 487
#endif
#include "widefont.h"

IMPORT UINT WINAPI GetACP(void);

void entry(void) {
    static const WCHAR empty[] = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontenumw: start\r\nacp=");
    put_hex(GetACP());
    put("\r\n");
    list(0x01, empty, -1);
    ExitProcess(42);
}
