/*
 * IDWriteFont1..3 と IDWriteFontFace1..3 の、色・PANOSE・キャレット・Unicode の範囲・縦の字形・手元にあるかの呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef unsigned short GLYPH;
typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef HRESULT(WINAPI *GOTFN)(void *self, void **got);
typedef void(WINAPI *DUMPFN)(void *self, void *out);
typedef HRESULT(WINAPI *RANGESFN)(void *self, DWORD max, DWORD *ranges, DWORD *count);
typedef DWORD(WINAPI *ONEFN)(void *self, DWORD one);
typedef HRESULT(WINAPI *MANYFN)(void *self, const void *items, DWORD count, DWORD flag, BOOL *local);

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

/* sum は、sake の書体と CI の Windows の書体が同じ版のときだけ比べられる。 */
static void ranges(const char *what, void *object, DWORD slot, DWORD max, DWORD summed) {
    static DWORD found[16384];
    DWORD count = 0xAAAAAAAAu, i;
    HRESULT hr;
    for (i = 0; i < 16384; i++) {
        found[i] = 0xAAAAAAAAu;
    }
    SetLastError(1234);
    hr = SLOT(object, slot, RANGESFN)(object, max, max == 0 ? NULL : found, &count);
    add(what);
    add_field(" max=", max);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" count=", count);
    add_field(" error=", GetLastError());
    flush();
    add(what);
    add(" first");
    for (i = 0; i < 12 && i < 2 * max; i++) {
        add(" ");
        add_hex(found[i], 5);
    }
    flush();
    if (hr == 0 && summed) {
        DWORD sum = 0;
        for (i = 0; i < 2 * count && i < 16384; i++) {
            sum = sum * 31u + found[i];
        }
        say("sum", sum);
    }
}

static void caret(void *face) {
    static unsigned char bytes[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        bytes[i] = 0xaa;
    }
    SetLastError(1234);
    SLOT(face, 20, DUMPFN)(face, bytes);
    add("caret=");
    for (i = 0; i < 8; i++) {
        add_hex(bytes[i], 2);
    }
    add_field(" error=", GetLastError());
    flush();
}

static void of_font(const char *name, const WCHAR *family_name, DWORD weight, DWORD style, DWORD summed) {
    DWORD index = 0, count = 1, i;
    BOOL exists = 0, local = 9;
    void *family = NULL, *font = NULL, *face = NULL;
    static const DWORD codes[3] = {'A', 0x6F22, 0x110000};
    static const GLYPH glyphs[3] = {3, 0, 0xFFFF};
    static unsigned char panose[12];
    add(name);
    add_field(" weight=", weight);
    add_field(" style=", style);
    flush();
    SLOT(collection, 5, FINDFN)(collection, family_name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 7, MATCHFN)(family, weight, 5, style, &font);
    SLOT(font, 13, GOTFN)(font, &face);
    say("font color", SLOT(font, 18, NUMBERFN)(font));
    say("font locality", SLOT(font, 23, NUMBERFN)(font));
    ranges("font ranges", font, 16, 0, summed);
    ranges("font ranges", font, 16, 2, summed);
    ranges("font ranges", font, 16, 8192, summed);
    say("face color", SLOT(face, 30, NUMBERFN)(face));
    say("palettes", SLOT(face, 31, NUMBERFN)(face));
    say("entries", SLOT(face, 32, NUMBERFN)(face));
    say("vertical", SLOT(face, 29, NUMBERFN)(face));
    caret(face);
    ranges("face ranges", face, 21, 0, summed);
    ranges("face ranges", face, 21, 1, summed);
    ranges("face ranges", face, 21, 8192, summed);
    for (i = 0; i < 12; i++) {
        panose[i] = 0xaa;
    }
    SLOT(face, 36, DUMPFN)(face, panose);
    add("panose=");
    for (i = 0; i < 12; i++) {
        add_hex(panose[i], 2);
    }
    flush();
    for (i = 0; i < 3; i++) {
        say("character local", SLOT(face, 45, ONEFN)(face, codes[i]));
        say("glyph local", SLOT(face, 46, ONEFN)(face, glyphs[i]));
    }
    for (count = 0; count <= 3; count += 3) {
        local = 9;
        say("characters hr", (DWORD)SLOT(face, 47, MANYFN)(face, codes, count, 0, &local));
        say("local", (DWORD)local);
        local = 9;
        say("glyphs hr", (DWORD)SLOT(face, 48, MANYFN)(face, glyphs, count, 0, &local));
        say("local", (DWORD)local);
    }
    release(face);
    release(font);
    release(family);
}

/* 番号の並びや書き出し先が NULL のとき。 */
static void nulls(void) {
    DWORD index = 0, count = 0xAAAAAAAAu;
    BOOL exists = 0, local = 9;
    void *family = NULL, *font = NULL, *face = NULL;
    HRESULT hr;
    SLOT(collection, 5, FINDFN)(collection, L"Verdana", &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 7, MATCHFN)(family, 400, 5, 0, &font);
    SLOT(font, 13, GOTFN)(font, &face);
    SetLastError(1234);
    hr = SLOT(face, 21, RANGESFN)(face, 5, NULL, &count);
    say("null ranges hr", (DWORD)hr);
    say("count", count);
    say("null characters hr", (DWORD)SLOT(face, 47, MANYFN)(face, NULL, 3, 0, &local));
    say("local", (DWORD)local);
    local = 9;
    say("null glyphs hr", (DWORD)SLOT(face, 48, MANYFN)(face, NULL, 3, 0, &local));
    say("local", (DWORD)local);
    release(face);
    release(font);
    release(family);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwmore");
    of_font("segoe", L"Segoe UI", 400, 0, 0);
    of_font("segoe bold italic", L"Segoe UI", 700, 2, 0);
    of_font("verdana", L"Verdana", 400, 0, 1);
    of_font("verdana oblique", L"Verdana", 400, 1, 1);
    of_font("gothic", L"MS Gothic", 400, 0, 1);
    of_font("gothic simulated", L"MS Gothic", 700, 2, 1);
    of_font("sans", L"Microsoft Sans Serif", 400, 0, 0);
    of_font("segoe light", L"Segoe UI", 300, 0, 0);
    nulls();
    put("dwmore: done\r\n");
    ExitProcess(42);
}
