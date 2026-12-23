/*
 * 模様のブラシの、横と縦の位相 (模様の大きさ・ブラシの原点・塗る矩形の左上・転送先の形式ごと)。
 *
 * 横に番号を並べた模様で塗り、塗った最初の画素の番号を書く。続く画素が番号の順に並ばなければ 0xFFFFFFFF を書く。
 */
#ifndef SAKE_GUEST_PHASESWEEP_H
#define SAKE_GUEST_PHASESWEEP_H

#include "phase.h"

IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

#define MOST 20

static DWORD phases[24];

static DWORD number(const BYTE *bits, int bytes, int x, int y) {
    const BYTE *at = bits + y * ((WIDE * bytes + 3) & ~3) + x * bytes;
    if (bytes == 4 || bytes == 3) {
        return (DWORD)at[2] >> 3;
    }
    return bytes == 2 ? ((DWORD)at[1] >> 2) & 31 : (DWORD)at[0] & 31;
}

static const int origins[] = {-100, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 37, 100, 1000};

/* 転送先 dc (bits の写しは copy の DC へ) を、大きさ size の模様で塗った位相。 */
static void sweep(const char *name, HDC dc, HDC copy, BYTE *bits, int bytes, int down, int left, int wide, DWORD rop) {
    int size;
    put(name);
    put(":\r\n");
    for (size = 1; size <= MOST; size++) {
        HBRUSH brush = ramp(size, down);
        HGDIOBJ old = SelectObject(dc, brush);
        DWORD i;
        for (i = 0; i < 24; i++) {
            DWORD first;
            int step;
            if (rop != PATCOPY) {
                blank(bits, bytes, down ? TALL : 2, rop == PATAND ? 0xFF : 0);
            }
            SetBrushOrgEx(dc, down ? 0 : origins[i], down ? origins[i] : 0, NULL);
            PatBlt(dc, down ? 0 : left, down ? left : 0, down ? 2 : wide, down ? wide : 2, rop);
            if (copy != NULL) {
                BitBlt(copy, 0, 0, WIDE, down ? TALL : 2, dc, 0, 0, SRCCOPY);
            }
            GdiFlush();
            first = number(bits, bytes, down ? 0 : left, down ? left : 0);
            phases[i] = first;
            for (step = 0; step < wide; step++) {
                if (number(bits, bytes, down ? 0 : left + step, down ? left + step : 0) != (first + (DWORD)step) % (DWORD)size) {
                    phases[i] = 0xFFFFFFFFu;
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(brush);
        words(" size", phases, 24);
    }
}

#endif
