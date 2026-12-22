/*
 * システムメモリの小さな面を作り、画素のバイト列を書き読みする、旗の検査 (ddflags.c・ddmix.c) の共通の部品。
 */
#ifndef SAKE_GUEST_DDBITS_H
#define SAKE_GUEST_DDBITS_H

#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_V7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *CALL2)(void *self, void *a);
typedef HRESULT(WINAPI *CALL3)(void *self, DWORD a, void *b);
typedef HRESULT(WINAPI *CALL4)(void *self, void *a, void **b, void *c);
typedef HRESULT(WINAPI *LOCK)(void *self, void *rect, void *desc, DWORD flags, HANDLE event);
typedef HRESULT(WINAPI *BLT)(void *self, void *to, void *source, void *from, DWORD flags, void *fx);
typedef HRESULT(WINAPI *FAST)(void *self, DWORD x, DWORD y, void *source, void *from, DWORD flags);
typedef HRESULT(WINAPI *ENTRIES)(void *self, DWORD flags, DWORD first, DWORD count, void *entries);
typedef HRESULT(WINAPI *MAKEPAL)(void *self, DWORD flags, void *entries, void **made, void *outer);
typedef HRESULT(WINAPI *LEVEL)(void *self, HWND hwnd, DWORD flags);
#define SLOT(object, at) ((*(void ***)(object))[at])

#define WIDTH 4
#define HEIGHT 2

static DWORD desc[31];
static DWORD fx[25];

static void clear(DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        words[i] = 0;
    }
    words[0] = count * 4;
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static inline void *surface(void *dd, DWORD bits) {
    void *made = NULL;
    clear(desc, 31);
    desc[1] = 0x1007;
    desc[2] = HEIGHT;
    desc[3] = WIDTH;
    desc[18] = 32;
    desc[19] = bits == 8 ? 0x60 : 0x40;
    desc[21] = bits;
    if (bits == 32) {
        desc[22] = 0xff0000;
        desc[23] = 0xff00;
        desc[24] = 0xff;
    } else if (bits == 16) {
        desc[22] = 0xf800;
        desc[23] = 0x7e0;
        desc[24] = 0x1f;
    }
    desc[26] = 0x840;
    if (((CALL4)SLOT(dd, 6))(dd, desc, &made, NULL) != 0) {
        put("surface failed\r\n");
        ExitProcess(1);
    }
    return made;
}

/* 面の全てのバイトを書くか読む。行の余りは触らない。 */
static void bytes(void *made, DWORD bits, DWORD seed, int show) {
    BYTE *row;
    DWORD x;
    DWORD y;
    clear(desc, 31);
    if (((LOCK)SLOT(made, 25))(made, NULL, desc, 1, NULL) != 0) {
        put(" lock failed");
        return;
    }
    for (y = 0; y < HEIGHT; y++) {
        row = (BYTE *)desc[9] + y * desc[4];
        if (show) {
            put(" ");
        }
        for (x = 0; x < WIDTH * bits / 8; x++) {
            if (show) {
                static const char DIGITS[] = "0123456789abcdef";
                char text[3];
                text[0] = DIGITS[row[x] >> 4];
                text[1] = DIGITS[row[x] & 15];
                text[2] = 0;
                put(text);
            } else {
                row[x] = (BYTE)(seed + x * 13 + y * 57);
            }
        }
    }
    ((CALL2)SLOT(made, 32))(made, NULL);
}

#endif
