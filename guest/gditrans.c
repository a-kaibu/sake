/*

 * GDI の TransparentBlt (msimg32) の縦断シナリオ:

 * キーの色に一致する画素を写さない規則、一致の判定 (道ごと・アルファ)、

 * 引数の検査 (大きさ・向き) を制御した画素で測る。

 */

#include "out.h"

#include "gdi.h"



IMPORT BOOL WINAPI GdiTransparentBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, COLORREF key);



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

    HDC srcdc;

    HBITMAP dstbmp;

    HBITMAP srcbmp;

    BYTE *dstbits = NULL;

    BYTE *srcbits = NULL;

    DWORD *dp;

    DWORD *sp;

    int x;

    DWORD ret;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    put("gditrans: start\r\n");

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

    /* 転送先は全部 0x11/0x22/0x33/0x44。転送元は行ごとにキーとの違いを変える:

       キーは 00RRGGBB = 0x00010203 (B=3 G=2 R=1)。

       メモリ行 15 (device 行 0) に試験の画素を並べる: */

    for (x = 0; x < 16 * 16; x++) {

        dp[x] = 0x44332211u;

        sp[x] = 0x99887766u;

    }

    /* キー R=0x11 G=0x22 B=0x33 (COLORREF 0x00332211)。メモリ B,G,R,A の一致は (33,22,11,xx)。 */
    sp[15 * 16 + 0] = 0x00112233u;   /* キーに一致 (alpha 0) */
    sp[15 * 16 + 1] = 0x7f112233u;   /* alpha だけ違う */
    sp[15 * 16 + 2] = 0x00112234u;   /* B だけ違う */
    sp[15 * 16 + 3] = 0x00112243u;   /* G だけ違う */
    sp[15 * 16 + 4] = 0x00122233u;   /* R だけ違う */
    sp[15 * 16 + 5] = 0x00556677u;   /* 全部違う */
    sp[15 * 16 + 6] = 0xff112233u;   /* alpha 255 で RGB は一致 */
    sp[15 * 16 + 7] = 0x00112233u;   /* キーに一致 */
    ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, 8, 1, 0x00332211u);

    line("basic", ret);

    for (x = 0; x < 8; x++) {

        put("px");

        put_hex((DWORD)x);

        put(" ");

        put_hex(dp[15 * 16 + x]);

        put("\r\n");

    }

    /* 検査: 大きさ 0・負・縮小・拡大・範囲の外 */

    ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 0, 5, srcdc, 0, 0, 8, 8, 0x00030201u);

    line("zero.width", ret);

    ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, -3, 5, srcdc, 0, 0, 8, 8, 0x00030201u);

    line("neg.width", ret);

    ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 8, 8, srcdc, 0, 0, 4, 4, 0x00030201u);

    line("enlarge", ret);

    ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 20, 20, srcdc, 0, 0, 16, 16, 0x00030201u);

    line("beyond", ret);

    /* 24 ビットの転送元: キーに一致する画素は飛ばされるか */

    {

        BYTE *bits24 = NULL;

        HBITMAP bmp24;

        HDC dc24;

        int i;

        info.header.bit_count = 24;

        bmp24 = CreateDIBSection(NULL, &info, 0, (void **)&bits24, NULL, 0);

        dc24 = CreateCompatibleDC(NULL);

        SelectObject(dc24, bmp24);

        line("setup24", bits24 != NULL);

        if (bits24 != NULL) {

            /* メモリ行 15 (device 行 0): stride は 16*3=48。画素 x のバイトは 48*15+x*3。

               キー R=0x30 G=0x20 B=0x10: byte0=B=0x10 byte1=G=0x20 byte2=R=0x30 */

            for (i = 0; i < 16 * 16 * 3; i++) {

                bits24[i] = 0;

            }

            for (x = 0; x < 8; x++) {

                bits24[48 * 15 + x * 3 + 0] = 0x33;

                bits24[48 * 15 + x * 3 + 1] = 0x22;

                bits24[48 * 15 + x * 3 + 2] = 0x11;

            }

            /* 偶数 x はキーに一致、奇数 x は R を +1 */

            for (x = 1; x < 8; x += 2) {

                bits24[48 * 15 + x * 3 + 2] = 0x12;

            }

            for (i = 0; i < 16 * 16; i++) {

                dp[i] = 0x44332211u;

            }

            ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 8, 1, dc24, 0, 0, 8, 1, 0x00332211u);

            line("bit24", ret);

            for (x = 0; x < 8; x++) {

                put("pb");

                put_hex((DWORD)x);

                put(" ");

                put_hex(dp[15 * 16 + x]);

                put("\r\n");

            }

        }

    }



    /* 縮小と拡大の写像: どの転送元の画素がどこに写るか。
       device 行 0-1 に画素を並べ、2x1 に縮小・4x1 に拡大する。 */
    {
        int i;
        /* device 行 0 (= メモリ行 15): x = 0..3 で B = 0x40+x。行 1 (行 14) は B = 0x50+x */
        for (x = 0; x < 4; x++) {
            sp[15 * 16 + x] = 0x00000040u + (DWORD)x;
            sp[14 * 16 + x] = 0x00000050u + (DWORD)x;
        }
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0x44332211u;
        }
        /* 4x2 → 2x1 に縮小: どの画素が選ばれるか (キーは絶対に一致しない色) */
        ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 2, 1, srcdc, 0, 0, 4, 2, 0x00000001u);
        line("shrink", ret);
        for (x = 0; x < 2; x++) {
            put("sh");
            put_hex((DWORD)x);
            put(" ");
            put_hex(dp[15 * 16 + x]);
            put("\r\n");
        }
        /* 2x1 → 4x1 に拡大: 画素の並び方 */
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0x44332211u;
        }
        ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 4, 1, srcdc, 0, 0, 2, 1, 0x00000001u);
        line("grow", ret);
        for (x = 0; x < 4; x++) {
            put("gr");
            put_hex((DWORD)x);
            put(" ");
            put_hex(dp[15 * 16 + x]);
            put("\r\n");
        }
        /* 3x1 → 5x1 の非整数倍拡大 */
        sp[15 * 16 + 2] = 0x00000042u;
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0x44332211u;
        }
        ret = (DWORD)GdiTransparentBlt(dstdc, 0, 0, 5, 1, srcdc, 0, 0, 3, 1, 0x00000001u);
        line("grow35", ret);
        for (x = 0; x < 5; x++) {
            put("g5");
            put_hex((DWORD)x);
            put(" ");
            put_hex(dp[15 * 16 + x]);
            put("\r\n");
        }
    }

    /* NULL の DC */

    ret = (DWORD)GdiTransparentBlt(NULL, 0, 0, 8, 8, srcdc, 0, 0, 8, 8, 0x00030201u);

    line("null.dc", ret);

    put("gditrans: end\r\n");

    ExitProcess(42);

}

