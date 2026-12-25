/* 隣り合うテクセルが 0 と 255 の絵を標本し、混ぜる重みを色として読む Direct3D 9 のゲストの共通部。青は横、緑は縦の重みで、列 0 と行 0 の
 * 値の全体と、行や列の途中で変わる所を書く。 */
#ifndef SAKE_GUEST_D3D9COORD_H
#define SAKE_GUEST_D3D9COORD_H

#include "d3d9target.h"

#define CX 1024u
#define CY 576u

static void byte_hex(DWORD v) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[v >> 4 & 15];
    text[1] = digits[v & 15];
    text[2] = 0;
    put(text);
}

static void *ramp(DWORD w, DWORD h) {
    void *from = texture_of(w, h, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *to = texture_of(w, h, 0, D3DFMT_X8R8G8B8, DEFAULT);
    DWORD pitch, x, y;
    BYTE *bits = lock_level(from, 0, &pitch);
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = 0xFF000000u | (y & 1 ? 0xFF00u : 0u) | (x & 1 ? 0xFFu : 0u);
        }
    }
    unlock_level(from);
    SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to);
    SLOT(CALL0, from, D3D9_RELEASE)(from);
    return to;
}

static void show(const char *name, void *texture, float x0, float y0, float x1, float y1, float u0, float v0, float u1, float v1) {
    const float place[4] = {x0, y0, x1, y1};
    const float tex[4] = {u0, v0, u1, v1};
    DWORD pitch, x, y, changes, before, start;
    const BYTE *bits;
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    clear_target(0xFF010101u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    draw_quad(place, tex, 0xFFFFFFFFu);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    bits = read_target(&pitch);
    put(name);
    put(".u=");
    for (x = 0; x < CX; x++) {
        byte_hex(word_at(bits, pitch, x, 240) & 0xFF);
    }
    put("\r\n");
    put(name);
    put(".v=");
    for (y = 0; y < CY; y++) {
        byte_hex(word_at(bits, pitch, 400, y) >> 8 & 0xFF);
    }
    put("\r\n");
    changes = 0;
    for (y = 0; y < CY && changes < 300; y++) {
        before = word_at(bits, pitch, 400, y) & 0xFF00u;
        start = CX;
        for (x = 0; x < CX; x++) {
            BOOL off = (word_at(bits, pitch, x, y) & 0xFF00u) != before;
            if (off && start == CX) {
                start = x;
            }
            if (start != CX && (!off || x + 1 == CX)) {
                put(name);
                put(".row ");
                put_hex(y << 16 | start);
                put(" ");
                put_hex(x << 16 | (word_at(bits, pitch, start, y) >> 8 & 0xFF));
                put("\r\n");
                start = CX;
                changes++;
            }
        }
    }
    changes = 0;
    for (x = 0; x < CX && changes < 300; x++) {
        before = word_at(bits, pitch, x, 240) & 0xFFu;
        start = CY;
        for (y = 0; y < CY; y++) {
            BOOL off = (word_at(bits, pitch, x, y) & 0xFFu) != before;
            if (off && start == CY) {
                start = y;
            }
            if (start != CY && (!off || y + 1 == CY)) {
                put(name);
                put(".column ");
                put_hex(x << 16 | start);
                put(" ");
                put_hex(y << 16 | (word_at(bits, pitch, x, start) & 0xFF));
                put("\r\n");
                start = CY;
                changes++;
            }
        }
    }
    close_target();
}

#endif
