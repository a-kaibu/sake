/*
 * 模様のブラシを写した (PATCOPY) ときの位相。
 */
#include "phasesweep.h"

IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);

void entry(void) {
    BYTE *bits32;
    BYTE *bits24;
    BYTE *bits16;
    BYTE *bits8;
    HDC dc32 = CreateCompatibleDC(NULL);
    HDC dc24 = CreateCompatibleDC(NULL);
    HDC dc16 = CreateCompatibleDC(NULL);
    HDC dc8 = CreateCompatibleDC(NULL);
    HDC device = CreateCompatibleDC(NULL);
    HDC screen = GetDC(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SelectObject(dc32, section(WIDE, TALL, 32, (void **)&bits32));
    SelectObject(dc24, section(WIDE, TALL, 24, (void **)&bits24));
    SelectObject(dc16, section(WIDE, TALL, 16, (void **)&bits16));
    SelectObject(dc8, section(WIDE, TALL, 8, (void **)&bits8));
    SelectObject(device, CreateCompatibleBitmap(screen, WIDE, TALL));
    ReleaseDC(NULL, screen);
    sweep("dib32.left1", dc32, NULL, bits32, 4, 0, 1, 30, PATCOPY);
    sweep("dib32.left0", dc32, NULL, bits32, 4, 0, 0, 30, PATCOPY);
    sweep("dib32.left5", dc32, NULL, bits32, 4, 0, 5, 30, PATCOPY);
    sweep("dib32.short", dc32, NULL, bits32, 4, 0, 1, 7, PATCOPY);
    sweep("dib24.left1", dc24, NULL, bits24, 3, 0, 1, 30, PATCOPY);
    sweep("dib16.left1", dc16, NULL, bits16, 2, 0, 1, 30, PATCOPY);
    sweep("dib8.left1", dc8, NULL, bits8, 1, 0, 1, 30, PATCOPY);
    sweep("device.left1", device, dc32, bits32, 4, 0, 1, 30, PATCOPY);
    sweep("dib32.down", dc32, NULL, bits32, 4, 1, 1, 30, PATCOPY);
    sweep("dib24.down", dc24, NULL, bits24, 3, 1, 1, 30, PATCOPY);
    ExitProcess(42);
}
