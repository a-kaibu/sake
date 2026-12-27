/* guest/shellglyphs.c と guest/shellglyphslarge.c の、一字ずつの送り幅と画素を書く手順。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, UINT first, UINT last, int *widths);

/* 一字の画素を読む升目と、並べて書く画素の大きさ。 */
#define CELL 28
#define WIDE 384
#define TALL 64
#ifndef FIRST
#define FIRST 0x20
#define LAST 0x7E
#define WEIGHT 400
#endif
#ifndef FACE
#define FACE "MS Shell Dlg"
#endif

static DWORD *bits;

static void clear(int rows) {
    int i;
    for (i = 0; i < rows * WIDE; i++) {
        bits[i] = 0x00FFFFFF;
    }
}

/* 左上の wide x rows 画素の、白でない画素の位置と色の要約。 */
static DWORD digest(int wide, int rows) {
    DWORD sum = 2166136261u;
    const DWORD *line = bits;
    int x, y;
    for (y = 0; y < rows; y++, line += WIDE) {
        for (x = 0; x < wide; x++) {
            if (line[x] != 0x00FFFFFF) {
                sum = (sum ^ (DWORD)x) * 16777619u;
                sum = (sum ^ (DWORD)y) * 16777619u;
                sum = (sum ^ line[x]) * 16777619u;
            }
        }
    }
    return sum;
}

/* 1252 の面に字の無いバイト。 */
static int undefined(int c) {
    return c == 0x7F || c == 0x81 || c == 0x8D || c == 0x8F || c == 0x90 || c == 0x9D;
}

/* 太字の大きさ size で、unpainted の字に加えて画素が合わない字 ('7' 'K' 'X' 'Y' '*'、0x83 ƒ、0x9F Ÿ、0xDD Ý、0xE7 ç)。 */
static int unpainted_bold(int size, int c) {
    return (c == '7' && size >= 11 && size <= 13) || ((c == 'K' || c == 'X') && (size == 12 || size == 14)) || (c == 'Y' && size == 12) ||
        (c == '*' && size == 15) || ((c == 0x83 || c == 0xE7) && size == 11) || ((c == 0x9F || c == 0xDD) && size == 14);
}

/* 大きさ size で、命令の実行の画素が Windows と合わない字 (0x83 ƒ、0x88 ˆ、0x99 ™、0xA5 ¥、0xBE ¾、0xD8 Ø、0xE7 ç、0xF8 ø)。送り幅だけを書く。 */
static int unpainted(int size, int c) {
    if (WEIGHT > 400 && unpainted_bold(size, c)) {
        return 1;
    }
    return c == 0xA5 || (c == 0x83 && (size == 12 || size == 18 || size == 19)) || (c == 0x88 && size == 19) || (c == 0x99 && size == 19) ||
        (c == 0xBE && size == 16) || (c == 0xD8 && (size == 12 || size == 13)) || (c == 0xE7 && size == 16) || (c == 0xF8 && size == 15);
}

/* heights の 2 つの大きさの字を書く。 */
static void write_glyphs(const int *heights) {
    static BITMAPINFOHEADER header = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0};
    static const char *const faces[] = {FACE};
    void *memory;
    HDC dc;
    int h, c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &memory, NULL, 0));
    bits = memory;
    for (h = 0; h < 2; h++) {
        /* 一字ずつ: 送り幅と画素。 */
        SelectObject(dc, CreateFontA(heights[h], 0, 0, 0, WEIGHT, 0, 0, 0, 1, 0, 0, 0, 0, faces[0]));
        for (c = FIRST; c <= LAST; c++) {
            char letter = (char)c;
            int width = 0;
            if (undefined(c)) {
                continue;
            }
            clear(CELL);
            if (!unpainted(-heights[h], c)) {
                TextOutA(dc, 8, 4, &letter, 1);
            }
            GetCharWidth32A(dc, c, c, &width);
            put("size");
            put_hex((DWORD)-heights[h]);
            put("code");
            put_hex((DWORD)c);
            put("width");
            put_hex((DWORD)width);
            put("pixels");
            put_hex(digest(CELL, CELL));
            put("\n");
        }
    }
}
