/*
 * GDI の PlgBlt の縦断シナリオ:
 * 平行四辺形への写像でどの転送元の画素がどこへ写るか、
 * 引数の検査を制御した画素で測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI PlgBlt(HDC dst, void *points, HDC src, int sx, int sy, int sw, int sh, HBITMAP mask, int mx, int my);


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

static void dump(DWORD *dp, int rows) {
    int x;
    int y;
    for (y = 0; y < rows; y++) {
        put("r");
        put_hex((DWORD)y);
        for (x = 0; x < 16; x++) {
            put(" ");
            /* device 行 y = メモリ行 15-y、画素の B だけ (位置符号) */
            put_hex(dp[(15 - y) * 16 + x] & 0xFFu);
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HDC srcdc;
    HBITMAP dstbmp;
    HBITMAP srcbmp;
    BYTE *dstbits = NULL;
    BYTE *srcbits = NULL;
    DWORD *dp;
    DWORD *sp;
    int x;
    int y;
    DWORD ret;
    POINT pts[3];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiplg: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    srcbmp = dib32(16, 16, &srcbits);
    dstdc = CreateCompatibleDC(NULL);
    srcdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    SelectObject(srcdc, srcbmp);
    line("setup", dstbits != NULL && srcbits != NULL);
    if (dstbits == NULL || srcbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    sp = (DWORD *)srcbits;
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
        sp[x] = 0u;
    }
    /* 転送元は位置符号: device (x,y) = メモリ行 15-y の画素に B = y*16+x */
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8; x++) {
            sp[(15 - y) * 16 + x] = (DWORD)(0x40 + y * 16 + x);
        }
    }
    /* 軸に平行な平行四辺形: (2,2),(6,2),(2,6) — 4x4 をそのまま写すはず */
    pts[0].x = 2; pts[0].y = 2;
    pts[1].x = 6; pts[1].y = 2;
    pts[2].x = 2; pts[2].y = 6;
    ret = (DWORD)PlgBlt(dstdc, pts, srcdc, 0, 0, 4, 4, NULL, 0, 0);
    line("axis", ret);
    dump(dp, 8);
    /* 90 度回転: 上辺が縦に。points (10,2),(10,6),(14,2) */
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }
    pts[0].x = 10; pts[0].y = 2;
    pts[1].x = 10; pts[1].y = 6;
    pts[2].x = 14; pts[2].y = 2;
    ret = (DWORD)PlgBlt(dstdc, pts, srcdc, 0, 0, 4, 4, NULL, 0, 0);
    line("rot90", ret);
    dump(dp, 8);
    /* せん断: 上辺を右へ 2 ずらす */
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }
    pts[0].x = 4; pts[0].y = 10;
    pts[1].x = 8; pts[1].y = 10;
    pts[2].x = 2; pts[2].y = 14;
    ret = (DWORD)PlgBlt(dstdc, pts, srcdc, 0, 0, 4, 4, NULL, 0, 0);
    line("shear", ret);
    {
        int dx2;
        int dy2;
        for (dy2 = 8; dy2 < 16; dy2++) {
            put("s");
            put_hex((DWORD)dy2);
            for (dx2 = 0; dx2 < 16; dx2++) {
                put(" ");
                put_hex(dp[(15 - dy2) * 16 + dx2] & 0xFFu);
            }
            put("\r\n");
        }
    }
    /* 検査: NULL の DC、負の大きさ */
    ret = (DWORD)PlgBlt(NULL, pts, srcdc, 0, 0, 4, 4, NULL, 0, 0);
    line("null.dc", ret);
    ret = (DWORD)PlgBlt(dstdc, pts, srcdc, 0, 0, -4, 4, NULL, 0, 0);
    line("neg.width", ret);
    ret = (DWORD)PlgBlt(dstdc, pts, srcdc, 0, 0, 0, 4, NULL, 0, 0);
    line("zero.width", ret);
    put("gdiplg: end\r\n");
    ExitProcess(42);
}
