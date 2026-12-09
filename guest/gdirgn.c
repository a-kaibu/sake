/*
 * GDI の領域の縦断シナリオ: 矩形の領域と組み合わせと描画への影響を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT int WINAPI CombineRgn(HGDIOBJ dst, HGDIOBJ a, HGDIOBJ b, int mode);
IMPORT int WINAPI FillRgn(HDC dc, HGDIOBJ rgn, HBRUSH brush);
IMPORT BOOL WINAPI PtInRegion(HGDIOBJ rgn, int x, int y);
IMPORT BOOL WINAPI RectInRegion(HGDIOBJ rgn, const void *rect);
IMPORT int WINAPI OffsetRgn(HGDIOBJ rgn, int dx, int dy);
IMPORT BOOL WINAPI EqualRgn(HGDIOBJ a, HGDIOBJ b);
IMPORT DWORD WINAPI GetRegionData(HGDIOBJ rgn, DWORD count, void *data);
IMPORT int WINAPI GetRgnBox(HGDIOBJ rgn, void *rect);
IMPORT int WINAPI GetClipRgn(HDC dc, HGDIOBJ rgn);
IMPORT int WINAPI ExtSelectClipRgn(HDC dc, HGDIOBJ rgn, int mode);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ obj);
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

static void show(const char *tag, LONG *rc) {
    int i;
    put(tag);
    put(" ");
    for (i = 0; i < 4; i++) {
        put_hex((DWORD)rc[i]);
    }
    put("\r\n");
}

/* rgndata: 先頭の RGNDATAHEADER と矩形の並びを出す */
static void data(HGDIOBJ rgn, const char *tag) {
    static DWORD buf[64];
    DWORD need;
    DWORD count;
    DWORD i;
    DWORD *rects;
    need = GetRegionData(rgn, 0, NULL);
    line(tag, need);
    if (need == 0 || need > sizeof(buf)) {
        return;
    }
    count = GetRegionData(rgn, sizeof(buf), buf);
    line("got", count);
    put("hdr ");
    put_hex(buf[0]);
    put_hex(buf[1]);
    put_hex(buf[2]);
    put_hex(buf[3]);
    put("\r\n");
    rects = buf + 8;
    for (i = 0; i < buf[3]; i++) {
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
    HGDIOBJ r3;
    LONG rc[4];
    static LONG all[4];
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdirgn: start\r\n");
    bmp = dib32(W, H, &bits);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bmp);
    if (bits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)bits;
    all[0] = 0; all[1] = 0; all[2] = W; all[3] = H;
    white = CreateSolidBrush(RGB(255, 255, 255));
    pen = CreatePen(0, 1, 0x00FFFFFFu);
    SelectObject(dc, white);
    SelectObject(dc, pen);

    /* 矩形の領域: 点数と箱 */
    r1 = CreateRectRgn(4, 4, 10, 8);
    line("createrect", r1 != 0);
    line("pt.in", (DWORD)PtInRegion(r1, 6, 6));
    line("pt.edge", (DWORD)PtInRegion(r1, 10, 6));
    line("pt.left", (DWORD)PtInRegion(r1, 4, 4));
    line("pt.out", (DWORD)PtInRegion(r1, 3, 3));
    ret = (DWORD)GetRgnBox(r1, rc);
    line("box", ret);
    show("rb", rc);
    data(r1, "data.rect");

    /* 空の矩形 (幅 0) の領域 */
    r2 = CreateRectRgn(5, 5, 5, 9);
    line("empty.w0", r2 != 0);
    line("empty.box", (DWORD)GetRgnBox(r2, rc));
    show("eb", rc);
    line("empty.pt", (DWORD)PtInRegion(r2, 5, 6));
    DeleteObject(r2);

    /* CombineRgn: 重なる 2 つの矩形で 5 つのモード */
    r2 = CreateRectRgn(7, 5, 13, 9);
    r3 = CreateRectRgn(0, 0, 1, 1);
    line("or", (DWORD)CombineRgn(r3, r1, r2, 2));
    data(r3, "data.or");
    line("and", (DWORD)CombineRgn(r3, r1, r2, 1));
    data(r3, "data.and");
    line("xor", (DWORD)CombineRgn(r3, r1, r2, 3));
    data(r3, "data.xor");
    line("diff", (DWORD)CombineRgn(r3, r1, r2, 4));
    data(r3, "data.diff");
    line("copy", (DWORD)CombineRgn(r3, r1, r2, 5));
    data(r3, "data.copy");
    line("bad.mode", (DWORD)CombineRgn(r3, r1, r2, 9));
    line("null.dst", (DWORD)CombineRgn(NULL, r1, r2, 2));
    line("null.a", (DWORD)CombineRgn(r3, NULL, r2, 2));

    /* EqualRgn / OffsetRgn */
    line("equal.self", (DWORD)EqualRgn(r1, r1));
    line("equal.other", (DWORD)EqualRgn(r1, r2));
    ret = (DWORD)OffsetRgn(r2, 1, 2);
    line("offset", ret);
    ret = (DWORD)GetRgnBox(r2, rc);
    show("ob", rc);
    line("equal.after", (DWORD)EqualRgn(r1, r2));

    /* RectInRegion */
    {
        static LONG ra[4];
        static LONG rb[4];
        ra[0] = 4; ra[1] = 4; ra[2] = 10; ra[3] = 8;
        line("rin.in", (DWORD)RectInRegion(r1, ra));
        rb[0] = 0; rb[1] = 0; rb[2] = 6; rb[3] = 6;
        line("rin.part", (DWORD)RectInRegion(r1, rb));
        rb[0] = 20; rb[1] = 20; rb[2] = 22; rb[3] = 22;
        line("rin.out", (DWORD)RectInRegion(r1, rb));
    }

    /* FillRgn: 領域をブラシで塗る */
    clear(dp);
    ret = (DWORD)FillRgn(dc, r1, (HBRUSH)white);
    line("fillrgn", ret);
    dump("f:", dp);

    /* SelectClipRgn: 領域で描画を切る。写しか参照か — 選んだ後で領域をずらす */
    clear(dp);
    ret = (DWORD)SelectClipRgn(dc, r1);
    line("selectclip", ret);
    FillRect(dc, (const RECT *)all, (HBRUSH)white);
    dump("clip1:", dp);
    /* 選んだ後で元の領域をずらしても clip が変わるか */
    OffsetRgn(r1, 8, 8);
    clear(dp);
    FillRect(dc, (const RECT *)all, (HBRUSH)white);
    dump("clip2:", dp);

    /* GetClipRgn: clip の領域を取り出す */
    ret = (DWORD)GetClipRgn(dc, r2);
    line("getclip", ret);
    ret = (DWORD)GetRgnBox(r2, rc);
    show("gc", rc);

    /* ExtSelectClipRgn: RGN_OR で広げる */
    SelectClipRgn(dc, NULL);
    {
        HGDIOBJ r4 = CreateRectRgn(2, 2, 8, 6);
        HGDIOBJ r5 = CreateRectRgn(12, 2, 18, 6);
        SelectClipRgn(dc, r4);
        ret = (DWORD)ExtSelectClipRgn(dc, r5, 2);
        line("extselect.or", ret);
        clear(dp);
        FillRect(dc, (const RECT *)all, (HBRUSH)white);
        dump("ext:", dp);
        DeleteObject(r4);
        DeleteObject(r5);
    }

    /* NULL */
    line("null.createrect", 1);
    line("null.fillrgn", (DWORD)FillRgn(NULL, r1, (HBRUSH)white));
    line("null.rgn.fill", (DWORD)FillRgn(dc, NULL, (HBRUSH)white));
    line("null.pt", (DWORD)PtInRegion(NULL, 1, 1));
    line("null.box", (DWORD)GetRgnBox(NULL, rc));
    line("null.offset", (DWORD)OffsetRgn(NULL, 1, 1));
    line("null.data", (DWORD)GetRegionData(NULL, 0, NULL));
    line("type", (DWORD)GetObjectType(r1));

    DeleteObject(r1);
    DeleteObject(r2);
    DeleteObject(r3);
    put("gdirgn: end\r\n");
    ExitProcess(42);
}
