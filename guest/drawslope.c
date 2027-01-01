/*
 * DrawEdge の対角線の縁の、縦横の比が整数でない大きな長方形。32x32 の 32 ビットの DIB の 1,1 を左上にして描き、画素を色の文字で
 * 一行ずつ書く。文字は guest/drawedge.h と同じ。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

IMPORT BOOL WINAPI DrawEdge(HDC dc, RECT *rect, UINT edge, UINT flags);
IMPORT DWORD WINAPI GetSysColor(int index);

#define SIDE 32
#define BF_DIAGONAL 0x0010u
#define BF_MIDDLE 0x0800u
#define BF_ADJUST 0x2000u

void entry(void) {
    static const int SIZES[][2] = {
        {12, 4}, {4, 12}, {13, 5}, {5, 13}, {20, 7}, {7, 20}, {11, 3}, {3, 11}, {17, 16}, {16, 17},
        {22, 9}, {9, 22}, {14, 10}, {10, 14}, {21, 4}, {4, 21}, {8, 8}, {2, 9}, {9, 2}, {30, 11}, {11, 30},
    };
    static const int INDICES[] = {5, 6, 15, 16, 20, 21, 22};
    static const char LETTERS[] = "wfbshdl";
    static BITMAPINFO256 info;
    static DWORD colors[7];
    DWORD *bits;
    HDC dc;
    int size, sides, i, x, y;
    char line[SIDE + 1];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(info.header);
    info.header.width = SIDE;
    info.header.height = -SIDE;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(dc, &info, 0, (LPVOID *)&bits, NULL, 0));
    for (i = 0; i < 7; i++) {
        DWORD color = GetSysColor(INDICES[i]);
        /* DIB の画素は 0x00RRGGBB。 */
        colors[i] = (color & 0xFF00u) | ((color & 0xFFu) << 16) | ((color >> 16) & 0xFFu);
    }
    for (size = 0; size < 21; size++) {
        for (sides = 0; sides < 16; sides++) {
            RECT rect = {1, 1, 1 + SIZES[size][0], 1 + SIZES[size][1]};
            BOOL got;
            for (i = 0; i < SIDE * SIDE; i++) {
                bits[i] = 0x00FF00FFu;
            }
            got = DrawEdge(dc, &rect, 5, BF_DIAGONAL | BF_MIDDLE | BF_ADJUST | sides);
            put_value("w", (DWORD)SIZES[size][0]);
            put_value(" h", (DWORD)SIZES[size][1]);
            put_value(" s", (DWORD)sides);
            put_value(" r", (DWORD)got);
            put_rect("", &rect);
            put("\r\n");
            for (y = 0; y < SIZES[size][1] + 2; y++) {
                for (x = 0; x < SIDE; x++) {
                    char found = '.';
                    for (i = 6; i >= 0; i--) {
                        if (colors[i] == (bits[y * SIDE + x] & 0xFFFFFFu)) {
                            found = LETTERS[i];
                        }
                    }
                    line[x] = found;
                }
                line[SIDE] = 0;
                put(line);
                put("\r\n");
            }
        }
    }
    ExitProcess(42);
}
