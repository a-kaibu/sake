/* "Microsoft Sans Serif" の 0x20 以上の太字を品質ごとに並べた画素を書くゲスト。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);

/* 字を並べて書く画素の大きさ。 */
#define WIDE 320
#define TALL 224
/* 一行に並べる字の数。 */
#define ROW 28
#define FIRST 0x20
#define LAST 0xFF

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

/* 面に無い字と、一字ずつの照合で画素の違った字。 */
static int skipped(int c) {
    return c == '7' || c == 'K' || c == 'X' || c == 0x9F || c == 0xDD || c == 0x7F || c == 0x81 || c == 0x83 || c == 0x88 || c == 0x8D || c == 0x8F || c == 0x90 || c == 0x99 || c == 0x9D || c == 0xA5 || c == 0xBE || c == 0xD8 || c == 0xE7 || c == 0xF8;
}

void entry(void) {
    static BITMAPINFOHEADER header = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0};
    static const int heights[] = {-13, -14};
    static const DWORD qualities[] = {1, 2, 5};
    static const char *const faces[] = {"Microsoft Sans Serif"};
    void *memory;
    HDC dc;
    int h, f, c, row;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &memory, NULL, 0));
    bits = memory;
    for (h = 0; h < 2; h++) {
        /* 品質と書体の組ごと: 全ての字を並べた画素。 */
        for (f = 0; f < 3; f++) {
            SelectObject(dc, CreateFontA(heights[h], 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, qualities[f], 0, faces[0]));
            clear(TALL);
            for (row = 0; FIRST + row * ROW <= LAST; row++) {
                char line[ROW];
                int count = 0;
                for (c = FIRST + row * ROW; c <= LAST && count < ROW; c++) {
                    if (!skipped(c)) {
                        line[count++] = (char)c;
                    }
                }
                TextOutA(dc, 2, row * 28 + 2, line, count);
            }
            put("size");
            put_hex((DWORD)-heights[h]);
            put("face");
            put_hex(0);
            put("quality");
            put_hex(qualities[f]);
            put("lines");
            put_hex(digest(WIDE, TALL));
            put("\n");
        }
    }
    ExitProcess(42);
}
