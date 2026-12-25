/*
 * StretchBlt と StretchDIBits の HALFTONE の伸縮: 大きさの組と中身の種類ごとに、転送先の画素のハッシュを出す。
 * 中身は乱数の色と、二色の乱数 (2×2 の市松のならしが働く)。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI StretchDIBits(HDC dc, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy, const void *bits, const void *info, UINT usage, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

#define SIDE 16
#define OUT 20

static BITMAPINFO256 info;
static const int sizes[] = { 1, 2, 3, 4, 5, 7, 8, 11, 16 };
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

static void report(const char *name, int kind, int sw, int sh, int dw, int dh, const DWORD *pixels, DWORD ret) {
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
    put_hex(fnv(pixels, OUT * OUT));
    put("\r\n");
}

static void clear(DWORD *pixels) {
    int i;
    for (i = 0; i < OUT * OUT; i++) {
        pixels[i] = 0x44332211u;
    }
}

static void fill(DWORD *pixels, int kind) {
    int i;
    state = 0x1234u + (DWORD)kind;
    for (i = 0; i < SIDE * SIDE; i++) {
        if (kind == 0) {
            pixels[i] = next();
        } else {
            pixels[i] = (next() & 0x100u) ? 0x00f0e0d0u : 0x80102030u;
        }
    }
}

void entry(void) {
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
    line("mode", (DWORD)SetStretchBltMode(dst, 4));
    for (kind = 0; kind < 2; kind++) {
        fill(sp, kind);
        for (i = 0; i < SIDE * SIDE; i++) {
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3] = (BYTE)sp[i];
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3 + 1] = (BYTE)(sp[i] >> 8);
            bits24[(i / SIDE) * ((SIDE * 3 + 3) & ~3) + (i % SIDE) * 3 + 2] = (BYTE)(sp[i] >> 16);
        }
        for (a = 0; a < SIZES; a++) {
            for (b = 0; b < SIZES; b++) {
                for (c = 0; c < SIZES; c++) {
                    for (d = 0; d < SIZES; d++) {
                        clear(dp);
                        ret = StretchBlt(dst, 1, 2, sizes[c], sizes[d], src, 0, 0, sizes[a], sizes[b], SRCCOPY);
                        report("ht", kind, sizes[a], sizes[b], sizes[c], sizes[d], dp, (DWORD)ret);
                    }
                }
            }
        }
        /* 元の矩形をずらし、上下の端を含む。24 ビットの元、StretchDIBits、他の ROP も同じ規則か見る。 */
        for (a = 0; a < SIZES; a++) {
            for (c = 0; c < SIZES; c++) {
                int sw = sizes[a], dw = sizes[c];
                int at = SIDE - sw;
                clear(dp);
                ret = StretchBlt(dst, 3, 0, dw, dw, src, at, at, sw, sw, SRCCOPY);
                report("moved", kind, sw, sw, dw, dw, dp, (DWORD)ret);
                clear(dp);
                ret = StretchBlt(dst, 0, 0, dw, sizes[(c + 2) % SIZES], src24, 0, 0, sw, sizes[(a + 3) % SIZES], SRCCOPY);
                report("from24", kind, sw, sizes[(a + 3) % SIZES], dw, sizes[(c + 2) % SIZES], dp, (DWORD)ret);
                clear(dp);
                info.header.size = sizeof(BITMAPINFOHEADER);
                info.header.width = SIDE;
                info.header.height = SIDE;
                info.header.bit_count = 32;
                ret = StretchDIBits(dst, 2, 1, dw, sizes[(c + 1) % SIZES], 1 % (SIDE - sw + 1), 0, sw, sizes[(a + 1) % SIZES], srcbits, &info, DIB_RGB_COLORS, SRCCOPY);
                report("dibits", kind, sw, sizes[(a + 1) % SIZES], dw, sizes[(c + 1) % SIZES], dp, (DWORD)ret);
                clear(dp);
                ret = StretchBlt(dst, 1, 1, dw, dw, src, 0, 0, sw, sw, SRCINVERT);
                report("invert", kind, sw, sw, dw, dw, dp, (DWORD)ret);
            }
        }
    }
    put("halfstretch: ok\r\n");
    ExitProcess(42);
}
