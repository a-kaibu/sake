/*
 * 模様のブラシを転送先と混ぜた (PATAND と PATINVERT) ときの位相。
 */
#include "phasesweep.h"

void entry(void) {
    BYTE *bits32;
    BYTE *bits24;
    BYTE *bits16;
    BYTE *bits8;
    HDC dc32 = CreateCompatibleDC(NULL);
    HDC dc24 = CreateCompatibleDC(NULL);
    HDC dc16 = CreateCompatibleDC(NULL);
    HDC dc8 = CreateCompatibleDC(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SelectObject(dc32, section(WIDE, TALL, 32, (void **)&bits32));
    SelectObject(dc24, section(WIDE, TALL, 24, (void **)&bits24));
    SelectObject(dc16, section(WIDE, TALL, 16, (void **)&bits16));
    SelectObject(dc8, section(WIDE, TALL, 8, (void **)&bits8));
    sweep("and32", dc32, NULL, bits32, 4, 0, 1, 30, PATAND);
    sweep("and24", dc24, NULL, bits24, 3, 0, 1, 30, PATAND);
    sweep("and16", dc16, NULL, bits16, 2, 0, 1, 30, PATAND);
    sweep("and8", dc8, NULL, bits8, 1, 0, 1, 30, PATAND);
    sweep("and24.down", dc24, NULL, bits24, 3, 1, 1, 30, PATAND);
    sweep("invert24", dc24, NULL, bits24, 3, 0, 1, 30, PATINVERT);
    sweep("invert16", dc16, NULL, bits16, 2, 0, 1, 30, PATINVERT);
    sweep("invert8", dc8, NULL, bits8, 1, 0, 1, 30, PATINVERT);
    ExitProcess(42);
}
