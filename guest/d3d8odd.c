/*
 * Lock した面の CopyRects、動的な描く先などの CreateTexture の答えを測る
 * Direct3D 8 のゲスト。
 */
#include "d3d8dev.h"

static void *image(DWORD side, DWORD color) {
    void *made = NULL;
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, side, side, D3DFMT_A8R8G8B8, (DWORD)&made);
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0);
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < side; x++) {
            row[x] = color + y * 0x100 + x;
        }
    }
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    return made;
}

static void peek(const char *name, void *surface, DWORD side, DWORD hr) {
    DWORD locked[2] = {0, 0};
    DWORD seen[4] = {0, 0, 0, 0};
    DWORD got = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0x10);
    if (got == 0) {
        seen[0] = *(const DWORD *)locked[1];
        seen[1] = ((const DWORD *)locked[1])[side - 1];
        seen[2] = ((const DWORD *)(locked[1] + (side - 1) * locked[0]))[0];
        seen[3] = ((const DWORD *)(locked[1] + (side - 1) * locked[0]))[side - 1];
        SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    }
    d3d_words(name, hr, seen, 4);
}

static DWORD copy(void *from, void *into) {
    return SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)from, 0, 0, (DWORD)into, 0);
}

static void held(void) {
    DWORD locked[2] = {0, 0};
    void *from = image(4, 0x11000000u);
    void *into = image(4, 0x22000000u);
    DWORD hr;

    SLOT(CALL3, from, SURFACE8_LOCK_RECT)(from, (DWORD)locked, 0, 0);
    hr = copy(from, into);
    line("source_locked", hr);
    SLOT(CALL0, from, SURFACE8_UNLOCK_RECT)(from);
    peek(" after", into, 4, hr);

    into = image(4, 0x22000000u);
    SLOT(CALL3, into, SURFACE8_LOCK_RECT)(into, (DWORD)locked, 0, 0);
    hr = copy(from, into);
    line("target_locked", hr);
    SLOT(CALL0, into, SURFACE8_UNLOCK_RECT)(into);
    peek(" after", into, 4, hr);
}

static void usages(void) {
    static const DWORD pairs[10][2] = {{0x201, 0}, {0x201, 1}, {0x201, 2}, {0x201, 3}, {0x201, 4}, {2, 0}, {2, 3}, {3, 0}, {0x202, 0}, {0x200, 3}};
    static const DWORD more[2][2] = {{1, 3}, {1, 2}};
    DWORD i;
    for (i = 0; i < 10; i++) {
        void *made = NULL;
        DWORD seen[3];
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, pairs[i][0], D3DFMT_A8R8G8B8, pairs[i][1], (DWORD)&made);
        seen[0] = pairs[i][0];
        seen[1] = pairs[i][1];
        seen[2] = made != NULL;
        d3d_words("texture", hr, seen, 3);
        if (made != NULL) {
            SLOT(CALL0, made, 2)(made);
        }
    }
    for (i = 0; i < 2; i++) {
        void *made = NULL;
        DWORD seen[3];
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, more[i][0], D3DFMT_A8R8G8B8, more[i][1], (DWORD)&made);
        seen[0] = more[i][0];
        seen[1] = more[i][1];
        seen[2] = made != NULL;
        d3d_words("texture", hr, seen, 3);
    }
}

/* テクスチャの段を Lock して写す。読み取り専用の Lock の面も。 */
static void levels(void) {
    DWORD locked[2] = {0, 0};
    void *from = image(4, 0x55000000u);
    void *into = image(4, 0x66000000u);
    void *tex = NULL;
    void *level = NULL;
    DWORD hr;
    DWORD pool;

    for (pool = 1; pool <= 2; pool++) {
        SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 4, 4, 1, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&tex);
        SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level);
        line("pool", pool);
        line("filled", copy(from, level));
        SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, 0);
        into = image(4, 0x66000000u);
        hr = copy(level, into);
        line("source_locked", hr);
        peek(" after", into, 4, hr);
        line("target_locked", copy(image(4, 0x77000000u), level));
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
        peek(" level", level, 4, 0);
    }

    into = image(4, 0x66000000u);
    SLOT(CALL3, from, SURFACE8_LOCK_RECT)(from, (DWORD)locked, 0, 0x10);
    hr = copy(from, into);
    line("readonly_locked", hr);
    SLOT(CALL0, from, SURFACE8_UNLOCK_RECT)(from);
    peek(" after", into, 4, hr);
}

/* 立方体と立体の同じ使い道。 */
static void others(void) {
    static const DWORD pairs[6][2] = {{0x201, 0}, {0x201, 2}, {1, 3}, {1, 2}, {0x200, 3}, {0x200, 1}};
    DWORD i;
    for (i = 0; i < 6; i++) {
        void *made = NULL;
        DWORD seen[3];
        DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, pairs[i][0], D3DFMT_A8R8G8B8, pairs[i][1], (DWORD)&made);
        seen[0] = pairs[i][0];
        seen[1] = pairs[i][1];
        seen[2] = made != NULL;
        d3d_words("cube", hr, seen, 3);
        made = NULL;
        hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 4, 4, 4, 1, pairs[i][0], D3DFMT_A8R8G8B8, pairs[i][1], (DWORD)&made);
        seen[2] = made != NULL;
        d3d_words("volume", hr, seen, 3);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8odd");
    held();
    usages();
    levels();
    others();
    put("d3d8odd: end\r\n");
    ExitProcess(42);
}
