/*
 * タイマの能力の縦断シナリオ (winmm の timeGetDevCaps)。NScripter は起動で timeGetDevCaps(&caps, 8) を呼ぶ。
 *
 * - 大きさ 8 (TIMECAPS)、それより大きい 16、小さい 4 と 0、NULL の入れ物。
 * 入れ物は 0xEE で埋めてから渡し、答えと最後のエラーと入れ物の 4 語を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT UINT WINAPI timeGetDevCaps(void *caps, UINT size);

#define MARK 1234u

static void caps(const char *name, int null, UINT size) {
    DWORD words[4];
    UINT result;
    int i;
    for (i = 0; i < 4; i++) {
        words[i] = 0xEEEEEEEEu;
    }
    SetLastError(MARK);
    result = timeGetDevCaps(null ? NULL : words, size);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put(" caps=");
    for (i = 0; i < 4; i++) {
        put_hex(words[i]);
        put(i < 3 ? "," : "\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timecaps: start\r\n");
    caps("caps.8", 0, 8);
    caps("caps.16", 0, 16);
    caps("caps.4", 0, 4);
    caps("caps.0", 0, 0);
    caps("caps.null", 1, 8);
    put("timecaps: end\r\n");
    ExitProcess(42);
}
