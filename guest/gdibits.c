/*
 * GDI の GetDIBits と SetDIBits の縦断シナリオ: 画素の転送の規則を測る。
 * 32 ビットの DIB セクションに位置で符号化した画素を入れ、行の順と戻り値を読む。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bmp, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT int WINAPI SetDIBits(HDC dc, HGDIOBJ bmp, UINT start, UINT lines, const void *bits, const void *info, UINT usage);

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
    HBITMAP bmp;
    BYTE *bits = NULL;
    DWORD *dp;
    static DWORD buf[32];
    static BYTE hdr[64];
    DWORD *hp = (DWORD *)hdr;
    int x;
    int y;
    int i;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdibits: start\r\n");
    bmp = dib32(4, 4, &bits);
    dstdc = CreateCompatibleDC(NULL);
    line("setup", bits != NULL);
    if (bits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)bits;
    /* 位置で符号化: memory 行 m・列 x は B=0x40+x+16*m (G=0 R=0) */
    for (i = 0; i < 16; i++) {
        int m = i / 4;
        int xx = i % 4;
        dp[i] = (DWORD)(0x40 + xx + 16 * m);
    }
    SelectObject(dstdc, bmp);
    /* GetDIBits で全部読む: 見出しは 32bit BI_RGB 幅4高さ4 */
    for (i = 0; i < 16; i++) {
        hp[i] = 0;
    }
    hp[0] = 40; hp[1] = 4; hp[2] = 4; hp[3] = 1 | (32u << 16); hp[4] = 0;
    for (i = 0; i < 32; i++) {
        buf[i] = 0xEEEEEEEEu;
    }
    ret = (DWORD)GetDIBits(dstdc, bmp, 0, 4, buf, hdr, 0);
    line("get.all", ret);
    for (y = 0; y < 4; y++) {
        put("g");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 4; x++) {
            put_hex(buf[y * 4 + x] & 0xFFu);
        }
        put("\r\n");
    }
    /* start=1 lines=2: どの行が来るか。戻り値は */
    for (i = 0; i < 32; i++) {
        buf[i] = 0xEEEEEEEEu;
    }
    ret = (DWORD)GetDIBits(dstdc, bmp, 1, 2, buf, hdr, 0);
    line("get.part", ret);
    for (y = 0; y < 2; y++) {
        put("p");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 4; x++) {
            put_hex(buf[y * 4 + x] & 0xFFu);
        }
        put("\r\n");
    }
    /* lines が高さを超える: 戻り値は */
    ret = (DWORD)GetDIBits(dstdc, bmp, 0, 100, buf, hdr, 0);
    line("get.over", ret);
    /* 上向きの出力 (高さが負) */
    hp[2] = (DWORD)-4;
    for (i = 0; i < 32; i++) {
        buf[i] = 0xEEEEEEEEu;
    }
    ret = (DWORD)GetDIBits(dstdc, bmp, 0, 4, buf, hdr, 0);
    line("get.top", ret);
    for (y = 0; y < 2; y++) {
        put("t");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 4; x++) {
            put_hex(buf[y * 4 + x] & 0xFFu);
        }
        put("\r\n");
    }
    hp[2] = 4;
    /* SetDIBits で書く: buf に符号化を入れて */
    for (i = 0; i < 16; i++) {
        int m = i / 4;
        int xx = i % 4;
        buf[i] = (DWORD)(0x80 + xx + 16 * m);
    }
    /* まずセクションを全ゼロに */
    for (i = 0; i < 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)SetDIBits(dstdc, bmp, 0, 4, buf, hdr, 0);
    line("set.all", ret);
    for (y = 0; y < 4; y++) {
        put("s");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 4; x++) {
            put_hex(dp[y * 4 + x] & 0xFFu);
        }
        put("\r\n");
    }
    /* SetDIBits start=2 lines=1: どこに行くか */
    for (i = 0; i < 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)SetDIBits(dstdc, bmp, 2, 1, buf, hdr, 0);
    line("set.part", ret);
    for (y = 0; y < 4; y++) {
        put("q");
        put_hex((DWORD)y);
        put(" ");
        for (x = 0; x < 4; x++) {
            put_hex(dp[y * 4 + x] & 0xFFu);
        }
        put("\r\n");
    }
    /* 検査 */
    ret = (DWORD)GetDIBits(NULL, bmp, 0, 4, buf, hdr, 0);
    line("nulldc.get", ret);
    ret = (DWORD)GetDIBits(dstdc, NULL, 0, 4, buf, hdr, 0);
    line("nullbmp.get", ret);
    ret = (DWORD)SetDIBits(NULL, bmp, 0, 4, buf, hdr, 0);
    line("nulldc.set", ret);
    put("gdibits: end\r\n");
    ExitProcess(42);
}
