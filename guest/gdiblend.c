/*
 * GDI の AlphaBlend (msimg32) の縦断シナリオ:
 * 制御した画素の値で、ピクセル毎アルファと定数アルファの合成の規則、
 * 引数の検査 (形式・大きさ・向き) を書く。
 *
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI GdiAlphaBlend(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD blend);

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

/* BLENDFUNCTION を DWORD として組み立てる: over 0, flags, constant, format。 */
static DWORD blendfn(DWORD constant, DWORD format) {
    return constant << 16 | format << 24;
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
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiblend: start\r\n");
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
    /* 制御入力: 転送元は赤 200・緑 100・青 50 でアルファを画素ごとに 0..255、
       転送先は赤 40・緑 90・青 140・アルファ 77 で一様。
       画素 x にアルファ x*16 + x/16 (0, 17, 34, ... の分散した値) を入れる。 */
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            DWORD a = (DWORD)((y * 16 + x) % 256);
            /* BGRA の並び: 青・緑・赤・アルファ。 */
            sp[y * 16 + x] = 50u | 100u << 8 | 200u << 16 | a << 24;
            dp[y * 16 + x] = 140u | 90u << 8 | 40u << 16 | 77u << 24;
        }
    }
    /* 定数 255 + AC_SRC_ALPHA: ピクセル毎アルファのみ。 */
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 16, 16, srcdc, 0, 0, 16, 16, blendfn(255, 1));
    line("blend.perpixel", ret);
    /* print all: memory pixel i has alpha i%256, lines are b g r a */
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            DWORD v = dp[y * 16 + x];
            put_hex(v & 0xFFu);
            put(" ");
            put_hex(v >> 8 & 0xFFu);
            put(" ");
            put_hex(v >> 16 & 0xFFu);
            put(" ");
            put_hex(v >> 24 & 0xFFu);
            put("\r\n");
        }
    }
    /* reproduce exact failing inputs: sp=198 d=141 sa 120..135 */
    for (y = 0; y < 16 * 16; y++) {
        dp[y] = 141u | 141u << 8 | 141u << 16 | 77u << 24;
    }
    for (x = 0; x < 16; x++) {
        DWORD a = (DWORD)(120 + x);
        sp[15 * 16 + x] = 198u | 198u << 8 | 198u << 16 | a << 24;
    }
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 16, 1, srcdc, 0, 0, 16, 1, blendfn(255, 1));
    line("repro", ret);
    for (x = 0; x < 16; x++) {
        DWORD v = dp[15 * 16 + x];
        put("rp");
        put_hex((DWORD)x);
        put(" ");
        put_hex(v & 0xFFu);
        put("\r\n");
    }
    /* 同じ入力で定数 128 + AC_SRC_ALPHA (定数とピクセル毎の両方)。 */
    for (y = 0; y < 16 * 16; y++) {
        dp[y] = 140u | 90u << 8 | 40u << 16 | 77u << 24;
    }
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 16, 16, srcdc, 0, 0, 16, 16, blendfn(128, 1));
    line("blend.both", ret);
    {
        int idx[3];
        int i;
        idx[0] = 0;
        idx[1] = 128;
        idx[2] = 255;
        for (i = 0; i < 3; i++) {
            DWORD v = dp[idx[i]];
            put("bb");
            put_hex((DWORD)idx[i]);
            put(" ");
            put_hex(v);
            put("\r\n");
        }
    }
    /* 定数のみ (flags 0) の確認: 定数 0・128・255。 */
    {
        DWORD constants[3];
        int i;
        constants[0] = 0;
        constants[1] = 128;
        constants[2] = 255;
        for (i = 0; i < 3; i++) {
            for (y = 0; y < 16 * 16; y++) {
                dp[y] = 140u | 90u << 8 | 40u << 16 | 77u << 24;
            }
            ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 1, 1, srcdc, 0, 0, 1, 1, blendfn(constants[i], 0));
            put("cc");
            put_hex(constants[i]);
            put(" ");
            put_hex(ret);
            put(" ");
            put_hex(dp[15 * 16]);
            put("\r\n");
        }
    }
    /* 検査: 大きさ 0、負の大きさ、縮小・拡大、32 ビットでない面、範囲の外。 */
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 0, 5, srcdc, 0, 0, 16, 16, blendfn(255, 0));
    line("zero.width", ret);
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, -3, 5, srcdc, 0, 0, 16, 16, blendfn(255, 0));
    line("neg.width", ret);
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 8, 8, srcdc, 0, 0, 16, 16, blendfn(255, 0));
    line("shrink", ret);
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 20, 20, srcdc, 0, 0, 16, 16, blendfn(255, 0));
    line("beyond", ret);
    ret = (DWORD)GdiAlphaBlend(dstdc, 0, 0, 8, 8, srcdc, 0, 0, 4, 4, blendfn(255, 0));
    line("enlarge", ret);
    put("gdiblend: end\r\n");
    ExitProcess(42);
}
