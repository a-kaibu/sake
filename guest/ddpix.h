/*
 * 面の画素を読み書きして転送を測る検査 (ddscale.c・ddkeyed.c・ddacross.c・ddblocks.c・ddwithin.c・ddprimary.c) の共通の部品。
 */
#ifndef SAKE_GUEST_DDPIX_H
#define SAKE_GUEST_DDPIX_H

#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

#define BLT_WAIT 0x1000000u

struct form {
    const char *name;
    DWORD format[7];
};

#define IS_RGB565 {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}}
#define IS_RGB555 {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}}
#define IS_A1RGB5 {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}}
#define IS_RGB32 {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}}
#define IS_ARGB32 {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}}
#define IS_A4RGB4 {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}}
#define IS_PAL8 {"pal8", {0x60, 0, 8, 0, 0, 0, 0}}

/* 最後に開いた面の記述。`got[4]` は行の幅。 */
static DWORD got[31];

static HRESULT try_open(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    return ((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL);
}

/* 開けなければ、面が失われている。後の測定は表示装置に触れるので、ここで終える。 */
static inline BYTE *open_pixels(void *surface) {
    if (try_open(surface) != 0) {
        put(" unlocked\r\n");
        ExitProcess(1);
    }
    return (BYTE *)got[9];
}

__attribute__((unused)) static DWORD close_pixels(void *surface) {
    return (DWORD)((CALL2)SLOT(surface, 32))(surface, NULL);
}

/* 大きさと形式を決めた面。作れなければ NULL。 */
__attribute__((unused)) static void *made(const struct form *form, DWORD caps, DWORD width, DWORD height) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *surface;
    DWORD i;
    wanted.width = width;
    wanted.height = height;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    return make(0, &wanted, &surface) != 0 ? NULL : surface;
}

static inline void store(BYTE *at, DWORD bytes, DWORD value) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        at[i] = (BYTE)(value >> (8 * i));
    }
}

static inline DWORD load(const BYTE *at, DWORD bytes) {
    DWORD value = 0;
    DWORD i;
    for (i = 0; i < bytes; i++) {
        value |= (DWORD)at[i] << (8 * i);
    }
    return value;
}

/* 二桁の 16 進。 */
static inline void digits(DWORD value) {
    char text[3] = {0, 0, 0};
    text[0] = "0123456789abcdef"[value >> 4 & 15];
    text[1] = "0123456789abcdef"[value & 15];
    put(text);
}

#endif
