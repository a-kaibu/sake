/*
 * 既定の System フォント (jvgasys.fon のラスタ) のテキスト描画の縦断シナリオ。
 * フォントを作らず SelectObject もしない — メモリ DC の既定のフォントが System。
 */
#include "out.h"
#include "gdi.h"

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT BOOL WINAPI ExtTextOutA(HDC dc, int x, int y, UINT opt, const RECT *rect, const char *s, UINT len, const LONG *dx);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

#define W 64
#define H 20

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

static void clear(DWORD *dp) {
    int i;
    for (i = 0; i < W * H; i++) {
        dp[i] = 0;
    }
}

int entry(void) {
    HDC dc;
    HBITMAP bmp;
    BYTE *bits = NULL;
    DWORD *dp;
    DWORD ret;
    static RECT opaque = {2, 0, 34, 16};
    static const char kana[] = "\xb1\xb2\xb3";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdisysdraw: start\r\n");
    bmp = dib32(W, H, &bits);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, bmp);
    if (bits == NULL) {
        return 42;
    }
    dp = (DWORD *)bits;
    SetTextColor(dc, RGB(255, 255, 255));
    SetBkMode(dc, 1);

    /* 基本: ASCII を左上天揃えで */
    clear(dp);
    ret = (DWORD)TextOutA(dc, 2, 0, "ABab", 4);
    line("t.basic", ret);
    dump("tb:", dp);

    /* 半角カナ (cp932 の 0xb1-0xb3) */
    clear(dp);
    ret = (DWORD)TextOutA(dc, 2, 0, kana, 3);
    line("t.kana", ret);
    dump("tk:", dp);

    /* ExtTextOutA は成功すると最後のエラーを 0 にする */
    SetLastError(0x7b);
    ret = (DWORD)ExtTextOutA(dc, 2, 0, 0, NULL, "AB", 2, NULL);
    line("e.ret", ret);
    line("e.error", GetLastError());

    /* TextOutA の成功の最後のエラー */
    SetLastError(0x7b);
    ret = (DWORD)TextOutA(dc, 2, 0, "AB", 2);
    line("t.ret", ret);
    line("t.error", GetLastError());

    /* ETO_OPAQUE: 渡した矩形を背景で塗る */
    clear(dp);
    ret = (DWORD)ExtTextOutA(dc, 2, 0, 2, &opaque, "AB", 2, NULL);
    line("e.opaque", ret);
    dump("to:", dp);

    /* ExtTextOutA の dx の列 */
    {
        static LONG dxs[2] = {12, 12};
        clear(dp);
        ret = (DWORD)ExtTextOutA(dc, 2, 0, 0, NULL, "AB", 2, dxs);
        line("e.dx", ret);
        dump("td:", dp);
    }

    put("gdisysdraw: end\r\n");
    return 42;
}
