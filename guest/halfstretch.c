/*
 * StretchBlt と StretchDIBits の HALFTONE の伸縮: 大きさの組と中身の種類ごとに、転送先の画素のハッシュを出す。
 * 中身は乱数の色と、二色の乱数 (2×2 の市松のならしが働く)。SRCCOPY でない ROP と、大きな元も測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI StretchDIBits(HDC dc, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy, const void *bits, const void *info, UINT usage, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

#define SIDE 16
#define OUT 12
#define BIG 64
#define WIDE 96

static BITMAPINFO256 info;
static const int sizes[] = { 1, 2, 3, 5, 7, 8 };
#define SIZES ((int)(sizeof sizes / sizeof sizes[0]))

static DWORD state;

static DWORD next(void) {
    state = state * 1103515245u + 12345u;
    return (state >> 16) ^ (state << 13);
}

static HBITMAP dib(LONG width, LONG height, WORD bits, BYTE **out_bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)out_bits, NULL, 0);
}

static DWORD fnv(const DWORD *pixels, int count) {
    DWORD hash = 2166136261u;
    int i;
    for (i = 0; i < count; i++) {
        hash = (hash ^ pixels[i]) * 16777619u;
    }
    return hash;
}

static void report(const char *name, int kind, int sw, int sh, int dw, int dh, const DWORD *pixels, int count, DWORD ret) {
    put(name);
    put(" ");
    put_hex((DWORD)kind);
    put(" ");
    put_hex((DWORD)sw);
    put(" ");
    put_hex((DWORD)sh);
    put(" ");
    put_hex((DWORD)dw);
    put(" ");
    put_hex((DWORD)dh);
    put(" ");
    put_hex(ret);
    put(" ");
    put_hex(fnv(pixels, count));
    put("\r\n");
}

static void clear(DWORD *pixels, int count) {
    int i;
    for (i = 0; i < count; i++) {
        pixels[i] = 0x44332211u;
    }
}

static void fill(DWORD *pixels, int count, int kind) {
    int i;
    state = 0x1234u + (DWORD)kind;
    for (i = 0; i < count; i++) {
        if (kind == 0) {
            pixels[i] = next();
        } else {
            pixels[i] = (next() & 0x100u) ? 0x00f0e0d0u : 0x80102030u;
        }
    }
}

static const DWORD rops[] = { NOTSRCCOPY, SRCPAINT, SRCAND };
/* 元が 64×48 の大きさ: 縮小、拡大、ちょうど 2 倍。元の画素は 3072 で、混在でない。 */
static const int large_to[][2] = { { 32, 24 }, { 21, 17 }, { 60, 40 }, { 96, 64 }, { 64, 48 }, { 63, 47 }, { 48, 16 } };
static DWORD *bp, *wp;
static HDC bigdc, widedc;

static void large(int kind) {
    int i, ret;
    fill(bp, BIG * BIG, kind);
    for (i = 0; i < (int)(sizeof large_to / sizeof large_to[0]); i++) {
        clear(wp, WIDE * WIDE);
        ret = StretchBlt(widedc, 0, 0, large_to[i][0], large_to[i][1], bigdc, 0, 0, 64, 48, SRCCOPY);
        report("large", kind, 64, 48, large_to[i][0], large_to[i][1], wp, WIDE * WIDE, (DWORD)ret);
    }
}

void entry(void) {
    BYTE *bigbits = NULL, *widebits = NULL;
    HDC dst, src, src24;
    BYTE *dstbits = NULL, *srcbits = NULL, *bits24 = NULL;
    DWORD *dp, *sp;
    int kind, a, b, c, d, i, ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("halfstretch: start\r\n");
    dst = CreateCompatibleDC(NULL);
    src = CreateCompatibleDC(NULL);
    src24 = CreateCompatibleDC(NULL);
    SelectObject(dst, dib(OUT, OUT, 32, &dstbits));
    SelectObject(src, dib(SIDE, SIDE, 32, &srcbits));
    SelectObject(src24, dib(SIDE, SIDE, 24, &bits24));
    line("setup", dstbits != NULL && srcbits != NULL && bits24 != NULL);
    if (dstbits == NULL || srcbits == NULL || bits24 == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    sp = (DWORD *)srcbits;
    bigdc = CreateCompatibleDC(NULL);
    widedc = CreateCompatibleDC(NULL);
    SelectObject(bigdc, dib(BIG, BIG, 32, &bigbits));
    SelectObject(widedc, dib(WIDE, WIDE, 32, &widebits));
    line("large.setup", bigbits != NULL && widebits != NULL);
    if (bigbits == NULL || widebits == NULL) {
        ExitProcess(42);
    }
    bp = (DWORD *)bigbits;
    wp = (DWORD *)widebits;
    line("mode", (DWORD)SetStretchBltMode(dst, 4));
    SetStretchBltMode(widedc, 4);
    for (kind = 0; kind < 2; kind++) {
        fill(sp, SIDE * SIDE, kind);
        for (i = 0; i < SIDE * SIDE; i++) {
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3] = (BYTE)sp[i];
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3 + 1] = (BYTE)(sp[i] >> 8);
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3 + 2] = (BYTE)(sp[i] >> 16);
        }
        for (a = 0; a < SIZES; a++) {
            for (b = 0; b < SIZES; b++) {
                for (c = 0; c < SIZES; c++) {
                    for (d = 0; d < SIZES; d++) {
                        clear(dp, OUT * OUT);
                        ret = StretchBlt(dst, 1, 2, sizes[c], sizes[d], src, 0, 0, sizes[a], sizes[b], SRCCOPY);
                        report("ht", kind, sizes[a], sizes[b], sizes[c], sizes[d], dp, OUT * OUT, (DWORD)ret);
                    }
                }
            }
        }
        /* 元の矩形をずらし、上下の端を含む。24 ビットの元、StretchDIBits、他の ROP も同じ規則か見る。 */
        for (a = 0; a < SIZES; a++) {
            for (c = 0; c < SIZES; c++) {
                int sw = sizes[a], dw = sizes[c];
                int at = SIDE - sw;
                clear(dp, OUT * OUT);
                ret = StretchBlt(dst, 3, 0, dw, dw, src, at, at, sw, sw, SRCCOPY);
                report("moved", kind, sw, sw, dw, dw, dp, OUT * OUT, (DWORD)ret);
                clear(dp, OUT * OUT);
                ret = StretchBlt(dst, 0, 0, dw, sizes[(c + 2) % SIZES], src24, 0, 0, sw, sizes[(a + 3) % SIZES], SRCCOPY);
                report("from24", kind, sw, sizes[(a + 3) % SIZES], dw, sizes[(c + 2) % SIZES], dp, OUT * OUT, (DWORD)ret);
                clear(dp, OUT * OUT);
                info.header.size = sizeof(BITMAPINFOHEADER);
                info.header.width = SIDE;
                info.header.height = SIDE;
                info.header.bit_count = 32;
                ret = StretchDIBits(dst, 2, 1, dw, sizes[(c + 1) % SIZES], 1 % (SIDE - sw + 1), 0, sw, sizes[(a + 1) % SIZES], srcbits, &info, DIB_RGB_COLORS, SRCCOPY);
                report("dibits", kind, sw, sizes[(a + 1) % SIZES], dw, sizes[(c + 1) % SIZES], dp, OUT * OUT, (DWORD)ret);
                clear(dp, OUT * OUT);
                ret = StretchBlt(dst, 1, 1, dw, dw, src, 0, 0, sw, sw, SRCINVERT);
                report("invert", kind, sw, sw, dw, dw, dp, OUT * OUT, (DWORD)ret);
                for (b = 0; b < (int)(sizeof rops / sizeof rops[0]); b++) {
                    clear(dp, OUT * OUT);
                    ret = StretchBlt(dst, 0, 1, dw, sizes[(c + 3) % SIZES], src, 0, 0, sw, sizes[(a + 2) % SIZES], rops[b]);
                    report("rop", b, sw, sizes[(a + 2) % SIZES], dw, sizes[(c + 3) % SIZES], dp, OUT * OUT, (DWORD)ret);
                }
            }
        }
        large(kind);
    }
    put("halfstretch: ok\r\n");
    ExitProcess(42);
}
