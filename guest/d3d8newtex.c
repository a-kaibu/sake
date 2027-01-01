/*
 * Direct3D 8 の動的な立方体と立体のテクスチャを作って Lock し、答えと進み幅を測る。
 */
#include "d3d8dev.h"

static const DWORD flags[] = {0, 0x2000, 0x1000, 0x3000, 0x2010, 0x10, 0x800, 0x2800, 0xA000, 0x9000, 0x2001};
#define FLAGS (sizeof flags / sizeof flags[0])

static void flat(DWORD usage, DWORD pool) {
    void *made = 0;
    DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 2, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    DWORD i, level;
    line("flat", hr);
    if (hr != 0) {
        return;
    }
    for (level = 0; level < 2; level++) {
        for (i = 0; i < FLAGS; i++) {
            DWORD locked[2] = {0, 0};
            hr = SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, level, (DWORD)locked, 0, flags[i]);
            d3d_words(" lock", hr, locked, 1);
            if (hr == 0) {
                SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, level);
            }
        }
    }
    SLOT(CALL0, made, 2)(made);
}

static void cube(DWORD usage, DWORD pool) {
    void *made = 0;
    DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 2, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    DWORD i, at;
    line("cube", hr);
    if (hr != 0) {
        return;
    }
    for (at = 0; at < 4; at++) {
        for (i = 0; i < FLAGS; i++) {
            DWORD locked[2] = {0, 0};
            hr = SLOT(CALL5, made, CUBETEXTURE8_LOCK_RECT)(made, at / 2, at % 2, (DWORD)locked, 0, flags[i]);
            d3d_words(" lock", hr, locked, 1);
            if (hr == 0) {
                SLOT(CALL2, made, CUBETEXTURE8_UNLOCK_RECT)(made, at / 2, at % 2);
            }
        }
    }
    SLOT(CALL0, made, 2)(made);
}

static void volume(DWORD usage, DWORD pool) {
    void *made = 0;
    DWORD hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 4, 2, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    DWORD i, level;
    line("volume", hr);
    if (hr != 0) {
        return;
    }
    for (level = 0; level < 2; level++) {
        for (i = 0; i < FLAGS; i++) {
            DWORD locked[3] = {0, 0, 0};
            hr = SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, level, (DWORD)locked, 0, flags[i]);
            d3d_words(" lock", hr, locked, 2);
            if (hr == 0) {
                SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, level);
            }
        }
    }
    SLOT(CALL0, made, 2)(made);
}

/* D3DLOCK_DISCARD と他の一つのビットの組と、段の面からの Lock。 */
static void bits_with_discard(DWORD pool) {
    void *made = 0;
    void *box = 0;
    void *faces = 0;
    DWORD i;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 2, 0x200, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 4, 2, 0x200, D3DFMT_A8R8G8B8, pool, (DWORD)&box);
    SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 2, 0x200, D3DFMT_A8R8G8B8, pool, (DWORD)&faces);
    for (i = 0; i < 32; i++) {
        DWORD locked[3] = {0, 0, 0};
        DWORD hr = SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, 0, (DWORD)locked, 0, 0x2000u | (1u << i));
        d3d_words("bit.flat", hr, &i, 1);
        if (hr == 0) {
            SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, 0);
        }
        hr = SLOT(CALL4, box, VOLUMETEXTURE8_LOCK_BOX)(box, 0, (DWORD)locked, 0, 0x2000u | (1u << i));
        d3d_words("bit.volume", hr, &i, 1);
        if (hr == 0) {
            SLOT(CALL1, box, VOLUMETEXTURE8_UNLOCK_BOX)(box, 0);
        }
    }
    for (i = 0; i < 2; i++) {
        void *surface = 0;
        DWORD locked[2] = {0, 0};
        DWORD k;
        SLOT(CALL2, made, TEXTURE8_GET_SURFACE_LEVEL)(made, i, (DWORD)&surface);
        for (k = 0; k < FLAGS; k++) {
            DWORD hr = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, flags[k]);
            d3d_words("level", hr, &k, 1);
            if (hr == 0) {
                SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
            }
        }
        SLOT(CALL0, surface, 2)(surface);
        SLOT(CALL3, faces, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(faces, 0, i, (DWORD)&surface);
        for (k = 0; k < FLAGS; k++) {
            DWORD hr = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, flags[k]);
            d3d_words("face", hr, &k, 1);
            if (hr == 0) {
                SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
            }
        }
        SLOT(CALL0, surface, 2)(surface);
    }
    SLOT(CALL0, made, 2)(made);
    SLOT(CALL0, box, 2)(box);
    SLOT(CALL0, faces, 2)(faces);
}

void entry(void) {
    static const DWORD kinds[][2] = {{0x200, 0}, {0x200, 2}, {0, 0}, {0, 1}, {0, 2}};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8newtex");
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        line("kind", kinds[i][0] * 16 + kinds[i][1]);
        flat(kinds[i][0], kinds[i][1]);
        cube(kinds[i][0], kinds[i][1]);
        volume(kinds[i][0], kinds[i][1]);
    }
    bits_with_discard(0);
    bits_with_discard(2);
    put("d3d8newtex: end\r\n");
    ExitProcess(42);
}
