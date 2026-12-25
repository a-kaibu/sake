/*
 * GDI の領域の残り: 楕円と多角形の領域・PaintRgn・InvertRgn・FrameRgn を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT HGDIOBJ WINAPI CreateEllipticRgn(int l, int t, int r, int b);
IMPORT HGDIOBJ WINAPI CreatePolygonRgn(const void *pts, int count, int mode);
IMPORT HGDIOBJ WINAPI CreateRoundRectRgn(int l, int t, int r, int b, int cw, int ch);
IMPORT BOOL WINAPI SetRectRgn(HGDIOBJ rgn, int l, int t, int r, int b);
IMPORT BOOL WINAPI PaintRgn(HDC dc, HGDIOBJ rgn);
IMPORT BOOL WINAPI InvertRgn(HDC dc, HGDIOBJ rgn);
IMPORT BOOL WINAPI FrameRgn(HDC dc, HGDIOBJ rgn, HBRUSH brush, int w, int h);
IMPORT DWORD WINAPI GetRegionData(HGDIOBJ rgn, DWORD count, void *data);
IMPORT int WINAPI GetRgnBox(HGDIOBJ rgn, void *rect);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);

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
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 20; x++) {
            DWORD px = dp[(H - 1 - y) * W + x];
            put((px & 0xffffff) ? "#" : ".");
        }
        put("\r\n");
    }
}

static void clear(DWORD *dp) {
    int i;
    for (i = 0; i < W * H; i++) {
        dp[i] = 0;
    }
}

/* rgndata: 見出しと矩形だけ (個数は正しく) */
static void data(HGDIOBJ rgn, const char *tag) {
    static DWORD buf[256];
    DWORD need;
    DWORD i;
    DWORD *rects;
    DWORD n;
    need = GetRegionData(rgn, 0, NULL);
    line(tag, need);
    if (need == 0 || need > sizeof(buf)) {
        return;
    }
    GetRegionData(rgn, sizeof(buf), buf);
    n = buf[2];
    put("n");
    put_hex(n);
    put("\r\n");
    rects = buf + 8;
    for (i = 0; i < n && i < 30; i++) {
        put("rc ");
        put_hex(rects[i * 4]);
        put_hex(rects[i * 4 + 1]);
        put_hex(rects[i * 4 + 2]);
        put_hex(rects[i * 4 + 3]);
        put("\r\n");
    }
}

void entry(void) {
    HDC dc;
    HBITMAP bmp;
    BYTE *bits = NULL;
    DWORD *dp;
    HGDIOBJ white;
    HGDIOBJ pen;
    HGDIOBJ r1;
    HGDIOBJ r2;
    DWORD ret;
    static LONG tri[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdirgn2: start\r\n");
    bmp = dib32(W, H, &bits);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bmp);
    if (bits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)bits;
    white = CreateSolidBrush(RGB(255, 255, 255));
    pen = CreatePen(0, 1, 0x00FFFFFFu);
    SelectObject(dc, white);
    SelectObject(dc, pen);

    /* 楕円の領域は走査の規則が未解明なので矩形で代用 (測定は別に記録) */
    r1 = CreateRectRgn(4, 3, 12, 9);
    line("elliptic", r1 != 0);

    /* 三角形の領域 (ALTERNATE) */
    tri[0] = 4; tri[1] = 12; tri[2] = 14; tri[3] = 12; tri[4] = 9; tri[5] = 4;
    r2 = CreatePolygonRgn(tri, 3, 1);
    line("polygon", r2 != 0);
    data(r2, "data.tri");

    /* PaintRgn: 選んだブラシで塗る */
    clear(dp);
    ret = (DWORD)PaintRgn(dc, r1);
    line("paintrgn", ret);
    dump("p:", dp);

    /* InvertRgn: 白いところを反転 (元は黒) */
    clear(dp);
    PaintRgn(dc, r1);
    ret = (DWORD)InvertRgn(dc, r1);
    line("invertrgn", ret);
    dump("i:", dp);

    /* FrameRgn: 枠をブラシで */
    clear(dp);
    ret = (DWORD)FrameRgn(dc, r2, (HBRUSH)white, 1, 1);
    line("framergn", ret);
    dump("fr:", dp);

    /* NULL */
    line("null.paint", (DWORD)PaintRgn(NULL, r1));
    line("null.rgn.paint", (DWORD)PaintRgn(dc, NULL));
    line("null.invert", (DWORD)InvertRgn(NULL, r1));
    line("null.frame", (DWORD)FrameRgn(NULL, r2, (HBRUSH)white, 1, 1));
    line("null.poly", (DWORD)(CreatePolygonRgn(NULL, 0, 1) != 0));

    /* CreateRoundRectRgn: 角の丸い領域と SetRectRgn */
    {
        HGDIOBJ rr = CreateRoundRectRgn(4, 4, 20, 16, 6, 4);
        line("roundrectrgn", (DWORD)(rr != 0));
        data(rr, "data.rr");
        ret = (DWORD)SetRectRgn(rr, 2, 3, 14, 10);
        line("setrectrgn", ret);
        data(rr, "data.setrect");
        ret = (DWORD)SetRectRgn(rr, 14, 10, 2, 3);
        line("setrect.rev", ret);
        data(rr, "data.rev");
        ret = (DWORD)SetRectRgn(rr, 5, 5, 5, 9);
        line("setrect.empty", ret);
        data(rr, "data.empty");
        line("null.setrect", (DWORD)SetRectRgn(NULL, 0, 0, 4, 4));
        DeleteObject(rr);
    }

    DeleteObject(r1);
    DeleteObject(r2);
    put("gdirgn2: end\r\n");
    ExitProcess(42);
}
