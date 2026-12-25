/*
 * 機械の書体を深い面で使ってから浅い面へ戻したとき、使い方と字のどの組で字の前後の隙間に ClearType が残るかを読むゲスト。
 *
 * 一行は、使い方の文字 (`used` を見よ)、字の番号、浅い面で読んだ送り幅、浅い面で読んだ前後の隙間。`e` の ASCII の字は、走るたびに
 * 答えが変わるので読まない (docs/measured/gdi32.md)。
 */
#include "textout.h"
#include "number.h"
#include "lowhandle.h"

IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidth32W(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, void *size);
IMPORT BOOL WINAPI GetTextExtentExPointW(HDC dc, const WCHAR *text, int count, int limit, int *fit, int *places, void *size);

/* 書体を一度使う。 */
static void used(char what, const WCHAR *text, int count) {
    static DWORD room[8];
    WORD glyphs[2];
    int fit;
    switch (what) {
    case 'a':
        GetCharABCWidthsW(dc, text[0], text[0], room);
        break;
    case 'w':
        GetCharWidth32W(dc, text[0], text[0], room);
        break;
    case 'g':
        GetGlyphIndicesW(dc, text, count, glyphs, 0);
        break;
    case 'x':
        GetTextExtentExPointW(dc, text, count, 0, &fit, NULL, room);
        break;
    case 'e':
        GetTextExtentPoint32W(dc, text, count, room);
        break;
    default:
        ExtTextOutW(dc, 0, 0, 0, NULL, text, count, NULL);
        break;
    }
}

static void sides(void) {
    static const WCHAR letters[] = {'A', 'j', '('};
    DWORD i, k;
    for (i = 0; i < 3; i++) {
        int abc[3] = {-99, -99, -99};
        put(GetCharABCWidthsW(dc, letters[i], letters[i], abc) ? " " : " x");
        for (k = 0; k < 3; k++) {
            put(k ? "," : "");
            number(abc[k]);
        }
    }
}

static void tried(const char *face, HGDIOBJ deep, char what, const WCHAR *text) {
    HGDIOBJ font = CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, face), stock, shallow;
    int width = -99, count = text[1] ? 2 : 1;
    char name[2] = {what, 0};
    dc = CreateCompatibleDC(NULL);
    stock = SelectObject(dc, font);
    shallow = SelectObject(dc, deep);
    used(what, text, count);
    SelectObject(dc, shallow);
    put(name);
    put(" ");
    number(text[0]);
    if (count == 2) {
        put("+");
        number(text[1]);
    }
    put(":");
    /* 送り幅を読むと書体を使ったことになるが、浅い面なので跡は変わらない。 */
    GetCharWidth32W(dc, 'A', 'A', &width);
    put(" ");
    number(width);
    put(" |");
    sides();
    put("\r\n");
    SelectObject(dc, stock);
    DeleteDC(dc);
    DeleteObject(font);
}

void entry(void) {
    static const char *const FACES[] = {"MS PGothic", "MS Gothic"};
    static const WCHAR ASCII[] = {'A', 0};
    static const WCHAR NEAR_ONES[][3] = {{0xB1}, {0x391}, {0x410}, {0x2026}, {'A', 0x391}};
    static const struct {
        char what;
        WCHAR text[3];
    } FIRST[] = {
        {'t', {0x398}}, {'x', {0x39B}}, {'e', {0x39E}}, {'w', {0x3A0}}, {'g', {0x3A3}}, {'a', {0x3A6}},
        {'w', {0x3044}}, {'g', {0x3046}}, {'a', {0x3048}}, {'w', {0x4E00}}, {'g', {0x4E01}}, {'a', {0x4E03}},
    };
    static const WCHAR FAR_ONES[][3] = {{0x3001}, {0x3042}, {0x30A2}, {0x4E9C}, {0xFF21}, {0xFF71}, {'A', 0x3042}, {0x3042, 'A'}};
    static struct { BITMAPINFOHEADER header; } info;
    void *memory;
    HGDIOBJ deep;
    DWORD i, k, f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    info.header.size = 40;
    info.header.width = 16;
    info.header.height = -16;
    info.header.planes = 1;
    info.header.bit_count = 32;
    LOW_HANDLE(deep, CreateDIBSection(NULL, &info.header, DIB_RGB_COLORS, &memory, NULL, 0));
    /* 前の使い方に依らない組: 字ごとに、プロセスの中で初めて使う。 */
    for (f = 0; f < 2; f++) {
        put("# ");
        put(FACES[f]);
        put("\r\n");
        for (i = 0; i < sizeof FIRST / sizeof FIRST[0]; i++) {
            tried(FACES[f], deep, FIRST[i].what, FIRST[i].text);
        }
        for (k = 0; k < 5; k++) {
            tried(FACES[f], deep, "awgxt"[k], ASCII);
        }
        for (i = 0; i < sizeof NEAR_ONES / sizeof NEAR_ONES[0]; i++) {
            for (k = 0; k < 6; k++) {
                tried(FACES[f], deep, "awgxet"[k], NEAR_ONES[i]);
            }
        }
    }
    /* 仮名と漢字を描くか、寸法を読んだ跡。 */
    for (f = 0; f < 2; f++) {
        put("# ");
        put(FACES[f]);
        put("\r\n");
        for (k = 0; k < 3; k++) {
            for (i = 0; i < sizeof FAR_ONES / sizeof FAR_ONES[0]; i++) {
                tried(FACES[f], deep, "txe"[k], FAR_ONES[i]);
            }
        }
    }
    ExitProcess(42);
}
