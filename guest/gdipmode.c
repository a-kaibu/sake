/* 合成モードの読み戻しと、不透明な青に半透明の赤を塗った結果を比べる。 */
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ graphics, int mode);
IMPORT DWORD WINAPI GdipGetCompositingMode(GPOBJ graphics, int *mode);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ graphics, DWORD color);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ graphics, GPOBJ brush, int x, int y, int width, int height);

static void paint(GPOBJ image, GPOBJ graphics, GPOBJ brush, int mode) {
    int got = -9;
    DWORD pixel = UNSET;
    DWORD set = GdipSetCompositingMode(graphics, mode);
    DWORD get = GdipGetCompositingMode(graphics, &got);
    DWORD clear = GdipGraphicsClear(graphics, 0xff0000ff);
    DWORD fill = GdipFillRectangleI(graphics, brush, 0, 0, 2, 2);
    DWORD read = GdipBitmapGetPixel(image, 1, 1, &pixel);
    say("mode=");
    say_hex((DWORD)mode);
    say(" set=");
    say_dec(set);
    say(" get=");
    say_dec(get);
    say(" value=");
    say_hex((DWORD)got);
    say(" clear=");
    say_dec(clear);
    say(" fill=");
    say_dec(fill);
    say(" read=");
    say_dec(read);
    say(" pixel=");
    say_hex(pixel);
    end_line();
}

void entry(void) {
    static const int modes[] = {0, 1, 2, -1, 3, 0x7fffffff, -0x7fffffff - 1, 0};
    GPOBJ graphics = NULL, brush = NULL, image;
    DWORD token, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipmode: start");
    end_line();
    token = gp_start();
    image = new_bitmap(8, 8, ARGB);
    if (!image || GdipGetImageGraphicsContext(image, &graphics) || GdipCreateSolidFill(0x80ff0000, &brush)) {
        gp_flush();
        ExitProcess(1);
    }
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        paint(image, graphics, brush, modes[i]);
    }
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);
    GdipDeleteBrush(brush);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
