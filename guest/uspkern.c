/* ScriptPlace の進みに入る詰め幅: 書体と大きさごとに、ScriptPlace の進みと GetCharWidthI の送り幅を並べる。 */
#include "uspface.h"

IMPORT BOOL WINAPI GetCharWidthI(HDC dc, UINT first, UINT count, WORD *glyphs, int *widths);

static const WCHAR TEXT[] = {'T', 'o', 'A', 'V', 'A', 'W', 'a', 'T', 'e', 'L', 'T', 'P', '.', 'V', ',', 'r', '.', 'y', '.', 'f', 'j', 'f', 'f', '1', '1'};
#define LENGTH 25

/* 一つの書体と大きさの、グリフの番号、送り幅、ScriptPlace の進みとずれ、並び全体の余白。 */
static void measured(const char *face, int height) {
    HGDIOBJ old = SelectObject(dc, CreateFontA(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face));
    WORD analysis;
    int widths[ROOM], i;
    cache = NULL;
    cleared();
    ScriptItemize(TEXT, LENGTH, ROOM - 1, NULL, NULL, items, &found);
    analysis = items[0].analysis;
    put(face);
    put(" ");
    number(height);
    put(" items ");
    number(found);
    ANSWER(" shape", ScriptShape(dc, &cache, TEXT, LENGTH, ROOM, &analysis, glyphs, clusters, visible, &made));
    ANSWER(" place", ScriptPlace(dc, &cache, glyphs, made, visible, &analysis, steps, offsets, abc));
    GetCharWidthI(dc, 0, (UINT)made, glyphs, widths);
    put(" glyphs ");
    shorts(glyphs, made);
    put(" widths ");
    row(widths, made);
    put(" steps ");
    row(steps, made);
    put(" offsets ");
    for (i = 0; i < 2 * made; i++) {
        if (offsets[i] != 0) {
            number(i);
            put(":");
            number(offsets[i]);
            put(" ");
        }
    }
    put(" abc ");
    row(abc, 3);
    put("\r\n");
    ScriptFreeCache(&cache);
    DeleteObject(SelectObject(dc, old));
}

void entry(void) {
    static const char *const NAMES[] = {"Verdana", "Segoe UI", "Microsoft Sans Serif", "Meiryo"};
    static const int HEIGHTS[] = {-9, -11, -12, -13, -15, -16, -19, -20, -24, -27, -32, -48, -64, -96, -128, -192, -256, -2048};
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    for (i = 0; i < 4; i++) {
        for (j = 0; j < sizeof HEIGHTS / sizeof *HEIGHTS; j++) {
            measured(NAMES[i], HEIGHTS[j]);
        }
    }
    ExitProcess(42);
}
