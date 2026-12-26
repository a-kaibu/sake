/*
 * dwmapi の DwmGetColorizationColor。返す色と不透明かどうか、最後のエラー、NULL の入れ物の扱いを出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HRESULT WINAPI DwmGetColorizationColor(DWORD *color, BOOL *opaque);

#define MARK 1234u
#define UNSET 0xfeedfaceu

static void ask(const char *name, DWORD *color, BOOL *opaque) {
    SetLastError(MARK);
    HRESULT result = DwmGetColorizationColor(color, opaque);
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" result", (DWORD)result);
    line(" error", error);
}

void entry(void) {
    DWORD color = UNSET;
    BOOL opaque = (BOOL)UNSET;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwmcolor: start\r\n");
    ask("both", &color, &opaque);
    line(" color", color);
    line(" opaque", (DWORD)opaque);
    color = UNSET;
    opaque = (BOOL)UNSET;
    ask("again", &color, &opaque);
    line(" color", color);
    line(" opaque", (DWORD)opaque);
    opaque = (BOOL)UNSET;
    ask("color.null", NULL, &opaque);
    line(" opaque", (DWORD)opaque);
    color = UNSET;
    ask("opaque.null", &color, NULL);
    line(" color", color);
    ask("both.null", NULL, NULL);
    put("dwmcolor: end\r\n");
    ExitProcess(42);
}
