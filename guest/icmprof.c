/*
 * DC の ICC プロファイルのパス (gdi32 の GetICMProfileA・GetICMProfileW)。
 *
 * - 画面の DC・窓の DC・メモリ DC・消した DC・DC でないハンドル。
 * - 入れ物の無いとき、足りないとき、ちょうどのとき、余るとき。書いた長さと、書いていない先。
 * - 色空間を替えた DC と、色の管理を ON にした DC。
 */
#include "answer.h"
#include "lowhandle.h"
#include "paint.h"

#define LCS_SRGB 0x73524742u
#define HEAD 17
#define ROOM 300

IMPORT BOOL WINAPI GetICMProfileA(HDC dc, DWORD *size, char *out);
IMPORT BOOL WINAPI GetICMProfileW(HDC dc, DWORD *size, WORD *out);
IMPORT HANDLE WINAPI CreateColorSpaceA(const void *space);
IMPORT HANDLE WINAPI SetColorSpace(HDC dc, HANDLE space);
IMPORT BOOL WINAPI DeleteColorSpace(HANDLE space);
IMPORT int WINAPI SetICMMode(HDC dc, int mode);
IMPORT HDC WINAPI CreateMetaFileA(const char *name);
IMPORT HDC WINAPI CreateEnhMetaFileA(HDC reference, const char *name, const RECT *frame, const char *text);

static DWORD size;
static char narrow[ROOM + 4];
static WORD wide[ROOM + 4];
static DWORD space[HEAD + 66];

static void filled(void) {
    DWORD i;
    for (i = 0; i < ROOM + 4; i++) {
        narrow[i] = 'z';
        wide[i] = 'z';
    }
}

static void shown(const char *text, DWORD end) {
    put("  text=");
    put(text[0] == 'z' ? "(untouched)" : text);
    put("\r\n");
    line("  after", (BYTE)text[end]);
}

static void ask_a(const char *name, HDC dc, DWORD offered, int buffered) {
    filled();
    size = offered;
    ANSWER(name, GetICMProfileA(dc, &size, buffered ? narrow : NULL));
    line("  size", size);
    if (buffered) {
        shown(narrow, size < ROOM ? size : ROOM);
    }
}

static void ask_w(const char *name, HDC dc, DWORD offered, int buffered) {
    static char text[ROOM + 4];
    DWORD i;
    filled();
    size = offered;
    ANSWER(name, GetICMProfileW(dc, &size, buffered ? wide : NULL));
    line("  size", size);
    if (buffered) {
        for (i = 0; i < ROOM; i++) {
            text[i] = (char)wide[i];
        }
        shown(text, size < ROOM ? size : ROOM);
    }
}

static void all(const char *name, HDC dc) {
    DWORD need;
    put(name);
    put("\r\n");
    ask_a(" a.query", dc, 0, 0);
    need = size;
    ask_a(" a.room", dc, ROOM, 1);
    ask_a(" a.exact", dc, need, 1);
    ask_a(" a.short", dc, need - 1, 1);
    ask_a(" a.zero", dc, 0, 1);
    ask_a(" a.null.room", dc, ROOM, 0);
    ask_w(" w.query", dc, 0, 0);
    need = size;
    ask_w(" w.room", dc, ROOM, 1);
    ask_w(" w.exact", dc, need, 1);
    ask_w(" w.short", dc, need - 1, 1);
    ask_w(" w.zero", dc, 0, 1);
}

void entry(void) {
    HDC memory;
    HDC screen;
    HANDLE made;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    all("screen", screen);
    all("memory", memory);
    all("window", GetDC(CreateWindowExA(0, "STATIC", "icm", 0, 0, 0, 32, 32, NULL, NULL, NULL, NULL)));
    all("metafile", CreateEnhMetaFileA(NULL, NULL, NULL, NULL));
    all("metafile.old", CreateMetaFileA(NULL));
    for (i = 0; i < HEAD + 66; i++) {
        space[i] = 0;
    }
    space[0] = 0x50534F43u;
    space[1] = 0x400;
    space[2] = HEAD * 4 + 260;
    space[3] = LCS_SRGB;
    space[4] = 4;
    LOW_HANDLE(made, CreateColorSpaceA(space));
    line("chosen", SetColorSpace(memory, made) != NULL);
    all("srgb.selected", memory);
    ANSWER("icm.on", SetICMMode(memory, 2));
    all("managed", memory);
    ANSWER("icm.off", SetICMMode(memory, 1));
    space[3] = 0;
    LOW_HANDLE(made, CreateColorSpaceA(space));
    line("chosen.calibrated", SetColorSpace(memory, made) != NULL);
    all("calibrated.selected", memory);
    DeleteDC(memory);
    all("deleted", memory);
    all("brush", (HDC)GetStockObject(0));
    all("null", NULL);
    ExitProcess(42);
}
