/* "MS Shell Dlg" (コードページ 1252 では Microsoft Sans Serif) と "Microsoft Sans Serif" の、命令を使う大きさの ASCII の字を品質と書体ごとに並べた画素を書くゲスト。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);

/* 字を並べて書く画素の大きさ。 */
#define WIDE 320
#define TALL 84
/* 一行に並べる字の数。 */
#define ROW 32
#define FIRST 0x20
#define LAST 0x7E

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

void entry(void) {
    static BITMAPINFOHEADER header = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0};
    static const int heights[] = {-11, -13, -16, -19};
    static const DWORD qualities[] = {0, 1, 2, 5, 0};
    static const char *const faces[] = {"MS Shell Dlg", "Microsoft Sans Serif"};
    void *memory;
    HDC dc;
    int h, f, c, row;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &memory, NULL, 0));
    bits = memory;
    for (h = 0; h < 4; h++) {
        /* 品質と書体の組ごと: 全ての字を並べた画素。 */
        for (f = 0; f < 5; f++) {
            SelectObject(dc, CreateFontA(heights[h], 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, qualities[f], 0, faces[f == 4]));
            clear(TALL);
            for (row = 0; FIRST + row * ROW <= LAST; row++) {
                char line[ROW];
                int count = 0;
                for (c = FIRST + row * ROW; c <= LAST && count < ROW; c++) {
                    line[count++] = (char)c;
                }
                TextOutA(dc, 2, row * 28 + 2, line, count);
            }
            put("size");
            put_hex((DWORD)-heights[h]);
            put("face");
            put_hex((DWORD)(f == 4));
            put("quality");
            put_hex(qualities[f]);
            put("lines");
            put_hex(digest(WIDE, TALL));
            put("\n");
        }
    }
    ExitProcess(42);
}
