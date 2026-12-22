/*
 * 丸い角の矩形の領域 (CreateRoundRectRgn) と、枠のペンの無い RoundRect・Ellipse の塗る画素。
 *
 * 領域は GetRegionData の矩形 (上・下・左・右) で書き、同じ座標で塗った画素が領域と同じかを並べて書く。
 */
#include "answer.h"
#include "paint.h"

IMPORT HRGN WINAPI CreateRoundRectRgn(int left, int top, int right, int bottom, int width, int height);
IMPORT HRGN WINAPI CreateEllipticRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD size, void *data);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI FillRgn(HDC dc, HRGN region, HBRUSH brush);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *box);

#define WIDE 64
#define TALL 64

static BITMAPINFO256 info;
static DWORD data[8 + 4 * 1024];
static DWORD *front;
static DWORD *back;
static HDC drawn;
static HDC filled;

static HDC surface(DWORD **bits) {
    HDC dc = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -TALL;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0));
    SelectObject(dc, GetStockObject(8));
    SelectObject(dc, GetStockObject(0));
    return dc;
}

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        front[i] = 0;
        back[i] = 0;
    }
}

static DWORD same(void) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        if (front[i] != back[i]) {
            return 0;
        }
    }
    return 1;
}

/* 領域の矩形を、上・下・左・右を 8 ビットずつ詰めた語で書く。 */
static void rects(HRGN region) {
    DWORD i;
    data[2] = 0;
    GetRegionData(region, sizeof data, data);
    for (i = 0; i < data[2]; i++) {
        const DWORD *at = data + 8 + 4 * i;
        put(" ");
        put_hex((at[1] & 255) << 24 | (at[3] & 255) << 16 | (at[0] & 255) << 8 | (at[2] & 255));
    }
    put("\r\n");
}

/* 大きな領域は、行ごとの左右の和と掛け算の印だけを書く。 */
static void summary(const char *name, HRGN region) {
    DWORD i;
    DWORD mark = 17;
    RECT box;
    data[2] = 0;
    GetRegionData(region, sizeof data, data);
    for (i = 0; i < 4 * data[2]; i++) {
        mark = (mark ^ data[8 + i]) * 16777619u;
    }
    GetRgnBox(region, &box);
    put(name);
    put(" ");
    put_hex(data[2]);
    put(" ");
    put_hex(mark);
    words("", &box, 4);
    DeleteObject(region);
}

static void rounded(int width, int height, int across, int down) {
    HRGN region = CreateRoundRectRgn(0, 0, width, height, across, down);
    clear();
    RoundRect(drawn, 0, 0, width, height, across, down);
    FillRgn(filled, region, GetStockObject(0));
    put("round ");
    put_hex((DWORD)width << 24 | (DWORD)height << 16 | (DWORD)across << 8 | (DWORD)down);
    put(" same=");
    put_hex(same());
    rects(region);
    DeleteObject(region);
}

static void ordered(const char *name, int left, int top, int right, int bottom, int across, int down) {
    HRGN region;
    DWORD answer;
    SetLastError(MARK);
    region = CreateRoundRectRgn(left, top, right, bottom, across, down);
    answered(name, region != NULL);
    clear();
    ANSWER(" draw", RoundRect(drawn, left, top, right, bottom, across, down));
    FillRgn(filled, region, GetStockObject(0));
    answer = same();
    words(" same", &answer, 1);
    put(" rects:");
    rects(region);
    DeleteObject(region);
}

/* 枠のペンとブラシのある図形を、矩形の対角の順を変えて描いた画素が同じか。 */
static void framed(void) {
    static const int corners[][2] = {{10, 10}, {0, 0}, {-6, 8}, {7, 0}};
    HGDIOBJ pen = SelectObject(drawn, GetStockObject(6));
    HGDIOBJ other = SelectObject(filled, GetStockObject(6));
    HGDIOBJ brush = SelectObject(drawn, GetStockObject(1));
    HGDIOBJ under = SelectObject(filled, GetStockObject(1));
    DWORD i;
    for (i = 0; i < 4; i++) {
        DWORD got[4];
        int j;
        int x;
        int y;
        for (j = 0; j < 4; j++) {
            clear();
            RoundRect(drawn, j & 1 ? 30 : 5, j & 2 ? 26 : 6, j & 1 ? 5 : 30, j & 2 ? 6 : 26, corners[i][0], corners[i][1]);
            RoundRect(filled, 5, 6, 30, 26, corners[i][0] < 0 ? 6 : corners[i][0], corners[i][1]);
            got[j] = same();
        }
        words("framed", got, 4);
        for (y = 6; y < 12; y++) {
            DWORD row = 0;
            for (x = 0; x < 32; x++) {
                row = row << 1 | (back[y * WIDE + x] != 0);
            }
            put(" ");
            put_hex(row);
        }
        put("\r\n");
    }
    SelectObject(drawn, pen);
    SelectObject(filled, other);
    SelectObject(drawn, brush);
    SelectObject(filled, under);
}

void entry(void) {
    static const BYTE sizes[][2] = {{1, 1}, {2, 9}, {3, 3}, {4, 4}, {5, 8}, {8, 5}, {9, 9}, {12, 8}, {13, 20}, {24, 11}, {31, 32}, {50, 40}};
    static const BYTE corners[][2] = {{1, 1}, {2, 2}, {3, 3}, {4, 4}, {5, 4}, {4, 7}, {8, 8}, {9, 3}, {15, 11}, {20, 30}, {60, 60}};
    static const WORD large[][2] = {{41, 41}, {40, 41}, {41, 7}, {57, 90}, {100, 60}, {99, 101}, {200, 150}, {333, 77}, {500, 499}, {640, 480}, {900, 1000}, {2, 300}, {300, 2}, {3, 700}};
    static const WORD round_large[][4] = {{100, 80, 20, 20}, {333, 77, 40, 60}, {640, 480, 100, 50}, {500, 500, 499, 501}, {800, 600, 799, 2}, {1000, 900, 333, 444}};
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    drawn = surface(&front);
    filled = surface(&back);
    for (i = 0; i < sizeof sizes / 2; i++) {
        for (j = 0; j < sizeof corners / 2; j++) {
            rounded(sizes[i][0], sizes[i][1], corners[j][0], corners[j][1]);
        }
    }
    ordered("plain", 5, 6, 30, 26, 10, 10);
    ordered("swapped.x", 30, 6, 5, 26, 10, 10);
    ordered("swapped.y", 5, 26, 30, 6, 10, 10);
    ordered("swapped.both", 30, 26, 5, 6, 10, 10);
    ordered("negative.width", 5, 6, 30, 26, -10, 10);
    ordered("negative.height", 5, 6, 30, 26, 10, -10);
    ordered("negative.both", 5, 6, 30, 26, -10, -10);
    ordered("zero.width", 5, 6, 30, 26, 0, 10);
    ordered("zero.height", 5, 6, 30, 26, 10, 0);
    ordered("zero.both", 5, 6, 30, 26, 0, 0);
    ordered("empty.x", 5, 6, 5, 26, 10, 10);
    ordered("empty.y", 5, 6, 30, 6, 10, 10);
    ordered("off.left", -7, -9, 18, 11, 10, 10);
    framed();
    for (i = 0; i < sizeof large / 4; i++) {
        HRGN region = CreateEllipticRgn(0, 0, large[i][0], large[i][1]);
        put_hex((DWORD)large[i][0] << 16 | large[i][1]);
        summary(" ellipse", region);
    }
    for (i = 0; i < sizeof round_large / 8; i++) {
        HRGN region = CreateRoundRectRgn(3, 5, 3 + round_large[i][0], 5 + round_large[i][1], round_large[i][2], round_large[i][3]);
        put_hex((DWORD)round_large[i][0] << 16 | round_large[i][1]);
        summary(" round", region);
    }
    clear();
    Ellipse(drawn, 0, 0, 61, 47);
    {
        HRGN region = CreateEllipticRgn(0, 0, 61, 47);
        DWORD answer;
        FillRgn(filled, region, GetStockObject(0));
        answer = same();
        words("ellipse.same", &answer, 1);
        rects(region);
    }
    ExitProcess(42);
}
