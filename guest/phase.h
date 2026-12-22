/*
 * ビットマップの模様のブラシの位相を読むゲスト (patphase・patmix・patshape) の共通の道具。
 */
#ifndef SAKE_GUEST_PHASE_H
#define SAKE_GUEST_PHASE_H

#include "answer.h"
#include "paint.h"

IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);

#define WIDE 40
#define TALL 40

static BITMAPINFO256 info;

static HBITMAP section(int width, int height, WORD bits, void **at) {
    DWORD i;
    info.header.size = 40;
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; i < 256; i++) {
        *(DWORD *)&info.colors[i] = (i & 31) << 19;
    }
    return CreateDIBSection(NULL, &info, 0, at, NULL, 0);
}

#define PATINVERT 0x005A0049u
#define PATAND 0x00A000C9u

/* 上から lines 行を、バイト value で埋める。 */
static void blank(BYTE *bits, int bytes, int lines, BYTE value) {
    DWORD *at = (DWORD *)bits;
    DWORD *const end = at + WIDE * bytes * lines / 4;
    const DWORD word = value * 0x01010101u;
    GdiFlush();
    while (at < end) {
        *at++ = word;
    }
}

/* 番号 (赤の上の 5 ビット) の並ぶ模様のブラシ。down なら縦に並べる。 */
static HBRUSH ramp(int size, int down) {
    DWORD *at;
    HBITMAP bitmap = down ? section(10, size, 32, (void **)&at) : section(size, 1, 32, (void **)&at);
    HBRUSH brush;
    int i;
    for (i = 0; i < (down ? 10 * size : size); i++) {
        at[i] = (DWORD)(down ? i / 10 : i) << 19;
    }
    brush = CreatePatternBrush(bitmap);
    DeleteObject(bitmap);
    return brush;
}

#endif
