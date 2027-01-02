/*
 * GetCharacterPlacementW: 書体と旗ごとの、戻り値と GCP_RESULTSW の欄。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT DWORD WINAPI GetCharacterPlacementW(HDC dc, const WORD *text, int count, int extent, void *results, DWORD flags);
IMPORT DWORD WINAPI GetFontLanguageInfo(HDC dc);

typedef struct {
    DWORD size;
    WORD *out_string;
    UINT *order;
    int *dx;
    int *caret;
    char *class_;
    WORD *glyphs;
    UINT count;
    int fit;
} RESULTS;

#define ROOM 12

static WORD out_string[ROOM];
static UINT order[ROOM];
static int dx[ROOM];
static int caret[ROOM];
static char classes[ROOM];
static WORD glyphs[ROOM];

static void values(const char *name, const void *data, int width) {
    int i;
    put(name);
    for (i = 0; i < ROOM; i++) {
        put(" ");
        put_hex(width == 4 ? ((const DWORD *)data)[i] : width == 2 ? ((const WORD *)data)[i] : ((const unsigned char *)data)[i]);
    }
    put("\r\n");
}

static void placed(HDC dc, const WORD *text, int count, int extent, DWORD flags, int classed) {
    RESULTS r = {sizeof r, out_string, order, dx, caret, classes, glyphs, ROOM, -1};
    DWORD got;
    int i;
    for (i = 0; i < ROOM; i++) {
        out_string[i] = 0xCCCC;
        order[i] = 0xCCCCCCCC;
        dx[i] = -1;
        caret[i] = -1;
        classes[i] = (char)classed;
        glyphs[i] = 0xCCCC;
    }
    SetLastError(1234u);
    got = GetCharacterPlacementW(dc, text, count, extent, &r, flags);
    line("got", got);
    line(" error", GetLastError());
    line(" count", r.count);
    line(" fit", (DWORD)r.fit);
    values(" out", out_string, 2);
    values(" order", order, 4);
    values(" dx", dx, 4);
    values(" caret", caret, 4);
    values(" class", classes, 1);
    values(" glyphs", glyphs, 2);
}

void entry(void) {
    static const WORD text[] = {'A', 'V', ' ', 'T', 'o', '.', '1', 0};
    static const char *const faces[] = {"Segoe UI", "Verdana", "MS Gothic"};
    static const DWORD flags[] = {0, 2, 8, 0x10, 0x18, 0x100000};
    HDC dc;
    int f, g;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    for (f = 0; f < 3; f++) {
        SelectObject(dc, CreateFontA(-24, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, faces[f]));
        put(faces[f]);
        put("\r\n");
        line("info", GetFontLanguageInfo(dc));
        line("null", GetCharacterPlacementW(dc, text, 7, 0, NULL, 0));
        line("null.kern", GetCharacterPlacementW(dc, text, 7, 0, NULL, 8));
        for (g = 0; g < 6; g++) {
            line("flags", flags[g]);
            placed(dc, text, 7, flags[g] == 0x100000 ? 50 : 0, flags[g], 0x55);
        }
        line("zero", 0);
        placed(dc, text, 0, 0, 0, 0x55);
    }
    ExitProcess(42);
}
