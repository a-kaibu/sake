/*
 * CMYK への変換が部品の表をどこまで読むかの測定: 変換の後の CanConvert の最後のエラーと、塊を読んだ後に登録されていない名前を尋ねたときの
 * 最後のエラー。手順は wicloaded.h。
 */
#include "wicloaded.h"

static const GUID NOBODY = {0x12345678, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    ink();
    can("bgra", F_BGR24, F_BGRA);
    turns("nobody", F_BGR24, &NOBODY);
    turns("nobody", F_BGR24, &NOBODY);
    asked(2, "/hIST");
    asked(2, "/none");
    RELEASE(wic);
    CoUninitialize();
    wic = factory();
    can("bgra", F_BGR24, F_BGRA);
    turns("nobody", F_BGR24, &NOBODY);
    asked(2, "/none");
    put("wicinklist: end\r\n");
    ExitProcess(42);
}
