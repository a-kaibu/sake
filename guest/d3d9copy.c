/*
 * Direct3D 9 の画素を写す・塗る方法と、インデックスを使う描画の規則 (d3d9): UpdateSurface・ColorFill・DrawIndexedPrimitive・
 * DrawIndexedPrimitiveUP・ShowCursor。断る組と、写した後の画素を書く。
 */
#include "d3d9target.h"

#define RENDERTARGET 1u
#define DYNAMIC 0x200u

/* 前に呼んだ方法の後の最後のエラー。見たら 1234 に戻す。 */
static void last(const char *name) {
    put("last.");
    line(name, GetLastError());
    SetLastError(1234);
}

static void *plain(DWORD w, DWORD h, DWORD format, DWORD pool) {
    void *made = NULL;
    DWORD hr = SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, w, h, format, pool, (DWORD)&made, 0);
    if (hr != 0) {
        line("plain.failed", hr);
        ExitProcess(5);
    }
    return made;
}

/* テクスチャの一番大きい段の面。テクスチャの参照は面が持つ。 */
static void *level_of(DWORD w, DWORD h, DWORD usage, DWORD format, DWORD pool) {
    void *texture = texture_of(w, h, usage, format, pool);
    void *level = NULL;
    SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&level);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    return level;
}

/* 32 ビットの面を乱数で埋める。 */
static void paint(void *surface, DWORD w, DWORD h, DWORD seed) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    DWORD hr = SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0);
    if (hr != 0) {
        line("paint.failed", hr);
        return;
    }
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = noise(x + seed, y);
        }
    }
    SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
}

/* 裏の面の 8x8 の画素の要約と、左上の 4 画素。 */
static void look(const char *name) {
    DWORD pitch, x, y;
    DWORD some[4];
    DWORD hash = 0x811C9DC5u;
    BYTE *bits = read_target(&pitch);
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            hash = (hash ^ (word_at(bits, pitch, x, y) & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    for (x = 0; x < 4; x++) {
        some[x] = word_at(bits, pitch, 1 + 3 * x, 2 + x) & 0xFFFFFFu;
    }
    close_target();
    d3d_words(name, hash, some, 4);
}

static DWORD update(void *from, const RECT *rect, void *to, const POINT *point) {
    return SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)from, (DWORD)rect, (DWORD)to, (DWORD)point);
}

static const RECT corner16 = {0, 0, 16, 16};

static DWORD stretch(void *from, void *to, const RECT *place) {
    return SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)from, 0, (DWORD)to, (DWORD)place, 0);
}

/* Lock できる面の左上の画素の語 (4 バイト目も)。 */
static DWORD first_word(void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD word;
    if (SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0) != 0) {
        return 0xDEADDEADu;
    }
    word = *(DWORD *)locked[1];
    SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
    return word;
}

static void updates(void) {
    static const RECT rects[] = {
        {0, 0, 8, 8}, {3, 5, 20, 30}, {0, 0, 64, 48}, {0, 0, 65, 48}, {-1, 0, 8, 8}, {8, 8, 8, 12}, {12, 8, 8, 12}, {60, 40, 64, 48},
    };
    static const POINT points[] = {{0, 0}, {5, 7}, {40, 30}, {63, 47}, {64, 0}, {-1, 0}, {0, -3}};
    void *from = plain(64, 48, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *small = plain(16, 16, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *other = plain(64, 48, D3DFMT_A8R8G8B8, SYSTEMMEM);
    void *back[4];
    static const char *const names[] = {"system", "managed", "default", "dynamic"};
    void *kinds[4];
    DWORD i, k;
    last("plain");
    paint(from, 64, 48, 1000);
    last("lock");
    paint(small, 16, 16, 2000);
    paint(other, 64, 48, 3000);
    last("lock.more");
    clear_target(0xFF102030u);
    last("clear");
    line("update.whole", update(from, NULL, target, NULL));
    last("update");
    look("update.pixels");
    /* GetRenderTargetData の後の最後のエラーは、同じ呼び出しでも 0 になる回とならない回がある (docs/measured/d3d9.md)。 */
    SetLastError(1234);
    for (i = 0; i < 8; i++) {
        clear_target(0xFF102030u);
        line("update.rect", update(from, &rects[i], target, NULL));
        look("update.pixels");
    }
    for (i = 0; i < 7; i++) {
        clear_target(0xFF102030u);
        line("update.point", update(from, &rects[0], target, &points[i]));
        look("update.pixels");
    }
    clear_target(0xFF102030u);
    line("update.point.whole", update(from, NULL, target, &points[1]));
    look("update.pixels");
    line("update.small", update(small, NULL, target, NULL));
    look("update.pixels");
    line("update.small.point", update(small, NULL, target, &points[2]));
    look("update.pixels");
    line("update.format", update(other, NULL, target, NULL));
    look("update.pixels");
    /* 元と先の置き場所の組。 */
    kinds[0] = plain(16, 16, D3DFMT_X8R8G8B8, SYSTEMMEM);
    SetLastError(1234);
    kinds[1] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    last("kinds.1");
    kinds[2] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, DEFAULT);
    last("kinds.2");
    kinds[3] = level_of(16, 16, DYNAMIC, D3DFMT_X8R8G8B8, DEFAULT);
    last("kinds.3");
    back[0] = plain(16, 16, D3DFMT_X8R8G8B8, DEFAULT);
    last("back.0");
    back[1] = level_of(16, 16, RENDERTARGET, D3DFMT_X8R8G8B8, DEFAULT);
    last("back.1");
    back[2] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    last("back.2");
    back[3] = level_of(16, 16, DYNAMIC, D3DFMT_X8R8G8B8, SYSTEMMEM);
    last("back.3");
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 4; k++) {
            put("update.pool.");
            put(names[i]);
            line("", update(kinds[i], NULL, kinds[k], NULL));
        }
        put("update.back.");
        put(names[i]);
        line("", update(kinds[i], NULL, back[i], NULL));
        put("update.system.");
        put(names[i]);
        line("", update(back[2], NULL, back[i], NULL));
    }
    line("update.dynamic.system", update(back[3], NULL, target, NULL));
    line("update.self", update(from, NULL, from, NULL));
    /* テクスチャの面へ写したものを描いて見る。 */
    line("update.texture", update(small, NULL, kinds[2], NULL));
    line("update.texture.rect", update(from, &rects[0], kinds[2], &points[1]));
    line("update.texture.stretch", stretch(kinds[2], target, &corner16));
    look("update.pixels");
    line("update.large", update(from, NULL, kinds[2], NULL));
    line("update.fourth", update(small, NULL, back[0], NULL));
    line("update.fourth.word", first_word(back[0]));
    line("device.refs", count_of(dev));
    last("updates");
    for (i = 0; i < 4; i++) {
        d3d_release("release", kinds[i]);
        last("release.kind");
        d3d_release("release", back[i]);
        last("release.back");
    }
    d3d_release("release", from);
    d3d_release("release", small);
    d3d_release("release", other);
    last("release.plain");
}

static DWORD fill(void *surface, const RECT *rect, DWORD color) {
    return SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)surface, (DWORD)rect, color);
}

static void fills(void) {
    static const RECT rects[] = {{2, 3, 20, 30}, {0, 0, 64, 48}, {0, 0, 65, 48}, {-1, 0, 8, 8}, {8, 8, 8, 12}, {12, 8, 8, 12}, {63, 47, 64, 48}};
    static const DWORD view[6] = {4, 4, 8, 8, 0, 0x3F800000u};
    void *made[6];
    static const char *const names[] = {"plain", "system", "texture", "managed", "target", "dynamic"};
    DWORD i;
    clear_target(0xFF102030u);
    line("fill.whole", fill(target, NULL, 0x80FF7F01u));
    last("fill");
    look("fill.pixels");
    for (i = 0; i < 7; i++) {
        clear_target(0xFF102030u);
        line("fill.rect", fill(target, &rects[i], 0xFF00FF80u + i));
        look("fill.pixels");
    }
    clear_target(0xFF102030u);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)view);
    line("fill.view", fill(target, NULL, 0xFF112233u));
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target);
    look("fill.pixels");
    made[0] = plain(64, 48, D3DFMT_X8R8G8B8, DEFAULT);
    made[1] = plain(16, 16, D3DFMT_X8R8G8B8, SYSTEMMEM);
    made[2] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, DEFAULT);
    made[3] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    made[4] = level_of(16, 16, RENDERTARGET, D3DFMT_X8R8G8B8, DEFAULT);
    made[5] = level_of(16, 16, DYNAMIC, D3DFMT_X8R8G8B8, DEFAULT);
    for (i = 0; i < 6; i++) {
        put("fill.kind.");
        put(names[i]);
        line("", fill(made[i], NULL, 0x40302010u));
    }
    last("fills");
    line("fill.word", first_word(made[0]));
    last("fill.word");
    line("fill.copy", stretch(made[0], target, NULL));
    look("fill.pixels");
    clear_target(0xFF102030u);
    line("fill.copy", stretch(made[4], target, &corner16));
    look("fill.pixels");
    for (i = 0; i < 6; i++) {
        d3d_release("release", made[i]);
    }
}

/* StretchRect の元と先の種類の組 (大きさと形式は同じ)。 */
static void pairs(void) {
    static const char *const names[] = {"plain", "texture", "managed", "target", "dynamic", "system"};
    void *made[2][6];
    DWORD i, k;
    for (i = 0; i < 2; i++) {
        made[i][0] = plain(16, 16, D3DFMT_X8R8G8B8, DEFAULT);
        made[i][1] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, DEFAULT);
        made[i][2] = level_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
        made[i][3] = level_of(16, 16, RENDERTARGET, D3DFMT_X8R8G8B8, DEFAULT);
        made[i][4] = level_of(16, 16, DYNAMIC, D3DFMT_X8R8G8B8, DEFAULT);
        made[i][5] = plain(16, 16, D3DFMT_X8R8G8B8, SYSTEMMEM);
    }
    paint(made[0][0], 16, 16, 4000);
    last("pairs");
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 6; k++) {
            put("pair.");
            put(names[i]);
            put(".");
            put(names[k]);
            line("", stretch(made[0][i], made[1][k], NULL));
            last("stretch");
        }
    }
    line("pair.first", stretch(made[0][0], made[1][0], NULL));
    line("pair.word", first_word(made[1][0]));
    clear_target(0xFF102030u);
    line("pair.show", stretch(made[1][0], target, &corner16));
    look("pair.pixels");
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 6; k++) {
            d3d_release("release", made[i][k]);
        }
    }
}

/* 四隅の四角を 8x8 ずつ並べた 5x4 の点。 */
static void grid(CORNER *list) {
    DWORD i;
    for (i = 0; i < 20; i++) {
        corner(&list[i], (float)(4 + 9 * (i % 5)), (float)(3 + 9 * (i / 5)), 0xFF000000u | (noise(i, 77) & 0xFFFFFFu), 0, 0);
    }
}

static const WORD order[] = {0, 1, 5, 1, 6, 5, 7, 8, 12, 8, 13, 12, 10, 11, 15, 16, 19, 18, 14};

static DWORD indexed(DWORD primitive, int base, DWORD least, DWORD vertices, DWORD start, DWORD count) {
    return SLOT(CALL6, dev, DEVICE9_DRAW_INDEXED_PRIMITIVE)(dev, primitive, (DWORD)base, least, vertices, start, count);
}

/* 据えたインデックスと頂点の流れの 0 番。 */
static void bound(void) {
    void *got = NULL;
    DWORD words[2];
    line("bound.indices", SLOT(CALL1, dev, DEVICE9_GET_INDICES)(dev, (DWORD)&got));
    line("bound.indices.none", got == NULL);
    if (got != NULL) {
        d3d_release("bound.release", got);
    }
    line("bound.stream", SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, 0, (DWORD)&got, (DWORD)&words[0], (DWORD)&words[1]));
    line("bound.stream.none", got == NULL);
    d3d_words("bound.stream.words", 0, words, 2);
    if (got != NULL) {
        d3d_release("bound.release", got);
    }
}

static DWORD direct(DWORD primitive, DWORD count, const void *indices, DWORD format, const CORNER *list, DWORD stride) {
    return SLOT(CALL8, dev, DEVICE9_DRAW_INDEXED_PRIMITIVE_UP)(dev, primitive, 0, 20, count, (DWORD)indices, format, (DWORD)list, stride);
}

static void bind(void *vertices, void *indices) {
    SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)indices);
    SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, (DWORD)vertices, 0, sizeof(CORNER));
}

static void draws(void) {
    static const DWORD plans[][6] = {
        /* 形・足す番号・最小の番号・頂点の数・始めのインデックス・個数 */
        {4, 0, 0, 20, 0, 4}, {4, 0, 0, 20, 6, 2}, {4, 2, 0, 18, 0, 2}, {4, 5, 0, 15, 3, 1}, {5, 0, 0, 20, 0, 6}, {5, 0, 0, 20, 12, 5},
        {6, 0, 0, 20, 0, 6}, {4, 0, 5, 3, 0, 4}, {4, 0, 0, 1, 0, 4}, {4, 0, 0, 0, 0, 4}, {4, 0, 0, 20, 0, 0}, {5, 0, 7, 13, 6, 4},
        {4, 0xFFFFFFFFu, 1, 19, 1, 1}, {0, 0, 0, 20, 0, 1}, {7, 0, 0, 20, 0, 1},
    };
    static CORNER list[20];
    DWORD wide[19];
    void *vertices = NULL;
    void *shorts = NULL;
    void *longs = NULL;
    BYTE *bits = NULL;
    DWORD i, k;
    grid(list);
    for (i = 0; i < 19; i++) {
        wide[i] = order[i];
    }
    SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, sizeof(list), 0, 0, MANAGED, (DWORD)&vertices, 0);
    SLOT(CALL4, vertices, VERTEXBUFFER9_LOCK)(vertices, 0, 0, (DWORD)&bits, 0);
    for (i = 0; i < sizeof(list); i++) {
        bits[i] = ((const BYTE *)list)[i];
    }
    SLOT(CALL0, vertices, VERTEXBUFFER9_UNLOCK)(vertices);
    last("vertices");
    SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, sizeof(order), 0, 101, MANAGED, (DWORD)&shorts, 0);
    SLOT(CALL4, shorts, VERTEXBUFFER9_LOCK)(shorts, 0, 0, (DWORD)&bits, 0);
    for (i = 0; i < sizeof(order); i++) {
        bits[i] = ((const BYTE *)order)[i];
    }
    SLOT(CALL0, shorts, VERTEXBUFFER9_UNLOCK)(shorts);
    last("indices");
    SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, sizeof(wide), 0, 102, MANAGED, (DWORD)&longs, 0);
    SLOT(CALL4, longs, VERTEXBUFFER9_LOCK)(longs, 0, 0, (DWORD)&bits, 0);
    for (i = 0; i < sizeof(wide); i++) {
        bits[i] = ((const BYTE *)wide)[i];
    }
    SLOT(CALL0, longs, VERTEXBUFFER9_UNLOCK)(longs);
    render_state(22, 1);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF);
    SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, (DWORD)vertices, 0, sizeof(CORNER));
    line("outside.none", indexed(4, 0, 0, 20, 0, 2));
    SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)shorts);
    line("outside", indexed(4, 0, 0, 20, 0, 2));
    line("outside.zero", indexed(4, 0, 0, 20, 0, 0));
    line("outside.kind", indexed(0, 0, 0, 20, 0, 1));
    line("outside.direct", direct(4, 2, order, 101, list, sizeof(CORNER)));
    bound();
    line("outside.direct.kind", direct(7, 2, order, 101, list, sizeof(CORNER)));
    bind(vertices, NULL);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("draw.none.zero", indexed(4, 0, 0, 20, 0, 0));
    last("scene");
    line("draw.none.kind", indexed(0, 0, 0, 20, 0, 1));
    clear_target(0xFF102030u);
    line("draw.none", indexed(4, 0, 0, 20, 0, 2));
    look("draw.pixels");
    for (k = 0; k < 2; k++) {
        SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)(k == 0 ? shorts : longs));
        for (i = 0; i < sizeof(plans) / sizeof(plans[0]); i++) {
            const DWORD *plan = plans[i];
            clear_target(0xFF102030u);
            put("draw.");
            put_hex(k);
            put(".");
            put_hex(i);
            line("", indexed(plan[0], (int)plan[1], plan[2], plan[3], plan[4], plan[5]));
            last("draw");
            look("draw.pixels");
        }
    }
    last("draws");
    /* 頂点を直に渡す描画は、据えた流れの 0 番とインデックスを外す。 */
    for (k = 0; k < 2; k++) {
        for (i = 0; i < 3; i++) {
            bind(vertices, shorts);
            clear_target(0xFF102030u);
            line("direct", direct(4 + i, 4, k == 0 ? (const void *)order : (const void *)wide, 101 + k, list, sizeof(CORNER)));
            look("draw.pixels");
            bound();
        }
    }
    bind(vertices, shorts);
    line("direct.zero", direct(4, 0, order, 101, list, sizeof(CORNER)));
    bound();
    line("direct.format", direct(4, 1, order, 21, list, sizeof(CORNER)));
    bound();
    line("direct.format.zero", direct(4, 0, order, 21, list, sizeof(CORNER)));
    line("direct.stride", direct(4, 1, order, 101, list, 0));
    bound();
    line("direct.stride.zero", direct(4, 0, order, 101, list, 0));
    line("direct.stride.format", direct(4, 1, order, 21, list, 0));
    bind(vertices, shorts);
    clear_target(0xFF102030u);
    line("direct.kind", direct(0, 1, order, 101, list, sizeof(CORNER)));
    bound();
    bind(vertices, shorts);
    line("direct.kind", direct(7, 1, order, 101, list, sizeof(CORNER)));
    bound();
    look("draw.pixels");
    /* インデックスの無い描画の、扇と使われない形。 */
    for (i = 0; i < 3; i++) {
        static const DWORD kinds[] = {6, 0, 7};
        bind(vertices, shorts);
        clear_target(0xFF102030u);
        line("plain", SLOT(CALL3, dev, DEVICE9_DRAW_PRIMITIVE)(dev, kinds[i], 5, 4));
        look("draw.pixels");
        clear_target(0xFF102030u);
        line("plain.direct", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, kinds[i], 4, (DWORD)&list[5], sizeof(CORNER)));
        look("draw.pixels");
        bound();
    }
    bind(vertices, shorts);
    line("plain.direct.stride", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)list, 0));
    bound();
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    last("direct");
    line("draw.stop", SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, 0));
    SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, 0, 0, 0);
    d3d_release("vertices.release", vertices);
    d3d_release("shorts.release", shorts);
    d3d_release("longs.release", longs);
}

static void cursor(void) {
    static const DWORD shows[] = {1, 1, 0, 0, 5, 0};
    DWORD i;
    for (i = 0; i < 6; i++) {
        line("cursor.show", SLOT(CALL1, dev, DEVICE9_SHOW_CURSOR)(dev, shows[i]));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9copy: start\r\n");
    open_device(64, 48);
    SetLastError(1234);
    updates();
    fills();
    pairs();
    draws();
    cursor();
    last("end");
    close_device();
    put("d3d9copy: end\r\n");
    ExitProcess(42);
}
