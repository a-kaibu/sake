/* ColorRGBToHLS・ColorHLSToRGB・ColorAdjustLuma の格子。 */
#include "out.h"

typedef unsigned short WORD;

IMPORT void WINAPI ColorRGBToHLS(DWORD color, WORD *hue, WORD *luminance, WORD *saturation);
IMPORT DWORD WINAPI ColorHLSToRGB(WORD hue, WORD luminance, WORD saturation);
IMPORT DWORD WINAPI ColorAdjustLuma(DWORD color, int amount, BOOL scaled);

static void from_rgb(DWORD color) {
    WORD h = 0, l = 0, s = 0;
    ColorRGBToHLS(color, &h, &l, &s);
    put_hex(color);
    put(" ");
    put_hex(((DWORD)h << 16) | ((DWORD)l << 8) | s);
    put("\r\n");
}

void entry(void) {
    static const unsigned char channels[] = {0, 1, 51, 127, 128, 200, 254, 255};
    static const WORD hues[] = {0, 1, 39, 40, 80, 119, 120, 160, 200, 239, 240, 241, 480, 65535};
    static const WORD levels[] = {0, 1, 60, 119, 120, 121, 200, 239, 240};
    static const int amounts[] = {-2000, -1000, -500, -333, -1, 0, 1, 333, 500, 1000, 2000};
    static const DWORD colors[] = {0, 0xffffff, 0x808080, 0x0000ff, 0x00ff00, 0xff0000, 0x123456, 0xd77800, 0xf0f0f0, 0xff123456};
    DWORD r, g, b, i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (r = 0; r < 8; r++) {
        for (g = 0; g < 8; g++) {
            for (b = 0; b < 8; b++) {
                from_rgb(channels[r] | ((DWORD)channels[g] << 8) | ((DWORD)channels[b] << 16));
            }
        }
    }
    from_rgb(0xff0000ffu);
    for (i = 0; i < sizeof(hues) / sizeof(hues[0]); i++) {
        for (j = 0; j < sizeof(levels) / sizeof(levels[0]); j++) {
            for (k = 0; k < sizeof(levels) / sizeof(levels[0]); k++) {
                line("h", ColorHLSToRGB(hues[i], levels[j], levels[k]));
            }
        }
    }
    for (i = 0; i < sizeof(colors) / sizeof(colors[0]); i++) {
        for (j = 0; j < sizeof(amounts) / sizeof(amounts[0]); j++) {
            line("s", ColorAdjustLuma(colors[i], amounts[j], 1));
            line("a", ColorAdjustLuma(colors[i], amounts[j], 0));
        }
    }
    ExitProcess(42);
}
