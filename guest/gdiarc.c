/*
 * GDI の Arc / Chord / Pie の縦断シナリオ: 円弧の走査規則を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Arc(HDC dc, int l, int t, int r, int b, int xs, int ys, int xe, int ye);
IMPORT BOOL WINAPI ArcTo(HDC dc, int l, int t, int r, int b, int xs, int ys, int xe, int ye);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI Chord(HDC dc, int l, int t, int r, int b, int xs, int ys, int xe, int ye);
IMPORT BOOL WINAPI Pie(HDC dc, int l, int t, int r, int b, int xs, int ys, int xe, int ye);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);

#define PS_SOLID 0
#define W 24
#define H 24

static BITMAPINFO256 info;

static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

static void dump(const char *tag, DWORD *dp) {
    int x;
    int y;
    put(tag);
    put("\r\n");
    for (y = 0; y < H; y++) {
        for (x = 0; x < W; x++) {
            DWORD px = dp[(H - 1 - y) * W + x];
            put((px & 0xffffff) ? "#" : ".");
        }
        put("\r\n");
    }
}


static void pos_line(const char *name, HDC dc) {
    POINT at;
    at.x = 777;
    at.y = 777;
    GetCurrentPositionEx(dc, &at);
    put(name);
    put("=");
    put_hex((DWORD)at.x);
    put(" ");
    put_hex((DWORD)at.y);
    put("\r\n");
}

static void clear(DWORD *dp) {
    int i;
    for (i = 0; i < W * H; i++) {
        dp[i] = 0;
    }
}

void entry(void) {
    HDC dc;
    HBITMAP bmp;
    BYTE *bits = NULL;
    DWORD *dp;
    HGDIOBJ white;
    HGDIOBJ pen;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiarc: start\r\n");
    bmp = dib32(W, H, &bits);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bmp);
    if (bits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)bits;
    white = CreateSolidBrush(RGB(255, 255, 255));
    pen = CreatePen(PS_SOLID, 1, RGB(255, 255, 255));
    SelectObject(dc, white);
    SelectObject(dc, pen);
    clear(dp);
    ret = (DWORD)Arc(dc, 2, 2, 18, 18, 18, 10, 10, 2);
    line("arc", ret);
    dump("a:", dp);
    clear(dp);
    ret = (DWORD)Chord(dc, 2, 2, 18, 18, 18, 10, 10, 2);
    line("chord", ret);
    dump("c:", dp);
    clear(dp);
    ret = (DWORD)Pie(dc, 2, 2, 18, 18, 18, 10, 10, 2);
    line("pie", ret);
    dump("p:", dp);
    clear(dp);
    ret = (DWORD)Arc(dc, 4, 4, 10, 8, 10, 6, 4, 6);
    line("arc.small", ret);
    dump("s:", dp);
    line("null.arc", (DWORD)Arc(NULL, 0, 0, 8, 8, 8, 4, 4, 0));
    line("null.chord", (DWORD)Chord(NULL, 0, 0, 8, 8, 8, 4, 4, 0));
    line("null.pie", (DWORD)Pie(NULL, 0, 0, 8, 8, 8, 4, 4, 0));

    clear(dp);
    MoveToEx(dc, 0, 0, NULL);
    ret = (DWORD)ArcTo(dc, 2, 2, 18, 18, 18, 10, 10, 2);
    line("arcto", ret);
    pos_line("arcto.pos", dc);
    dump("at:", dp);
    clear(dp);
    MoveToEx(dc, 0, 0, NULL);
    ret = (DWORD)ArcTo(dc, 1, 0, 7, 17, 5, 24, 11, -2);
    line("arcto.k3", ret);
    pos_line("arcto.k3.pos", dc);
    dump("atk:", dp);


    /* 終点の方向ごとの ArcTo の位置。 */
    {
        static const int ends[8][2] = {{10, 2}, {18, 10}, {10, 18}, {2, 10}, {18, 2}, {30, 2}, {10, -10}, {30, 10}};
        int n;
        for (n = 0; n < 8; n++) {
            clear(dp);
            MoveToEx(dc, 0, 0, NULL);
            ArcTo(dc, 2, 2, 18, 18, 18, 10, ends[n][0], ends[n][1]);
            put("arcto.sweep.");
            put_hex((DWORD)n);
            put(" ");
            pos_line("=", dc);
        }
    }

    clear(dp);
    MoveToEx(dc, 0, 0, NULL);
    ret = (DWORD)ArcTo(dc, 2, 2, 18, 18, 18, 10, 18, 10);
    line("arcto.same", ret);
    pos_line("arcto.same.pos", dc);
    dump("atsame:", dp);

    clear(dp);
    MoveToEx(dc, 0, 20, NULL);
    ret = (DWORD)ArcTo(dc, 2, 2, 18, 18, 18, 2, 10, 2);
    line("arcto.corner", ret);
    pos_line("arcto.corner.pos", dc);
    dump("atc:", dp);
    line("null.arcto", (DWORD)ArcTo(NULL, 0, 0, 8, 8, 8, 4, 4, 0));

    put("gdiarc: end\r\n");
    ExitProcess(42);
}
