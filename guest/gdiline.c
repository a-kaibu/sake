/*
 * GDI の LineTo と Rectangle の縦断シナリオ:
 * 線の画素の選び方 (端点を含むか・進め方) と矩形の枠を制御した入力で測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, void *pos);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT HGDIOBJ WINAPI ExtCreatePen(DWORD style, DWORD width, const void *brush, DWORD style_count, const DWORD *user_style);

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
    HGDIOBJ pen;
    int x;
    int y;
    int i;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiline: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    /* 白の細いペン */
    pen = CreatePen(0, 1, 0x00FFFFFFu);
    SelectObject(dstdc, pen);
    /* 水平線 (2,3)-(6,3): どの画素が灯るか。device 行 y は memory 行 15-y */
    MoveToEx(dstdc, 2, 3, NULL);
    ret = (DWORD)LineTo(dstdc, 6, 3);
    line("horz", ret);
    for (x = 1; x <= 7; x++) {
        put("h");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[(15 - 3) * 16 + x]);
        put("\r\n");
    }
    /* 垂直線 (9,2)-(9,6) */
    MoveToEx(dstdc, 9, 2, NULL);
    LineTo(dstdc, 9, 6);
    for (y = 1; y <= 7; y++) {
        put("v");
        put_hex((DWORD)y);
        put(" ");
        put_hex(dp[(15 - y) * 16 + 9]);
        put("\r\n");
    }
    /* 斜め線 (1,8)-(5,12): 45 度 */
    MoveToEx(dstdc, 1, 8, NULL);
    LineTo(dstdc, 5, 12);
    for (y = 7; y <= 13; y++) {
        for (x = 0; x <= 6; x++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("d");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put("\r\n");
            }
        }
    }
    /* 浅い斜め (8,8)-(13,10): 進め方 */
    MoveToEx(dstdc, 8, 8, NULL);
    LineTo(dstdc, 13, 10);
    for (x = 7; x <= 14; x++) {
        for (y = 7; y <= 11; y++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("s");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put("\r\n");
            }
        }
    }
    /* 浅い斜め (2,1)-(6,3): 従軸がちょうど半分になる結び目 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    MoveToEx(dstdc, 2, 1, NULL);
    LineTo(dstdc, 6, 3);
    for (x = 1; x <= 7; x++) {
        for (y = 0; y <= 4; y++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("t");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put("\r\n");
            }
        }
    }
    /* 現在の位置 */
    {
        LONG pos[2];
        pos[0] = -1; pos[1] = -1;
        GetCurrentPositionEx(dstdc, pos);
        put("pos ");
        put_hex((DWORD)pos[0]);
        put(" ");
        put_hex((DWORD)pos[1]);
        put("\r\n");
    }
    /* 矩形 (2,13)-(6,15): 枠の画素 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)Rectangle(dstdc, 2, 13, 6, 15);
    line("rect", ret);
    for (y = 12; y <= 15; y++) {
        for (x = 1; x <= 7; x++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("r");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put(" ");
                put_hex(dp[(15 - y) * 16 + x]);
                put("\r\n");
            }
        }
    }
    /* 逆転した矩形 (6,15)-(2,13): 正規化されるか */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)Rectangle(dstdc, 6, 15, 2, 13);
    line("rect.inv", ret);
    for (y = 12; y <= 15; y++) {
        for (x = 1; x <= 7; x++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("v");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put(" ");
                put_hex(dp[(15 - y) * 16 + x]);
                put("\r\n");
            }
        }
    }
    /* NULL ペンの矩形: 左と上の縁にブラシが残るか */
    SelectObject(dstdc, GetStockObject(8));
    SelectObject(dstdc, GetStockObject(0));
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)Rectangle(dstdc, 2, 13, 6, 15);
    line("rect.nullpen", ret);
    for (y = 12; y <= 15; y++) {
        for (x = 1; x <= 7; x++) {
            if (dp[(15 - y) * 16 + x] != 0) {
                put("n");
                put_hex((DWORD)x);
                put_hex((DWORD)y);
                put(" ");
                put_hex(dp[(15 - y) * 16 + x]);
                put("\r\n");
            }
        }
    }
    SelectObject(dstdc, pen);
    /* ROP2: 転送先を決まった値にして、線の画素がどう混ざるか。0 は白、1 BLACK, 6 NOT, 7 XORPEN, 9 MASKPEN, 13 COPYPEN, 15 MERGEPEN */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x00F0A5C3u;
    }
    {
        int modes[7];
        int mi;
        modes[0] = 0; modes[1] = 1; modes[2] = 6; modes[3] = 7; modes[4] = 9; modes[5] = 13; modes[6] = 15;
        for (mi = 0; mi < 7; mi++) {
            SetROP2(dstdc, modes[mi]);
            MoveToEx(dstdc, 2, mi, NULL);
            LineTo(dstdc, 5, mi);
            put("x");
            put_hex((DWORD)modes[mi]);
            put(" ");
            put_hex(dp[(15 - mi) * 16 + 2]);
            put("\r\n");
        }
        SetROP2(dstdc, 13);
    }
    /* 破線の消灯: CreatePen は背景で塗り、ExtCreatePen は塗らない */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    {
        DWORD lb[3];
        HGDIOBJ normaldot;
        HGDIOBJ extdot;
        HGDIOBJ extalt;
        lb[0] = 0; lb[1] = 0x000000ffu; lb[2] = 0;
        normaldot = CreatePen(2, 1, 0x000000ffu);
        extdot = ExtCreatePen(2, 1, lb, 0, NULL);
        extalt = ExtCreatePen(8, 1, lb, 0, NULL);
        SelectObject(dstdc, normaldot);
        MoveToEx(dstdc, 1, 7, NULL);
        LineTo(dstdc, 13, 7);
        SelectObject(dstdc, extdot);
        MoveToEx(dstdc, 1, 9, NULL);
        LineTo(dstdc, 13, 9);
        SelectObject(dstdc, extalt);
        MoveToEx(dstdc, 1, 11, NULL);
        LineTo(dstdc, 13, 11);
        put("dlit.n ");
        put_hex(dp[(15 - 7) * 16 + 1]);
        put("\r\n");
        put("dgap.n ");
        put_hex(dp[(15 - 7) * 16 + 4]);
        put("\r\n");
        put("dlit.e ");
        put_hex(dp[(15 - 9) * 16 + 1]);
        put("\r\n");
        put("dgap.e ");
        put_hex(dp[(15 - 9) * 16 + 4]);
        put("\r\n");
        put("alit.e ");
        put_hex(dp[(15 - 11) * 16 + 1]);
        put("\r\n");
        put("agap.e ");
        put_hex(dp[(15 - 11) * 16 + 2]);
        put("\r\n");
    }
    /* 検査 */
    ret = (DWORD)LineTo(NULL, 1, 1);
    line("null.dc", ret);
    put("gdiline: end\r\n");
    ExitProcess(42);
}
