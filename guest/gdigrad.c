/*
 * GDI の GradientFill の縦断シナリオ:
 * 矩形のグラデーションで 16 ビットの色がどう補間されて 8 ビットになるか、
 * 引数の検査を制御した入力で測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI GdiGradientFill(HDC dc, void *vertices, unsigned int nvertices, void *elements, unsigned int nelements, unsigned int mode);

typedef struct { LONG x; LONG y; WORD red; WORD green; WORD blue; WORD alpha; } TRIVERTEX; /* user.h に無ければ */

typedef struct { DWORD upperleft; DWORD lowerright; } GRADIENT_RECT;

static BITMAPINFO256 info;

static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int x;
    int y;
    DWORD ret;
    static TRIVERTEX verts[2];
    static GRADIENT_RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdigrad: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }
    /* 縦のグラデーション: 頂点 0 = (0,0) 赤 0x0000、頂点 1 = (0,4) 赤 0xFFFF。
       矩形は頂点 0 を上左・頂点 1 を下右とする。画素 (0,0)-(0,3) の赤を見る。 */
    verts[0].x = 0; verts[0].y = 0;
    verts[0].red = 0x0000u; verts[0].green = 0x0000u; verts[0].blue = 0x0000u; verts[0].alpha = 0x0000u;
    verts[1].x = 4; verts[1].y = 4;
    verts[1].red = 0xFFFFu; verts[1].green = 0x8000u; verts[1].blue = 0x4000u; verts[1].alpha = 0x0000u;
    rect.upperleft = 0; rect.lowerright = 1;
    /* GRADIENT_FILL_RECT_V = 1 */
    ret = (DWORD)GdiGradientFill(dstdc, verts, 2, &rect, 1, 1u);
    line("vert", ret);
    for (y = 0; y < 5; y++) {
        put("v");
        put_hex((DWORD)y);
        put(" ");
        put_hex(dp[(15 - y) * 16 + 0]);
        put("\r\n");
    }
    /* 横のグラデーション: 頂点 (0,0) → (4,0)、GRADIENT_FILL_RECT_H = 0 */
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }

    ret = (DWORD)GdiGradientFill(dstdc, verts, 2, &rect, 1, 0u);
    line("horz", ret);
    for (x = 0; x < 5; x++) {
        put("h");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* 検査: NULL の DC、頂点の数が違う、矩形の番号が範囲の外 */
    ret = (DWORD)GdiGradientFill(NULL, verts, 2, &rect, 1, 0u);
    line("null.dc", ret);
    ret = (DWORD)GdiGradientFill(dstdc, verts, 1, &rect, 1, 0u);
    line("one.vertex", ret);
    rect.lowerright = 5;
    ret = (DWORD)GdiGradientFill(dstdc, verts, 2, &rect, 1, 0u);
    line("bad.index", ret);
    rect.lowerright = 1;
    ret = (DWORD)GdiGradientFill(dstdc, verts, 2, NULL, 0, 0u);
    line("no.elements", ret);
    put("gdigrad: end\r\n");
    ExitProcess(42);
}
