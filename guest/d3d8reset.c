/*
 * Direct3D 8 の Reset と写しの細かい所のシナリオ (d3d8)。Reset の後の最後のエラー・書き戻し・シェーダー・状態の塊と、段の数や大きさの
 * 違うテクスチャ、立方体と立体のテクスチャの UpdateTexture を呼ぶ。
 */
#include "out.h"
#include "d3d8.h"

#define DEFAULT 0u
#define MANAGED 1u
#define SYSTEMMEM 2u
#define DYNAMIC 0x200u
#define ONE 0x3F800000u

static void *d3d;
static void *dev;
static HWND window;

static void present_words(DWORD *words) {
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 64;
    words[1] = 48;
    words[2] = 22;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
}

/* 頼みの `at` の語を `value` にした Reset の、答え・書き戻し・最後のエラー。拒まれたら初めの頼みで戻す。 */
static void reset_with(DWORD at, DWORD value, DWORD at2, DWORD value2) {
    DWORD words[PRESENT8_WORDS];
    DWORD hr;
    present_words(words);
    words[at] = value;
    words[at2] = value2;
    SetLastError(1234);
    hr = SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words);
    line("reset.error", GetLastError());
    words[6] = (HWND)words[6] == window;
    d3d_words("reset", hr, words, PRESENT8_WORDS);
    line(" level", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    if (hr != 0) {
        present_words(words);
        line(" again", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    }
}

static const DWORD declaration[] = {0x20000000u, 0x40020000u, 0xFFFFFFFFu};
static const DWORD vertex_code[] = {0xFFFE0100u, 0x00000001u, 0xC00F0000u, 0x90E40000u, 0x0000FFFFu};
static const DWORD pixel_code[] = {0xFFFF0100u, 0x00000001u, 0x800F0000u, 0x90E40000u, 0x0000FFFFu};

static void *texture(DWORD side, DWORD levels, DWORD usage, DWORD pool);

/* シェーダー・定数・灯り・パレット・据えた物は、Reset の後にどうなるか。 */
static void kept(void) {
    DWORD vertex = 0, pixel = 0, size = 64, word = 0xCCCCCCCCu, hr;
    DWORD words[PRESENT8_WORDS];
    DWORD values[26];
    void *bound = texture(4, 1, 0, MANAGED);
    line("vertex", SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)vertex_code, (DWORD)&vertex, 0));
    line("vertex.handle", vertex);
    line("pixel", SLOT(CALL2, dev, DEVICE8_CREATE_PIXEL_SHADER)(dev, (DWORD)pixel_code, (DWORD)&pixel));
    line("pixel.handle", pixel);
    line("vertex.set", SLOT(CALL1, dev, DEVICE8_SET_VERTEX_SHADER)(dev, vertex));
    line("pixel.set", SLOT(CALL1, dev, DEVICE8_SET_PIXEL_SHADER)(dev, pixel));
    values[0] = values[1] = values[2] = values[3] = ONE;
    SLOT(CALL3, dev, DEVICE8_SET_VERTEX_SHADER_CONSTANT)(dev, 3, (DWORD)values, 1);
    SLOT(CALL3, dev, DEVICE8_SET_PIXEL_SHADER_CONSTANT)(dev, 2, (DWORD)values, 1);
    SLOT(CALL2, dev, DEVICE8_LIGHT_ENABLE)(dev, 1, 1);
    d3d_fill(values, 26, ONE);
    SLOT(CALL2, dev, DEVICE8_SET_CLIP_PLANE)(dev, 1, (DWORD)values);
    SLOT(CALL1, dev, DEVICE8_SET_CURRENT_TEXTURE_PALETTE)(dev, 3);
    values[0] = 0x1Fu;
    values[1] = 0x2Fu;
    SLOT(CALL1, dev, DEVICE8_SET_CLIP_STATUS)(dev, (DWORD)values);
    d3d_fill(values, 26, ONE);
    SLOT(CALL2, dev, DEVICE8_SET_TRANSFORM)(dev, 2, (DWORD)values);
    SLOT(CALL2, dev, DEVICE8_SET_TRANSFORM)(dev, 256, (DWORD)values);
    SLOT(CALL1, dev, DEVICE8_SET_MATERIAL)(dev, (DWORD)values);
    SLOT(CALL3, dev, DEVICE8_SET_TEXTURE_STAGE_STATE)(dev, 1, 1, 5);
    SLOT(CALL2, dev, DEVICE8_SET_TEXTURE)(dev, 2, (DWORD)bound);
    present_words(words);
    line("kept.reset", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    hr = SLOT(CALL1, dev, DEVICE8_GET_VERTEX_SHADER)(dev, (DWORD)&word);
    d3d_words("kept.vertex", hr, &word, 1);
    hr = SLOT(CALL1, dev, DEVICE8_GET_PIXEL_SHADER)(dev, (DWORD)&word);
    d3d_words("kept.pixel", hr, &word, 1);
    d3d_fill(values, 26, 0xCCCCCCCCu);
    hr = SLOT(CALL3, dev, DEVICE8_GET_VERTEX_SHADER_CONSTANT)(dev, 3, (DWORD)values, 1);
    d3d_words("kept.vertex.constant", hr, values, 4);
    hr = SLOT(CALL3, dev, DEVICE8_GET_PIXEL_SHADER_CONSTANT)(dev, 2, (DWORD)values, 1);
    d3d_words("kept.pixel.constant", hr, values, 4);
    hr = SLOT(CALL2, dev, DEVICE8_GET_TRANSFORM)(dev, 2, (DWORD)values);
    d3d_words("kept.view", hr, values, 16);
    hr = SLOT(CALL2, dev, DEVICE8_GET_TRANSFORM)(dev, 256, (DWORD)values);
    d3d_words("kept.world", hr, values, 16);
    hr = SLOT(CALL1, dev, DEVICE8_GET_MATERIAL)(dev, (DWORD)values);
    d3d_words("kept.material", hr, values, 17);
    hr = SLOT(CALL3, dev, DEVICE8_GET_TEXTURE_STAGE_STATE)(dev, 1, 1, (DWORD)&word);
    d3d_words("kept.stage", hr, &word, 1);
    d3d_release("kept.texture.release", bound);
    word = 0xCCCCCCCCu;
    hr = SLOT(CALL2, dev, DEVICE8_GET_LIGHT_ENABLE)(dev, 1, (DWORD)&word);
    d3d_words("kept.light", hr, &word, 1);
    hr = SLOT(CALL2, dev, DEVICE8_GET_CLIP_PLANE)(dev, 1, (DWORD)values);
    d3d_words("kept.plane", hr, values, 4);
    word = 0xCCCCCCCCu;
    hr = SLOT(CALL1, dev, DEVICE8_GET_CURRENT_TEXTURE_PALETTE)(dev, (DWORD)&word);
    d3d_words("kept.palette", hr, &word, 1);
    hr = SLOT(CALL1, dev, DEVICE8_GET_CLIP_STATUS)(dev, (DWORD)values);
    d3d_words("kept.status", hr, values, 2);
    hr = SLOT(CALL3, dev, DEVICE8_GET_VERTEX_SHADER_FUNCTION)(dev, vertex, 0, (DWORD)&size);
    d3d_words("kept.function", hr, &size, 1);
    line("kept.vertex.set", SLOT(CALL1, dev, DEVICE8_SET_VERTEX_SHADER)(dev, vertex));
    line("kept.pixel.set", SLOT(CALL1, dev, DEVICE8_SET_PIXEL_SHADER)(dev, pixel));
    line("kept.vertex.delete", SLOT(CALL1, dev, DEVICE8_DELETE_VERTEX_SHADER)(dev, vertex));
    line("kept.pixel.delete", SLOT(CALL1, dev, DEVICE8_DELETE_PIXEL_SHADER)(dev, pixel));
}

/* 状態の塊を持ったままの Reset。塊の番号を Reset の後に据えると実機は落ちる。 */
static void blocks(void) {
    DWORD words[PRESENT8_WORDS];
    DWORD held = 0, fresh = 0, word = 0, hr;
    present_words(words);
    SLOT(CALL0, dev, DEVICE8_BEGIN_STATE_BLOCK)(dev);
    SLOT(CALL2, dev, DEVICE8_SET_RENDER_STATE)(dev, 60, 0x55667788u);
    line("block.end", SLOT(CALL1, dev, DEVICE8_END_STATE_BLOCK)(dev, (DWORD)&held));
    line("block.token", held);
    line("block.reset", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    line("block.create", SLOT(CALL2, dev, DEVICE8_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&fresh));
    line("block.token", fresh);
    line("block.apply", SLOT(CALL1, dev, DEVICE8_APPLY_STATE_BLOCK)(dev, fresh));
    line("block.delete", SLOT(CALL1, dev, DEVICE8_DELETE_STATE_BLOCK)(dev, fresh));
    /* 記録の途中の Reset。 */
    line("record.begin", SLOT(CALL0, dev, DEVICE8_BEGIN_STATE_BLOCK)(dev));
    SLOT(CALL2, dev, DEVICE8_SET_RENDER_STATE)(dev, 60, 0x55667788u);
    line("record.reset", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    hr = SLOT(CALL2, dev, DEVICE8_GET_RENDER_STATE)(dev, 60, (DWORD)&word);
    d3d_words("record.state", hr, &word, 1);
    fresh = 0;
    line("record.end", SLOT(CALL1, dev, DEVICE8_END_STATE_BLOCK)(dev, (DWORD)&fresh));
    line("record.token", fresh);
}

static void *texture(DWORD side, DWORD levels, DWORD usage, DWORD pool) {
    void *made = NULL;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, side, side, levels, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

static void *cube(DWORD side, DWORD levels, DWORD usage, DWORD pool) {
    void *made = NULL;
    SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, side, levels, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

/* 辺 `side` の並びを `base` からの番号で埋めるか、書く。 */
static void square(const char *name, const DWORD *locked, DWORD side, DWORD base) {
    DWORD x, y;
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        if (name != NULL) {
            d3d_words(name, y, row, side);
            continue;
        }
        for (x = 0; x < side; x++) {
            row[x] = base + y * 16 + x;
        }
    }
}

/* 段 `level` を埋めるか (`name` が NULL)、書く。 */
static void touch(const char *name, void *tex, DWORD level, DWORD side, DWORD base) {
    DWORD locked[2] = {0, 0};
    if (SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, level, (DWORD)locked, 0, name != NULL ? 0x10u : 0u) == 0) {
        square(name, locked, side, base);
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, level);
    }
}

static void touch_face(const char *name, void *tex, DWORD face, DWORD side, DWORD base) {
    DWORD locked[2] = {0, 0};
    if (SLOT(CALL5, tex, CUBETEXTURE8_LOCK_RECT)(tex, face, 0, (DWORD)locked, 0, name != NULL ? 0x10u : 0u) == 0) {
        square(name, locked, side, base);
        SLOT(CALL2, tex, CUBETEXTURE8_UNLOCK_RECT)(tex, face, 0);
    }
}

/* 辺 `from` の `from_levels` 段から、辺 `into` の `into_levels` 段への UpdateTexture。 */
static void update_shapes(DWORD from, DWORD from_levels, DWORD into, DWORD into_levels) {
    DWORD shape[4], level;
    void *source = texture(from, from_levels, 0, SYSTEMMEM);
    void *target = texture(into, into_levels, DYNAMIC, DEFAULT);
    shape[0] = from;
    shape[1] = from_levels;
    shape[2] = into;
    shape[3] = into_levels;
    if (source == NULL || target == NULL) {
        d3d_words("update.none", 0, shape, 4);
        return;
    }
    for (level = 0; level < from_levels; level++) {
        touch(NULL, source, level, from >> level, 0x1000u + 0x100u * level);
    }
    for (level = 0; level < into_levels; level++) {
        touch(NULL, target, level, into >> level, 0xF000u + 0x100u * level);
    }
    d3d_words("update", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target), shape, 4);
    for (level = 0; level < into_levels; level++) {
        touch(" row", target, level, into >> level, 0);
    }
    line(" again", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    d3d_release(" source.release", source);
    d3d_release(" target.release", target);
}

static void update_cube(void) {
    static const LONG part[4] = {1, 0, 3, 2};
    DWORD locked[2], face;
    void *source = cube(4, 1, 0, SYSTEMMEM);
    void *target = cube(4, 1, DYNAMIC, DEFAULT);
    void *flat = texture(4, 1, DYNAMIC, DEFAULT);
    line("cube.source", source != NULL);
    line("cube.target", target != NULL);
    if (source == NULL || target == NULL) {
        return;
    }
    for (face = 0; face < 6; face++) {
        touch_face(NULL, source, face, 4, 0x1000u + 0x100u * face);
        touch_face(NULL, target, face, 4, 0xF000u + 0x100u * face);
    }
    line("cube.update", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    for (face = 0; face < 6; face++) {
        touch_face(" face", target, face, 4, 0);
    }
    /* 面 2 の矩形だけを書き換え、面 4 に AddDirtyRect する。 */
    for (face = 0; face < 6; face++) {
        touch_face(NULL, target, face, 4, 0xF000u + 0x100u * face);
    }
    SLOT(CALL5, source, CUBETEXTURE8_LOCK_RECT)(source, 2, 0, (DWORD)locked, (DWORD)part, 0);
    SLOT(CALL2, source, CUBETEXTURE8_UNLOCK_RECT)(source, 2, 0);
    SLOT(CALL2, source, CUBETEXTURE8_ADD_DIRTY_RECT)(source, 4, (DWORD)part);
    line("cube.part", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    for (face = 0; face < 6; face++) {
        touch_face(" face", target, face, 4, 0);
    }
    if (flat != NULL) {
        line("cube.flat", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)flat));
        d3d_release("flat.release", flat);
    }
    d3d_release("cube.source.release", source);
    d3d_release("cube.target.release", target);
}

/* 立体の全ての段を埋めるか、書く。 */
static void touch_volume(const char *name, void *tex, DWORD base) {
    DWORD locked[3] = {0, 0, 0};
    DWORD z;
    if (SLOT(CALL4, tex, VOLUMETEXTURE8_LOCK_BOX)(tex, 0, (DWORD)locked, 0, name != NULL ? 0x10u : 0u) == 0) {
        for (z = 0; z < 2; z++) {
            DWORD slice[2];
            slice[0] = locked[0];
            slice[1] = locked[2] + z * locked[1];
            square(name, slice, 4, base + 0x100u * z);
        }
        SLOT(CALL1, tex, VOLUMETEXTURE8_UNLOCK_BOX)(tex, 0);
    }
}

/* 立体の Lock の旗。 */
static void volume_flags(const char *name, void *tex) {
    static const DWORD flags[] = {0, 0x1, 0x10, 0x800, 0x1000, 0x2000, 0x2800, 0x3000, 0x8000, 0x2010};
    DWORD locked[3], i;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        DWORD hr = SLOT(CALL4, tex, VOLUMETEXTURE8_LOCK_BOX)(tex, 0, (DWORD)locked, 0, flags[i]);
        d3d_words(name, hr, &flags[i], 1);
        if (hr == 0) {
            SLOT(CALL1, tex, VOLUMETEXTURE8_UNLOCK_BOX)(tex, 0);
        }
    }
}

static void update_volume(void) {
    static const DWORD part[6] = {1, 0, 3, 2, 1, 2};
    void *source = NULL;
    void *target = NULL;
    SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 4, 4, 2, 1, 0, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&source);
    SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 4, 4, 2, 1, DYNAMIC, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&target);
    line("volume.source", source != NULL);
    line("volume.target", target != NULL);
    if (source == NULL || target == NULL) {
        return;
    }
    touch_volume(NULL, source, 0x1000u);
    touch_volume(NULL, target, 0xF000u);
    line("volume.update", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    touch_volume(" slice", target, 0);
    touch_volume(NULL, target, 0xF000u);
    line("volume.dirty", SLOT(CALL1, source, VOLUMETEXTURE8_ADD_DIRTY_BOX)(source, (DWORD)part));
    line("volume.part", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)source, (DWORD)target));
    touch_volume(" slice", target, 0);
    volume_flags("volume.dynamic", target);
    volume_flags("volume.system", source);
    d3d_release("volume.source.release", source);
    d3d_release("volume.target.release", target);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    DWORD words[PRESENT8_WORDS];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8reset: start\r\n");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD3d8reset";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d8reset", "d3d8reset", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    SetLastError(1234);
    d3d = Direct3DCreate8(1);
    line("create.refused", d3d != NULL);
    line("create.error", GetLastError());
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    SetLastError(1234);
    line("create.refused", Direct3DCreate8(0) != NULL);
    line("create.error", GetLastError());
    present_words(words);
    if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x40, (DWORD)words, (DWORD)&dev) != 0) {
        ExitProcess(1);
    }
    reset_with(0, 64, 0, 64);
    reset_with(0, 64, 0, 64);
    reset_with(0, 80, 1, 60);
    reset_with(12, 1, 3, 0);
    reset_with(12, 1, 3, 0);
    reset_with(12, 2, 3, 0);
    reset_with(12, 5, 3, 0);
    reset_with(12, 0x80000000u, 3, 0);
    reset_with(10, 3, 3, 0);
    reset_with(10, 4, 3, 0);
    reset_with(8, 1, 9, 70);
    update_shapes(8, 4, 8, 4);
    update_shapes(8, 4, 8, 2);
    update_shapes(8, 2, 8, 4);
    update_shapes(8, 4, 4, 3);
    update_shapes(8, 4, 8, 1);
    update_shapes(8, 1, 8, 4);
    update_shapes(16, 2, 8, 1);
    update_cube();
    update_volume();
    reset_with(0, 64, 0, 64);
    reset_with(3, 0, 3, 0);
    reset_with(3, 3, 3, 3);
    reset_with(3, 5, 3, 5);
    reset_with(3, 2, 5, 3);
    reset_with(3, 1, 5, 3);
    reset_with(3, 5, 5, 0);
    reset_with(3, 5, 2, 0);
    reset_with(3, 0, 2, 23);
    reset_with(3, 0, 4, 3);
    reset_with(4, 2, 5, 3);
    reset_with(8, 1, 9, 71);
    reset_with(8, 1, 9, 80);
    reset_with(10, 1, 3, 0);
    reset_with(10, 2, 3, 0);
    reset_with(11, 60, 3, 0);
    reset_with(12, 1, 3, 0);
    kept();
    blocks();
    d3d_release("dev.release", dev);
    d3d_release("d3d.release", d3d);
    put("d3d8reset: end\r\n");
    ExitProcess(42);
}
