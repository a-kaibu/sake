/*
 * CopyRects でテクスチャの段へ写した中身が、いつ描画と UpdateTexture に出るかを測る Direct3D 8 のゲスト。
 * 組ごとに 8x8 のテクスチャを作り直し、写した後に描いた四つの区画の画素を書く。
 */
#include "d3d8dev.h"

#define RED 0xFFFF0000u
#define GREEN 0xFF00FF00u
#define BLUE 0xFF0000FFu
/* D3DFVF_XYZRHW | D3DFVF_TEX1 と、その一頂点の語の数。 */
#define FORM 0x104u
#define WORDS 6u
#define DEFAULT_POOL 0u
#define MANAGED_POOL 1u
#define SYSTEM_POOL 2u

static void *texture(DWORD levels, DWORD pool) {
    void *made = NULL;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, levels, 0, D3DFMT_A8R8G8B8, pool, (DWORD)&made);
    return made;
}

/* テクスチャの段 `level` の矩形 `rect` (0 なら全て、辺は `side`) を色 `color` で塗る。 */
static void paint(void *tex, DWORD level, const DWORD *rect, DWORD side, DWORD color) {
    DWORD locked[2] = {0, 0};
    DWORD width = rect ? rect[2] - rect[0] : side;
    DWORD height = rect ? rect[3] - rect[1] : side;
    DWORD x, y;
    if (SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, level, (DWORD)locked, (DWORD)rect, 0) != 0) {
        line("unlocked", level);
        return;
    }
    for (y = 0; y < height; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < width; x++) {
            row[x] = color;
        }
    }
    SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, level);
}

/* 一辺 `side` の緑のイメージの面から、テクスチャの段 `level` の矩形 `rect` (0 なら全て) へ CopyRects する。 */
static void copy(const char *name, void *tex, DWORD level, const DWORD *rect, DWORD side) {
    void *image = NULL;
    void *into = NULL;
    DWORD locked[2] = {0, 0};
    DWORD corner[2];
    DWORD x, y;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, side, side, D3DFMT_A8R8G8B8, (DWORD)&image);
    SLOT(CALL3, image, SURFACE8_LOCK_RECT)(image, (DWORD)locked, 0, 0);
    for (y = 0; y < side; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < side; x++) {
            row[x] = GREEN;
        }
    }
    SLOT(CALL0, image, SURFACE8_UNLOCK_RECT)(image);
    SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, level, (DWORD)&into);
    if (rect) {
        corner[0] = rect[0];
        corner[1] = rect[1];
        line(name, SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image, (DWORD)rect, 1, (DWORD)into, (DWORD)corner));
    } else {
        line(name, SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image, 0, 0, (DWORD)into, 0));
    }
    SLOT(CALL0, into, SURFACE8_RELEASE)(into);
    SLOT(CALL0, image, SURFACE8_RELEASE)(image);
}

/* `tex` を一辺 `extent` の四角に描き、四つの区画の画素を書く。 */
static void show(const char *name, void *tex, float extent) {
    DWORD list[4 * WORDS];
    DWORD locked[2] = {0, 0};
    DWORD seen[4];
    DWORD i;
    DWORD hr;
    for (i = 0; i < 4; i++) {
        DWORD *into = list + i * WORDS;
        float right = i & 1 ? 1.0f : 0.0f;
        float low = i & 2 ? 1.0f : 0.0f;
        into[0] = bits(right * extent - 0.5f);
        into[1] = bits(low * extent - 0.5f);
        into[2] = bits(0.5f);
        into[3] = ONE;
        into[4] = bits(right);
        into[5] = bits(low);
    }
    hr = clear(1, 0, ONE, 0);
    hr |= call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(5, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 4; i++) {
        DWORD x = (DWORD)(extent * (i & 1 ? 0.75f : 0.25f));
        DWORD y = (DWORD)(extent * (i & 2 ? 0.75f : 0.25f));
        seen[i] = ((const DWORD *)(locked[1] + y * locked[0]))[x];
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words(name, hr, seen, 4);
}

/* 描いたことのある MANAGED の段へ写し、そのままと、Lock や AddDirtyRect の後を描く。 */
static void managed(void) {
    static const DWORD left[4] = {0, 0, 4, 8};
    static const DWORD corner[4] = {6, 6, 8, 8};
    void *tex = texture(1, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    show(" first", tex, 16.0f);
    copy("managed", tex, 0, NULL, 8);
    show(" copied", tex, 16.0f);
    show(" again", tex, 16.0f);
    line(" dirty", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, 0));
    show(" after", tex, 16.0f);

    tex = texture(1, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    copy("undrawn", tex, 0, NULL, 8);
    show(" copied", tex, 16.0f);

    tex = texture(1, MANAGED_POOL);
    copy("fresh", tex, 0, NULL, 8);
    show(" copied", tex, 16.0f);

    tex = texture(1, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    show(" first", tex, 16.0f);
    copy("half", tex, 0, left, 8);
    show(" copied", tex, 16.0f);
    paint(tex, 0, corner, 8, BLUE);
    show(" locked", tex, 16.0f);

    tex = texture(1, MANAGED_POOL);
    paint(tex, 0, NULL, 8, RED);
    show(" first", tex, 16.0f);
    copy("relocked", tex, 0, NULL, 8);
    {
        DWORD locked[2] = {0, 0};
        SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, 0x10);
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
        show(" readonly", tex, 16.0f);
        SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, 0);
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
        show(" writable", tex, 16.0f);
    }
}

/* SYSTEMMEM の段へ写してから UpdateTexture する。 */
static void system_memory(void) {
    static const DWORD corner[4] = {6, 6, 8, 8};
    void *from = texture(1, SYSTEM_POOL);
    void *into = texture(1, DEFAULT_POOL);
    paint(from, 0, NULL, 8, RED);
    line("update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" first", into, 16.0f);
    copy("system", from, 0, NULL, 8);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" copied", into, 16.0f);
    paint(from, 0, corner, 8, BLUE);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" locked", into, 16.0f);
    line(" dirty", SLOT(CALL1, from, TEXTURE8_ADD_DIRTY_RECT)(from, 0));
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" after", into, 16.0f);

    /* 作ってから一度も UpdateTexture していない元。 */
    from = texture(1, SYSTEM_POOL);
    into = texture(1, DEFAULT_POOL);
    paint(from, 0, NULL, 8, RED);
    copy("unsent", from, 0, NULL, 8);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" copied", into, 16.0f);

    from = texture(1, SYSTEM_POOL);
    into = texture(1, DEFAULT_POOL);
    copy("fresh", from, 0, NULL, 8);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" copied", into, 16.0f);
}

/* SYSTEMMEM の二段目への写しと Lock は、段 0 の変化が無ければ送られない。 */
static void levels(void) {
    void *from = texture(2, SYSTEM_POOL);
    void *into = texture(2, DEFAULT_POOL);
    stage(0, 18, 1);
    paint(from, 0, NULL, 8, RED);
    paint(from, 1, NULL, 4, RED);
    line("update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" first", into, 4.0f);
    copy("second", from, 1, NULL, 4);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" copied", into, 4.0f);
    paint(from, 1, NULL, 4, BLUE);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" lock1", into, 4.0f);
    /* 段 0 の隅が変わると、二段目の同じ隅も送る。 */
    paint(from, 0, NULL, 8, RED);
    line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
    show(" top", into, 4.0f);
    stage(0, 18, 0);
}

/* 元への呼び出しのうち、どれが次の UpdateTexture を起こすか。先を緑にしてから送り、緑が残る所を見る。 */
static void marks(void) {
    static const DWORD left[4] = {0, 0, 4, 8};
    DWORD kind;
    for (kind = 0; kind < 6; kind++) {
        void *from = texture(1, SYSTEM_POOL);
        void *into = texture(1, DEFAULT_POOL);
        void *image = NULL;
        void *level = NULL;
        DWORD rects[1][4] = {{0, 0, 1, 1}};
        DWORD corners[1][2] = {{0, 0}};
        paint(from, 0, NULL, 8, RED);
        line("update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
        copy("target", into, 0, NULL, 8);
        show(" target", into, 16.0f);
        if (kind == 1) {
            line("level", SLOT(CALL2, from, TEXTURE8_GET_SURFACE_LEVEL)(from, 0, (DWORD)&level));
        } else if (kind == 2) {
            copy("left", from, 0, left, 8);
        } else if (kind == 3 || kind == 4) {
            SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 8, 8, D3DFMT_A8R8G8B8, (DWORD)&image);
            SLOT(CALL2, from, TEXTURE8_GET_SURFACE_LEVEL)(from, 0, (DWORD)&level);
            if (kind == 3) {
                line("none", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image, (DWORD)rects, 0, (DWORD)level, (DWORD)corners));
            } else {
                rects[0][2] = 9;
                line("outside", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image, (DWORD)rects, 1, (DWORD)level, (DWORD)corners));
            }
        } else if (kind == 5) {
            SLOT(CALL2, from, TEXTURE8_GET_SURFACE_LEVEL)(from, 0, (DWORD)&level);
            SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 8, 8, D3DFMT_A8R8G8B8, (DWORD)&image);
            line("out", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)level, 0, 0, (DWORD)image, 0));
        }
        line(" update", call2(DEVICE8_UPDATE_TEXTURE, (DWORD)from, (DWORD)into));
        show(" sent", into, 16.0f);
    }
}

void entry(void) {
    DWORD hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8copytex");
    hr = aim(D3DFMT_X8R8G8B8, NULL);
    line("aim", hr);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    render(137, 0);
    render(22, 1);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 16, 1);
    stage(0, 17, 1);
    managed();
    system_memory();
    levels();
    marks();
    put("d3d8copytex: end\r\n");
    ExitProcess(42);
}
