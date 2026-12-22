/*
 * 転送元のビットマップの外を含む BitBlt (gdi32)。体験版 4025 は 800x600 の絵の DC から 806x606 を写す。
 *
 * 6x4 の 32 ビットの転送元から、0x00AAAAAA で埋めた 10x7 の転送先へ、右下・左上・四方・全てが外になる矩形を写し、答えと最後のエラー
 * (前に 1234 にする) と転送先の画素を書く。転送元の画素は 0x00YX0000 + 0x1111 (Y は 1 からの行、X は 1 からの列)。
 */
#include "out.h"
#include "gdi.h"

#define SOURCE_WIDTH 6
#define SOURCE_HEIGHT 4
#define WIDTH 10
#define HEIGHT 7

#define MARK 1234u

static DWORD *made(HDC *dc, int width, int height, int bottom_up) {
    BITMAPINFOHEADER header;
    LPVOID bits;
    header.size = sizeof header;
    header.width = width;
    header.height = bottom_up ? height : -height;
    header.planes = 1;
    header.bit_count = 32;
    header.compression = BI_RGB;
    header.size_image = 0;
    header.x_per_meter = 0;
    header.y_per_meter = 0;
    header.clr_used = 0;
    header.clr_important = 0;
    *dc = CreateCompatibleDC(NULL);
    SelectObject(*dc, CreateDIBSection(*dc, &header, DIB_RGB_COLORS, &bits, NULL, 0));
    return (DWORD *)bits;
}

static HDC source;
static HDC target;
static DWORD *target_bits;

static void blit(const char *name, int x, int y, int cx, int cy, int sx, int sy, DWORD rop) {
    BOOL result;
    DWORD error;
    int i;
    GdiFlush();
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        target_bits[i] = 0x00AAAAAAu;
    }
    SetLastError(MARK);
    result = BitBlt(target, x, y, cx, cy, source, sx, sy, rop);
    error = GetLastError();
    GdiFlush();
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        put(i % WIDTH == 0 ? "  " : ",");
        put_hex(target_bits[i]);
        if (i % WIDTH == WIDTH - 1) {
            put("\r\n");
        }
    }
}

void entry(void) {
    DWORD *bits;
    int i;
    int round;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bltedge: start\r\n");
    target_bits = made(&target, WIDTH, HEIGHT, 0);
    for (round = 0; round < 2; round++) {
        bits = made(&source, SOURCE_WIDTH, SOURCE_HEIGHT, round);
        for (i = 0; i < SOURCE_WIDTH * SOURCE_HEIGHT; i++) {
            bits[i] = (DWORD)((i / SOURCE_WIDTH + 1) << 20 | (i % SOURCE_WIDTH + 1) << 16) + 0x1111u;
        }
        put(round == 0 ? "top down\r\n" : "bottom up\r\n");
        blit("over", 0, 0, 8, 6, 0, 0, SRCCOPY);
        blit("before", 1, 1, 8, 6, -1, -2, SRCCOPY);
        blit("around", 0, 0, 10, 7, -2, -1, SRCCOPY);
        blit("outside", 1, 1, 4, 4, 6, 0, SRCCOPY);
        blit("above", 1, 1, 4, 4, 0, -4, SRCCOPY);
        blit("invert", 0, 0, 8, 6, 0, 0, SRCINVERT);
        blit("clipped", 6, 5, 8, 6, 0, 0, SRCCOPY);
    }
    put("bltedge: end\r\n");
    ExitProcess(42);
}
