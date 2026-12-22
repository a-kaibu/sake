/*
 * Direct3D 9 のテクスチャ座標の補間の端数 (d3d9)。隣り合うテクセルが 0 と 255 の絵を線形で標本し、混ぜる重みを
 * 色として読む。青は横、緑は縦の重みで、列 0 と行 0 の値の全体と、行や列の途中で変わる所を書く。
 */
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

void entry(void) {
    void *big, *odd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9coord: start\r\n");
    open_device(CX, CY);
    big = ramp(2048, 1024);
    odd = ramp(1280, 720);
    render_state(0x16, 1);
    sampler_state(5, 2);
    sampler_state(6, 2);
    show("trial", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.6253662109375f, 0.703857421875f);
    show("full", big, -0.5f, -0.5f, 1023.5f, 575.5f, 0, 0, 0.625f, 0.703125f);
    show("part", big, 10, 20, 810, 470, 0, 0, 1, 1);
    show("same", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.500244140625f, 0.56298828125f);
    show("sprite", big, 100, 50, 420, 290, 37.5f / 2048, 11.5f / 1024, 357.5f / 2048, 251.5f / 1024);
    show("odd", odd, 0, 0, 1024, 576, 0.5f / 1280, 0.5f / 720, 1024.5f / 1280, 576.5f / 720);
    show("odd.sprite", odd, 99.5f, 49.5f, 419.5f, 289.5f, 37.0f / 1280, 11.0f / 720, 357.0f / 1280, 251.0f / 720);
    sampler_state(5, 1);
    sampler_state(6, 1);
    show("point.trial", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.6253662109375f, 0.703857421875f);
    show("point.same", big, 0, 0, 1024, 576, 0, 0, 0.5f, 0.5625f);
    show("point.half", big, -0.5f, -0.5f, 1023.5f, 575.5f, 0, 0, 0.5f, 0.5625f);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    SLOT(CALL0, big, D3D9_RELEASE)(big);
    SLOT(CALL0, odd, D3D9_RELEASE)(odd);
    close_device();
    put("d3d9coord: end\r\n");
    ExitProcess(42);
}
