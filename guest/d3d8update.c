/*
 * 元の段が少ない立方体と立体のテクスチャと、Lock している段のあるテクスチャの UpdateTexture の答えと写った画素を測る Direct3D 8 のゲスト。大きさはいつも同じにする。
 */
#include "d3d8dev.h"

#define RED 0xFFFF0000u
#define BLUE 0xFF0000FFu
#define DEFAULT_POOL 0u
#define SYSTEM_POOL 2u
#define DYNAMIC 0x200u
#define FORM 0x104u

static void *flat(DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = NULL;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, levels, usage, format, pool, (DWORD)&made);
    return made;
}

static void *cube(DWORD levels, DWORD pool) {
    void *made = NULL;
    SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, levels, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

static void *volume(DWORD levels, DWORD pool) {
    void *made = NULL;
    SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 8, levels, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

static void words(DWORD *row, DWORD count, DWORD color) {
    DWORD i;
    for (i = 0; i < count; i++) {
        row[i] = color;
    }
}

static void paint_flat(void *tex, DWORD levels, DWORD color) {
    DWORD level, y;
    for (level = 0; level < levels; level++) {
        DWORD locked[2] = {0, 0};
        SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, level, (DWORD)locked, 0, 0);
        for (y = 0; y < 8u >> level; y++) {
            words((DWORD *)(locked[1] + y * locked[0]), 8u >> level, color + level);
        }
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, level);
    }
}

static void paint_cube(void *tex, DWORD levels, DWORD color) {
    DWORD face, level, y;
    for (face = 0; face < 6; face++) {
        for (level = 0; level < levels; level++) {
            DWORD locked[2] = {0, 0};
            SLOT(CALL5, tex, CUBETEXTURE8_LOCK_RECT)(tex, face, level, (DWORD)locked, 0, 0);
            for (y = 0; y < 8u >> level; y++) {
                words((DWORD *)(locked[1] + y * locked[0]), 8u >> level, color + level);
            }
            SLOT(CALL2, tex, CUBETEXTURE8_UNLOCK_RECT)(tex, face, level);
        }
    }
}

static void paint_volume(void *tex, DWORD levels, DWORD color) {
    DWORD level, y, z;
    for (level = 0; level < levels; level++) {
        DWORD locked[3] = {0, 0, 0};
        SLOT(CALL4, tex, VOLUMETEXTURE8_LOCK_BOX)(tex, level, (DWORD)locked, 0, 0);
        for (z = 0; z < 8u >> level; z++) {
            for (y = 0; y < 8u >> level; y++) {
                words((DWORD *)(locked[2] + z * locked[1] + y * locked[0]), 8u >> level, color + level);
            }
        }
        SLOT(CALL1, tex, VOLUMETEXTURE8_UNLOCK_BOX)(tex, level);
    }
}

/* 面を同じ大きさの面へ写して、左上の画素を書く。 */
static void peek(const char *name, void *surface, DWORD side) {
    void *into = NULL;
    DWORD locked[2] = {0, 0};
    DWORD seen = 0;
    DWORD hr;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, side, side, D3DFMT_A8R8G8B8, (DWORD)&into);
    hr = SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)surface, 0, 0, (DWORD)into, 0);
    if (SLOT(CALL3, into, SURFACE8_LOCK_RECT)(into, (DWORD)locked, 0, 0x10) == 0) {
        seen = *(const DWORD *)locked[1];
        SLOT(CALL0, into, SURFACE8_UNLOCK_RECT)(into);
    }
    d3d_words(name, hr, &seen, 1);
    SLOT(CALL0, into, 2)(into);
    SLOT(CALL0, surface, 2)(surface);
}

static void see_flat(const char *name, void *tex, DWORD levels) {
    DWORD level;
    for (level = 0; level < levels; level++) {
        void *surface = NULL;
        SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, level, (DWORD)&surface);
        peek(name, surface, 8u >> level);
    }
}

static void see_cube(const char *name, void *tex, DWORD levels) {
    DWORD face, level;
    for (face = 0; face < 6; face += 5) {
        for (level = 0; level < levels; level++) {
            void *surface = NULL;
            SLOT(CALL3, tex, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(tex, face, level, (DWORD)&surface);
            peek(name, surface, 8u >> level);
        }
    }
}

/* 立体の段 `level` を、一辺 8 >> level の四角に描いて左上の画素を書く。 */
static void see_volume(const char *name, void *tex, DWORD levels) {
    DWORD level;
    for (level = 0; level < levels; level++) {
        DWORD list[4 * 7];
        DWORD locked[2] = {0, 0};
        float extent = (float)(8u >> level);
        DWORD i, hr, seen;
        for (i = 0; i < 4; i++) {
            DWORD *into = list + i * 7;
            float right = i & 1 ? 1.0f : 0.0f;
            float low = i & 2 ? 1.0f : 0.0f;
            into[0] = bits(right * extent - 0.5f);
            into[1] = bits(low * extent - 0.5f);
            into[2] = bits(0.5f);
            into[3] = ONE;
            into[4] = bits(right);
            into[5] = bits(low);
            into[6] = bits(0.25f);
        }
        call1(DEVICE8_SET_VERTEX_SHADER, 0x10104u);
        hr = clear(1, 0, ONE, 0);
        hr |= call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(5, 2, list, 7);
        call0(DEVICE8_END_SCENE);
        call2(DEVICE8_SET_TEXTURE, 0, 0);
        SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
        seen = ((const DWORD *)(locked[1] + locked[0]))[1];
        SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
        d3d_words(name, hr, &seen, 1);
    }
}

static void update(const char *name, void *from, void *into) {
    line(name, call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
}

static void counts(DWORD from_levels, DWORD into_levels) {
    void *from = cube(from_levels, SYSTEM_POOL);
    void *into = cube(into_levels, DEFAULT_POOL);
    void *first = cube(into_levels, SYSTEM_POOL);
    paint_cube(first, into_levels, RED);
    update("red", first, into);
    paint_cube(from, from_levels, BLUE);
    line("levels", from_levels << 8 | into_levels);
    update("cube", from, into);
    see_cube(" cube", into, into_levels);
    from = volume(from_levels, SYSTEM_POOL);
    into = volume(into_levels, DEFAULT_POOL);
    first = volume(into_levels, SYSTEM_POOL);
    paint_volume(first, into_levels, RED);
    update("red", first, into);
    paint_volume(from, from_levels, BLUE);
    update("volume", from, into);
    see_volume(" volume", into, into_levels);
}

/* 元の段 `level` か、先の段 `level` を Lock したまま写す。 */
static void held(int target_held, DWORD level) {
    void *first = flat(2, 0, D3DFMT_A8R8G8B8, SYSTEM_POOL);
    void *from = flat(2, 0, D3DFMT_A8R8G8B8, SYSTEM_POOL);
    void *into = flat(2, DYNAMIC, D3DFMT_A8R8G8B8, DEFAULT_POOL);
    void *locked_one = target_held ? into : from;
    DWORD locked[2] = {0, 0};
    paint_flat(first, 2, RED);
    update("red", first, into);
    paint_flat(from, 2, BLUE);
    line("held", (DWORD)target_held << 8 | level);
    line("lock", SLOT(CALL4, locked_one, TEXTURE8_LOCK_RECT)(locked_one, level, (DWORD)locked, 0, 0));
    update("locked", from, into);
    line("unlock", SLOT(CALL1, locked_one, TEXTURE8_UNLOCK_RECT)(locked_one, level));
    see_flat(" after", into, 2);
    update("again", from, into);
    see_flat(" again", into, 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8update");
    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    render(137, 0);
    render(22, 1);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 18, 1);
    held(0, 0);
    held(0, 1);
    held(1, 0);
    held(1, 1);
    counts(2, 4);
    put("d3d8update: end\r\n");
    ExitProcess(42);
}
