/*
 * DrawIcon の、32x32 でないアイコンの引き伸ばし方 (user32)。
 *
 * 幅と高さを替えた白黒のアイコン (AND は全て 0、XOR は斜めの模様) を 32x32 の白黒のビットマップに描き、行ごとに白い画素のビット
 * (左の画素が下の位) を書く。後ろの半分は AND にも模様を置き、下地のままの画素も書く。16 と 8 の倍数でない大きさも含む。
 */
#include "paint.h"
#include "out.h"

IMPORT BOOL WINAPI DrawIcon(HDC dc, int x, int y, HANDLE icon);
IMPORT HANDLE WINAPI CreateIcon(HANDLE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

static BYTE and_bits[1024], xor_bits[1024];

static void draw(HDC memory, int width, int height, int masked) {
    int x, y, stride = (width + 15) / 16 * 2;
    HANDLE icon;
    RECT all;
    HBRUSH brush = CreateSolidBrush(0x00808080u);
    all.left = all.top = 0;
    all.right = all.bottom = 40;
    FillRect(memory, &all, brush);
    DeleteObject(brush);
    for (x = 0; x < 1024; x++) {
        xor_bits[x] = and_bits[x] = 0;
    }
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            if (masked && (x * 3 + y * 5) % 11 < 6) {
                and_bits[y * stride + x / 8] |= (BYTE)(0x80 >> (x % 8));
            }
            if ((x * 5 + y * 3) % 7 < 3) {
                xor_bits[y * stride + x / 8] |= (BYTE)(0x80 >> (x % 8));
            }
        }
    }
    icon = CreateIcon(GetModuleHandleA(NULL), width, height, 1, 1, and_bits, xor_bits);
    line("width", (DWORD)width);
    line("height", (DWORD)height);
    line("drawn", (DWORD)DrawIcon(memory, 0, 0, icon));
    for (y = 0; y < 33; y++) {
        DWORD white = 0, black = 0, kept = 0;
        for (x = 0; x < 32; x++) {
            COLORREF color = GetPixel(memory, x, y);
            if (color == 0x00FFFFFFu) {
                white |= 1u << x;
            } else if (color == 0) {
                black |= 1u << x;
            } else if (color == 0x00808080u) {
                kept |= 1u << x;
            }
        }
        put_hex(white);
        put(" ");
        put_hex(black);
        if (masked) {
            put(" ");
            put_hex(kept);
        }
        put("\r\n");
    }
}

void entry(void) {
    static const int SIZES[][2] = {{8, 8}, {16, 16}, {24, 24}, {20, 20}, {40, 40}, {48, 48}, {64, 64}, {32, 16}, {16, 32}, {48, 24}, {1, 1}};
    HDC screen, memory;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawsize: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateCompatibleBitmap(screen, 40, 40));
    ReleaseDC(NULL, screen);
    for (i = 0; i < sizeof(SIZES) / sizeof(SIZES[0]); i++) {
        draw(memory, SIZES[i][0], SIZES[i][1], 0);
    }
    put("masked\r\n");
    for (i = 0; i < sizeof(SIZES) / sizeof(SIZES[0]); i++) {
        draw(memory, SIZES[i][0], SIZES[i][1], 1);
    }
    put("drawsize: end\r\n");
    ExitProcess(42);
}
