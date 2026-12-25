/*
 * GDI+ が画素を持つ絵 (GdipCreateBitmapFromScan0 の画素が NULL) の、作れる幅と高さの限りを測るゲスト。
 */
#include "gdiplus.h"
#include "gdipbmp.h"

void entry(void) {
    static const int BIG[14][2] = {{2147483647, 1}, {1, 2147483647}, {65536, 65536}, {0x20000000, 1}, {0x1fffffff, 1}, {0x40000000, 1}, {32768, 16384}, {46341, 46341}, {0x3fffffff, 2}, {0x7ffffff, 1}, {0x1ffffff, 1}, {0x2000000, 1}, {1, 0x1ffffff}, {1, 0x2000000}};
    static const DWORD KINDS[4] = {0x00030101, 0x00030803, ARGB, 0x0034400d};
    DWORD token, i, j;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbig: start\r\n");
    token = gp_start();
    for (i = 0; i < 14; i++) {
        for (j = 0; j < 4; j++) {
            image = (GPOBJ)UNSET;
            say("big ");
            say_hex((DWORD)BIG[i][0]);
            say(" ");
            say_hex((DWORD)BIG[i][1]);
            say(" ");
            say_hex(KINDS[j]);
            say("=");
            say_status(GdipCreateBitmapFromScan0(BIG[i][0], BIG[i][1], 0, KINDS[j], NULL, &image));
            say(image == NULL ? " null" : (image == (GPOBJ)UNSET ? " unset" : " made"));
            end_line();
            if (image != NULL && image != (GPOBJ)UNSET) {
                GdipDisposeImage(image);
            }
        }
    }
    GdiplusShutdown(token);
    say("gdipbig: end\r\n");
    gp_flush();
    ExitProcess(42);
}
