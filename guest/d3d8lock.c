/*
 * Direct3D 8 の資源の細かい使い方のシナリオ (d3d8)。Lock の旗と矩形、面の形式と大きさ、16 ビットの描く先の Clear、書き換えた所だけの
 * UpdateTexture、立体と立方体のテクスチャの置き場所、私有のデータ、スワップチェーンの数を呼ぶ。
 *
 * Lock の番地は、初めの Lock の番地からの差で書く。
 */
#include "out.h"
#include "d3d8.h"

#define DEFAULT 0u
#define MANAGED 1u
#define SYSTEMMEM 2u
#define DYNAMIC 0x200u
#define UNTOUCHED 0xCCCCCCCCu
#define ONE 0x3F800000u

static void *d3d;
static void *dev;
static HWND window;

/* 答えと、書かれた番地の種類: NULL 0・書かれた 1・書かれない 2。 */
static void made_line(const char *name, DWORD hr, DWORD made) {
    DWORD kind = made == 0 ? 0u : (made == UNTOUCHED ? 2u : 1u);
    d3d_words(name, hr, &kind, 1);
}

/* `base` からの番地の差。書かれていなければその印、NULL なら 0xEEEEEEEE。 */
static DWORD offset(DWORD at, DWORD base) {
    return at == UNTOUCHED ? at : (at == 0 ? 0xEEEEEEEEu : at - base);
}

static void *texture(DWORD w, DWORD h, DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = NULL;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, levels, usage, format, pool, (DWORD)&made);
    return made;
}

static void *image(DWORD w, DWORD h, DWORD format) {
    void *made = NULL;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, w, h, format, (DWORD)&made);
    return made;
}

/* 段 0 の Lock の先頭の番地。 */
static DWORD texture_base(void *tex) {
    DWORD locked[2] = {0, 0};
    SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, 0);
    SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
    return locked[1];
}

static DWORD surface_base(void *surface) {
    DWORD locked[2] = {0, 0};
    SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0);
    SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    return locked[1];
}

static const DWORD lock_flags[] = {0, 0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x100, 0x800, 0x810, 0x1000, 0x1010, 0x2000, 0x2010, 0x3000, 0x2800, 0x4000, 0x8000, 0x8010, 0xA000, 0x10000, 0x80000000u};
#define FLAGS (sizeof lock_flags / sizeof lock_flags[0])

static void texture_flags(const char *name, DWORD usage, DWORD pool) {
    void *tex = texture(8, 8, 1, usage, D3DFMT_A8R8G8B8, pool);
    DWORD i, base;
    if (tex == NULL) {
        line(name, 0);
        return;
    }
    base = texture_base(tex);
    for (i = 0; i < FLAGS; i++) {
        DWORD words[3] = {UNTOUCHED, UNTOUCHED, 0};
        DWORD hr = SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)words, 0, lock_flags[i]);
        words[1] = offset(words[1], base);
        words[2] = lock_flags[i];
        d3d_words(name, hr, words, 3);
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
    }
    SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex);
}

/* 自分の中身を持つ面 `surface` の旗ごとの Lock。面は消す。 */
static void surface_flags(const char *name, void *surface) {
    DWORD i, base;
    if (surface == NULL) {
        line(name, 0);
        return;
    }
    base = surface_base(surface);
    for (i = 0; i < FLAGS; i++) {
        DWORD words[3] = {UNTOUCHED, UNTOUCHED, 0};
        DWORD hr = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)words, 0, lock_flags[i]);
        words[1] = offset(words[1], base);
        words[2] = lock_flags[i];
        d3d_words(name, hr, words, 3);
        SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    }
    SLOT(CALL0, surface, SURFACE8_RELEASE)(surface);
}

static void buffer_flags(const char *name, DWORD index, DWORD usage, DWORD pool) {
    void *buffer = NULL;
    DWORD base = 0;
    DWORD i, hr;
    if (index) {
        hr = SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, 64, usage, 101, pool, (DWORD)&buffer);
    } else {
        hr = SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 64, usage, 0, pool, (DWORD)&buffer);
    }
    made_line(name, hr, (DWORD)buffer);
    if (hr != 0) {
        return;
    }
    SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 0, 0, (DWORD)&base, 0);
    SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
    for (i = 0; i < FLAGS; i++) {
        DWORD words[2] = {UNTOUCHED, 0};
        hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 8, 8, (DWORD)words, lock_flags[i]);
        words[0] = offset(words[0], base);
        words[1] = lock_flags[i];
        /* DISCARD は別の場所を渡してよいので、番地の差は書かない。 */
        if ((lock_flags[i] & 0x2000) != 0 && hr == 0) {
            words[0] = 1;
        }
        d3d_words(" lock", hr, words, 2);
        if (hr == 0) {
            SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
        }
    }
    {
        /* 重ねた Lock と、終わりを越える所。 */
        DWORD first = 0;
        DWORD second = UNTOUCHED;
        hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 0, 16, (DWORD)&first, 0);
        hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 16, 16, (DWORD)&second, 0);
        second = offset(second, base);
        d3d_words(" nested", hr, &second, 1);
        line(" nested.unlock", SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer));
        line(" nested.unlock", SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer));
        second = UNTOUCHED;
        hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 60, 8, (DWORD)&second, 0);
        second = offset(second, base);
        d3d_words(" tail", hr, &second, 1);
        SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
        second = UNTOUCHED;
        hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 16, 0, (DWORD)&second, 0);
        second = offset(second, base);
        d3d_words(" rest", hr, &second, 1);
        SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
    }
    d3d_release(" release", buffer);
}

static const RECT lock_rects[] = {{4, 4, 12, 12}, {4, 4, 20, 12}, {0, 0, 16, 16}, {0, 0, 17, 16}, {2, 1, 6, 6}, {5, 5, 5, 9}, {9, 9, 3, 3}, {-1, 0, 4, 4}, {0, -4, 4, 4}, {16, 0, 20, 4}, {0, 16, 4, 20}};

static void rect_locks(DWORD format) {
    void *tex = texture(16, 16, 1, 0, format, MANAGED);
    void *surface = image(16, 16, format);
    void *level = NULL;
    DWORD i, tex_base, own_base;
    line("rects", format);
    if (tex == NULL || surface == NULL) {
        return;
    }
    SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level);
    tex_base = texture_base(tex);
    own_base = surface_base(surface);
    for (i = 0; i < sizeof lock_rects / sizeof lock_rects[0]; i++) {
        DWORD words[2] = {UNTOUCHED, UNTOUCHED};
        DWORD hr = SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)words, (DWORD)&lock_rects[i], 0);
        words[1] = offset(words[1], tex_base);
        d3d_words(" texture", hr, words, 2);
        SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, 0);
        words[0] = UNTOUCHED;
        words[1] = UNTOUCHED;
        hr = SLOT(CALL3, level, SURFACE8_LOCK_RECT)(level, (DWORD)words, (DWORD)&lock_rects[i], 0);
        words[1] = offset(words[1], tex_base);
        d3d_words(" level", hr, words, 2);
        SLOT(CALL0, level, SURFACE8_UNLOCK_RECT)(level);
        words[0] = UNTOUCHED;
        words[1] = UNTOUCHED;
        hr = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)words, (DWORD)&lock_rects[i], 0);
        words[1] = offset(words[1], own_base);
        d3d_words(" surface", hr, words, 2);
        SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    }
    {
        /* 段の面とテクスチャは同じ Lock を分け合うか。 */
        DWORD words[2] = {UNTOUCHED, UNTOUCHED};
        DWORD hr = SLOT(CALL3, level, SURFACE8_LOCK_RECT)(level, (DWORD)words, 0, 0);
        line(" first", hr);
        words[0] = UNTOUCHED;
        words[1] = UNTOUCHED;
        hr = SLOT(CALL3, level, SURFACE8_LOCK_RECT)(level, (DWORD)words, 0, 0);
        words[1] = offset(words[1], tex_base);
        d3d_words(" level.again", hr, words, 2);
        words[0] = UNTOUCHED;
        words[1] = UNTOUCHED;
        hr = SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)words, 0, 0);
        words[1] = offset(words[1], tex_base);
        d3d_words(" texture.again", hr, words, 2);
        line(" level.unlock", SLOT(CALL0, level, SURFACE8_UNLOCK_RECT)(level));
        line(" level.unlock", SLOT(CALL0, level, SURFACE8_UNLOCK_RECT)(level));
    }
    SLOT(CALL0, level, SURFACE8_RELEASE)(level);
    SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex);
    SLOT(CALL0, surface, SURFACE8_RELEASE)(surface);
}

/* 面の `count` 語の大きさと Lock の行の幅。 */
static void surface_line(DWORD hr, void *surface) {
    DWORD words[10];
    DWORD locked[2] = {UNTOUCHED, UNTOUCHED};
    if (hr != 0) {
        made_line("  no", hr, (DWORD)surface);
        return;
    }
    d3d_fill(words, 10, UNTOUCHED);
    SLOT(CALL1, surface, SURFACE8_GET_DESC)(surface, (DWORD)words);
    words[8] = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0);
    words[9] = locked[0];
    SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    d3d_words("  desc", hr, words, 10);
    SLOT(CALL0, surface, SURFACE8_RELEASE)(surface);
}

static void surface_forms(void) {
    static const DWORD forms[] = {20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 40, 41, 50, 51, 52, 60, 61, 62, 63, 64, 65, 67, 0x31545844, 0x32545844, 0x33545844, 0x34545844, 0x35545844, 0x32595559, 0x59565955, 70, 71, 73, 75, 77, 79, 80, 100, 101, 0};
    static const DWORD sizes[][2] = {{0, 8}, {8, 0}, {1, 1}, {10, 6}, {3000, 2}, {17000, 1}};
    DWORD i, k;
    void *made;
    DWORD hr;
    for (i = 0; i < sizeof forms / sizeof forms[0]; i++) {
        line("image", forms[i]);
        made = (void *)UNTOUCHED;
        hr = SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 16, 8, forms[i], (DWORD)&made);
        surface_line(hr, made);
        line("render", forms[i]);
        for (k = 0; k < 4; k++) {
            /* 標本の数 0 と 2、Lock できるか。 */
            made = (void *)UNTOUCHED;
            hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, 16, 8, forms[i], k & 2, k & 1, (DWORD)&made);
            surface_line(hr, made);
        }
        line("depth", forms[i]);
        for (k = 0; k < 2; k++) {
            made = (void *)UNTOUCHED;
            hr = SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, 16, 8, forms[i], 2 * k, (DWORD)&made);
            surface_line(hr, made);
        }
    }
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        d3d_words("size", 0, sizes[i], 2);
        made = (void *)UNTOUCHED;
        hr = SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, sizes[i][0], sizes[i][1], D3DFMT_X8R8G8B8, (DWORD)&made);
        surface_line(hr, made);
        made = (void *)UNTOUCHED;
        hr = SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, sizes[i][0], sizes[i][1], 0x31545844, (DWORD)&made);
        surface_line(hr, made);
        made = (void *)UNTOUCHED;
        hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, sizes[i][0], sizes[i][1], D3DFMT_X8R8G8B8, 0, 0, (DWORD)&made);
        surface_line(hr, made);
        made = (void *)UNTOUCHED;
        hr = SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, sizes[i][0], sizes[i][1], 80, 0, (DWORD)&made);
        surface_line(hr, made);
    }
}

/* 形式ごとの描く先の Clear の値。 */
static void clears(void) {
    static const DWORD forms[] = {21, 22, 23, 24, 25, 26};
    static const DWORD colors[] = {0x00000000u, 0xFFFFFFFFu, 0x80102030u, 0x7F7F7F7Fu, 0x80808080u, 0x04040404u, 0x03050608u, 0xFBFCFDFEu, 0x00FF00FFu, 0xC8C9CACBu};
    DWORD i, k;
    void *back = NULL;
    void *depth = NULL;
    SLOT(CALL1, dev, DEVICE8_GET_RENDER_TARGET)(dev, (DWORD)&back);
    SLOT(CALL1, dev, DEVICE8_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&depth);
    for (i = 0; i < sizeof forms / sizeof forms[0]; i++) {
        void *made = NULL;
        DWORD got[10];
        DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, 8, 8, forms[i], 0, 1, (DWORD)&made);
        line("clear.format", forms[i]);
        if (hr != 0) {
            line(" none", hr);
            continue;
        }
        line(" set", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)made, 0));
        for (k = 0; k < 10; k++) {
            DWORD locked[2] = {0, 0};
            SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, 1, colors[k], ONE, 0);
            hr = SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0x10);
            got[k] = hr == 0 ? *(DWORD *)locked[1] : hr;
            SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
        }
        d3d_words(" pixels", 0, got, 10);
        SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)back, (DWORD)depth);
        SLOT(CALL0, made, SURFACE8_RELEASE)(made);
    }
    {
        /* ビューポートは Clear を狭める。テクスチャの段も描く先になる。 */
        static const DWORD view[6] = {2, 1, 4, 3, 0, ONE};
        static const RECT rects[1] = {{0, 0, 3, 8}};
        void *tex = texture(8, 8, 1, 1, D3DFMT_X8R8G8B8, DEFAULT);
        void *level = NULL;
        void *memory = image(8, 8, D3DFMT_X8R8G8B8);
        DWORD locked[2] = {0, 0};
        DWORD y;
        SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level);
        line("clear.texture", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)level, 0));
        line("clear.texture.refs", d3d8_count(tex));
        SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, 1, 0xFF111111u, ONE, 0);
        SLOT(CALL1, dev, DEVICE8_SET_VIEWPORT)(dev, (DWORD)view);
        line("clear.view", SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, 1, 0xFF222222u, ONE, 0));
        line("clear.view.rect", SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 1, (DWORD)rects, 1, 0xFF333333u, ONE, 0));
        line("clear.copy", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)level, 0, 0, (DWORD)memory, 0));
        SLOT(CALL3, memory, SURFACE8_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
        for (y = 0; y < 8; y++) {
            d3d_words(" row", y, (DWORD *)(locked[1] + y * locked[0]), 8);
        }
        SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory);
        SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)back, (DWORD)depth);
        SLOT(CALL0, level, SURFACE8_RELEASE)(level);
        d3d_release("clear.texture.release", tex);
        SLOT(CALL0, memory, SURFACE8_RELEASE)(memory);
    }
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
    if (depth != NULL) {
        SLOT(CALL0, depth, SURFACE8_RELEASE)(depth);
    }
}

/* テクスチャの `level` 段の矩形を `flags` で Lock し、段の全てを `value` で埋める。 */
static void fill(void *tex, DWORD level, const RECT *rect, DWORD flags, DWORD value) {
    DWORD whole[2] = {0, 0};
    DWORD size = 8u >> level;
    DWORD x, y;
    if (SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, level, (DWORD)whole, (DWORD)rect, flags) != 0) {
        put("fill: failed\r\n");
        return;
    }
    if (rect != NULL) {
        whole[1] -= (DWORD)rect->top * whole[0] + 4 * (DWORD)rect->left;
    }
    for (y = 0; y < size; y++) {
        for (x = 0; x < size; x++) {
            *(DWORD *)(whole[1] + y * whole[0] + 4 * x) = value;
        }
    }
    SLOT(CALL1, tex, TEXTURE8_UNLOCK_RECT)(tex, level);
}

/* 写した後の、段ごとの下位の 1 桁を並べる。 */
static void updated(const char *name, void *from, void *into) {
    DWORD level;
    line(name, SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)into));
    for (level = 0; level < 2; level++) {
        DWORD size = 8u >> level;
        DWORD locked[2] = {0, 0};
        DWORD rows[8];
        DWORD x, y;
        void *surface = NULL;
        void *memory = image(size, size, D3DFMT_A8R8G8B8);
        SLOT(CALL2, into, TEXTURE8_GET_SURFACE_LEVEL)(into, level, (DWORD)&surface);
        SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)surface, 0, 0, (DWORD)memory, 0);
        SLOT(CALL3, memory, SURFACE8_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
        for (y = 0; y < size; y++) {
            rows[y] = 0;
            for (x = 0; x < size; x++) {
                rows[y] = (rows[y] << 4) | (*(DWORD *)(locked[1] + y * locked[0] + 4 * x) & 0xF);
            }
        }
        SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory);
        d3d_words(" level", level, rows, size);
        SLOT(CALL0, memory, SURFACE8_RELEASE)(memory);
        SLOT(CALL0, surface, SURFACE8_RELEASE)(surface);
    }
}

static void partial_updates(void) {
    static const RECT a = {2, 2, 4, 4};
    static const RECT b = {5, 1, 7, 6};
    static const RECT odd = {1, 1, 4, 4};
    void *from = texture(8, 8, 2, 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    void *into = texture(8, 8, 2, 0, D3DFMT_A8R8G8B8, DEFAULT);
    void *smaller = texture(4, 4, 1, 0, D3DFMT_A8R8G8B8, DEFAULT);
    void *longer = texture(8, 8, 4, 0, D3DFMT_A8R8G8B8, DEFAULT);
    DWORD i;
    fill(from, 0, NULL, 0, 1);
    fill(from, 1, NULL, 0, 1);
    updated("update.first", from, into);
    fill(from, 0, NULL, 0x10, 2);
    updated("update.readonly", from, into);
    fill(from, 0, NULL, 0x8000, 3);
    updated("update.nodirty", from, into);
    fill(from, 0, &a, 0, 4);
    updated("update.rect", from, into);
    fill(from, 0, &a, 0, 5);
    fill(from, 0, &b, 0, 5);
    updated("update.two", from, into);
    fill(from, 1, NULL, 0, 6);
    updated("update.level1", from, into);
    fill(from, 0, &odd, 0, 7);
    updated("update.odd", from, into);
    fill(from, 0, NULL, 0x8000, 8);
    fill(from, 1, NULL, 0x8000, 8);
    SLOT(CALL1, from, TEXTURE8_ADD_DIRTY_RECT)(from, (DWORD)&b);
    updated("update.added", from, into);
    updated("update.clean", from, into);
    fill(from, 0, NULL, 0x8000, 9);
    for (i = 0; i < 7; i++) {
        RECT one;
        one.left = (LONG)i;
        one.top = (LONG)i;
        one.right = (LONG)i + 1;
        one.bottom = (LONG)i + 1;
        SLOT(CALL1, from, TEXTURE8_ADD_DIRTY_RECT)(from, (DWORD)&one);
        if (i == 5) {
            updated("update.six", from, into);
            fill(from, 0, NULL, 0x8000, 10);
            for (one.left = 0; one.left < 7; one.left++) {
                RECT each;
                each.left = one.left;
                each.top = one.left;
                each.right = one.left + 1;
                each.bottom = one.left + 1;
                SLOT(CALL1, from, TEXTURE8_ADD_DIRTY_RECT)(from, (DWORD)&each);
            }
            updated("update.seven", from, into);
        }
    }
    updated("update.after", from, into);
    fill(from, 0, NULL, 0x8000, 11);
    SLOT(CALL1, from, TEXTURE8_ADD_DIRTY_RECT)(from, 0);
    updated("update.null", from, into);
    /* 段の数の違う写し先。 */
    fill(from, 0, NULL, 0, 12);
    line("update.longer", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)longer));
    line("update.smaller.clean", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)smaller));
    SLOT(CALL0, from, TEXTURE8_RELEASE)(from);
    SLOT(CALL0, into, TEXTURE8_RELEASE)(into);
    SLOT(CALL0, smaller, TEXTURE8_RELEASE)(smaller);
    SLOT(CALL0, longer, TEXTURE8_RELEASE)(longer);
}

static void boxes(void) {
    static const DWORD cases[][6] = {
        /* 幅・高さ・奥行・段・使い道・置き場所。 */
        {16, 8, 4, 1, 0, DEFAULT}, {16, 8, 4, 1, DYNAMIC, DEFAULT}, {16, 8, 4, 1, 0, SYSTEMMEM}, {16, 8, 4, 1, 0, 3}, {16, 8, 4, 1, DYNAMIC, MANAGED}, {16, 8, 4, 6, 0, MANAGED}, {0, 8, 4, 1, 0, MANAGED}, {16, 8, 0, 1, 0, MANAGED}, {2049, 1, 1, 1, 0, MANAGED}, {10, 6, 3, 0, 0, MANAGED}, {16, 8, 4, 1, 1, DEFAULT},
    };
    static const DWORD cubes[][4] = {
        /* 一辺・段・使い道・置き場所。 */
        {16, 1, 0, DEFAULT}, {16, 1, DYNAMIC, DEFAULT}, {16, 1, 1, DEFAULT}, {16, 1, 0, SYSTEMMEM}, {16, 1, 0, 3}, {16, 1, 1, MANAGED}, {16, 6, 0, MANAGED}, {0, 1, 0, MANAGED}, {10, 0, 0, MANAGED},
    };
    static const DWORD inside[6] = {4, 2, 8, 6, 1, 3};
    DWORD i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        const DWORD *c = cases[i];
        void *made = (void *)UNTOUCHED;
        DWORD words[8];
        DWORD hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, c[0], c[1], c[2], c[3], c[4], D3DFMT_A8R8G8B8, c[5], (DWORD)&made);
        made_line("volume", hr, (DWORD)made);
        if (hr != 0) {
            continue;
        }
        line(" levels", SLOT(CALL0, made, VOLUMETEXTURE8_GET_LEVEL_COUNT)(made));
        hr = SLOT(CALL2, made, VOLUMETEXTURE8_GET_LEVEL_DESC)(made, 0, (DWORD)words);
        d3d_words(" desc", hr, words, 8);
        d3d_fill(words, 3, UNTOUCHED);
        hr = SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, 0, (DWORD)words, 0, 0);
        {
            DWORD base = words[2];
            DWORD again[3] = {UNTOUCHED, UNTOUCHED, UNTOUCHED};
            DWORD second;
            words[2] = base == 0 ? 0 : (base == UNTOUCHED ? 2 : 1);
            d3d_words(" lock", hr, words, 3);
            second = SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, 0, (DWORD)again, 0, 0);
            again[2] = offset(again[2], base);
            d3d_words(" lock.again", second, again, 3);
            line(" unlock", SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, 0));
            line(" unlock", SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, 0));
            if (hr == 0) {
                d3d_fill(again, 3, UNTOUCHED);
                hr = SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, 0, (DWORD)again, (DWORD)inside, 0);
                again[2] = offset(again[2], base);
                d3d_words(" box", hr, again, 3);
                SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, 0);
            }
        }
        line(" dirty", SLOT(CALL1, made, VOLUMETEXTURE8_ADD_DIRTY_BOX)(made, (DWORD)inside));
        line(" dirty.null", SLOT(CALL1, made, VOLUMETEXTURE8_ADD_DIRTY_BOX)(made, 0));
        {
            void *level = (void *)UNTOUCHED;
            void *other = NULL;
            hr = SLOT(CALL2, made, VOLUMETEXTURE8_GET_VOLUME_LEVEL)(made, 0, (DWORD)&level);
            line(" level", hr);
            hr = SLOT(CALL2, level, VOLUME8_GET_CONTAINER)(level, (DWORD)IID8_VOLUME_TEXTURE, (DWORD)&other);
            line(" container", hr);
            line(" container.same", other == made);
            if (hr == 0) {
                SLOT(CALL0, other, VOLUMETEXTURE8_RELEASE)(other);
            }
            d3d8_query(" query.volume", level, IID8_VOLUME);
            d3d8_query(" query.unknown", level, IID8_UNKNOWN);
            d3d8_query(" query.resource", level, IID8_RESOURCE);
            d3d_fill(words, 3, UNTOUCHED);
            hr = SLOT(CALL3, level, VOLUME8_LOCK_BOX)(level, (DWORD)words, 0, 0);
            words[2] = words[2] == 0 ? 0 : (words[2] == UNTOUCHED ? 2 : 1);
            d3d_words(" level.lock", hr, words, 3);
            line(" level.unlock", SLOT(CALL0, level, VOLUME8_UNLOCK_BOX)(level));
            line(" level.unlock", SLOT(CALL0, level, VOLUME8_UNLOCK_BOX)(level));
            SLOT(CALL0, level, VOLUME8_RELEASE)(level);
        }
        d3d_release(" release", made);
    }
    for (i = 0; i < sizeof cubes / sizeof cubes[0]; i++) {
        const DWORD *c = cubes[i];
        void *made = (void *)UNTOUCHED;
        DWORD words[2] = {UNTOUCHED, UNTOUCHED};
        DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, c[0], c[1], c[2], D3DFMT_A8R8G8B8, c[3], (DWORD)&made);
        made_line("cube", hr, (DWORD)made);
        if (hr != 0) {
            continue;
        }
        line(" levels", SLOT(CALL0, made, CUBETEXTURE8_GET_LEVEL_COUNT)(made));
        hr = SLOT(CALL5, made, CUBETEXTURE8_LOCK_RECT)(made, 1, 0, (DWORD)words, 0, 0);
        words[1] = words[1] == 0 ? 0 : (words[1] == UNTOUCHED ? 2 : 1);
        d3d_words(" lock", hr, words, 2);
        line(" unlock", SLOT(CALL2, made, CUBETEXTURE8_UNLOCK_RECT)(made, 1, 0));
        line(" dirty", SLOT(CALL2, made, CUBETEXTURE8_ADD_DIRTY_RECT)(made, 1, 0));
        line(" dirty6", SLOT(CALL2, made, CUBETEXTURE8_ADD_DIRTY_RECT)(made, 6, 0));
        {
            void *level = (void *)UNTOUCHED;
            hr = SLOT(CALL3, made, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(made, 6, 0, (DWORD)&level);
            made_line(" face6", hr, (DWORD)level);
            level = (void *)UNTOUCHED;
            hr = SLOT(CALL3, made, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(made, 0, 9, (DWORD)&level);
            made_line(" level9", hr, (DWORD)level);
            if (hr == 0) {
                SLOT(CALL0, level, SURFACE8_RELEASE)(level);
            }
        }
        d3d_release(" release", made);
    }
}

/* 置き場所と使い道と資源の種類ごとの、使い道の旗の答え。 */
static void usages(void) {
    static const DWORD flags[] = {0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x208, 0x400, 0x800, 0x1000, 0x80000000u};
    DWORD i, pool;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        DWORD got[9];
        for (pool = 0; pool < 3; pool++) {
            void *made = NULL;
            got[3 * pool] = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, flags[i], D3DFMT_A8R8G8B8, pool, (DWORD)&made);
            if (made != NULL) {
                SLOT(CALL0, made, TEXTURE8_RELEASE)(made);
                made = NULL;
            }
            got[3 * pool + 1] = SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 64, flags[i], 0, pool, (DWORD)&made);
            if (made != NULL) {
                SLOT(CALL0, made, VERTEXBUFFER8_RELEASE)(made);
                made = NULL;
            }
            got[3 * pool + 2] = SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, 64, flags[i], 101, pool, (DWORD)&made);
            if (made != NULL) {
                SLOT(CALL0, made, INDEXBUFFER8_RELEASE)(made);
            }
        }
        d3d_words("usage", flags[i], got, 9);
    }
}

/* 私有のデータと優先の度合い。種類ごとに、据える・置き換える・取り出す。 */
static void privates(const char *name, void *object) {
    static const DWORD key[4] = {9, 8, 7, 6};
    static const DWORD data[2] = {0xAAAAAAAAu, 0xBBBBBBBBu};
    DWORD got[2] = {UNTOUCHED, UNTOUCHED};
    DWORD size = 8;
    DWORD words[8];
    words[0] = SLOT(CALL4, object, TEXTURE8_SET_PRIVATE_DATA)(object, (DWORD)key, (DWORD)data, 8, 0);
    words[1] = SLOT(CALL4, object, TEXTURE8_SET_PRIVATE_DATA)(object, (DWORD)key, (DWORD)(data + 1), 4, 0);
    words[2] = SLOT(CALL3, object, TEXTURE8_GET_PRIVATE_DATA)(object, (DWORD)key, (DWORD)got, (DWORD)&size);
    words[3] = size;
    words[4] = got[0];
    words[5] = got[1];
    words[6] = SLOT(CALL4, object, TEXTURE8_SET_PRIVATE_DATA)(object, (DWORD)key, (DWORD)data, 0, 0);
    size = 8;
    words[7] = SLOT(CALL3, object, TEXTURE8_GET_PRIVATE_DATA)(object, (DWORD)key, (DWORD)got, (DWORD)&size);
    d3d_words(name, size, words, 8);
}

static void all_privates(void) {
    void *made = NULL;
    void *tex = texture(8, 8, 1, 0, D3DFMT_A8R8G8B8, MANAGED);
    privates("private.texture", tex);
    SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&made);
    privates("private.level", made);
    SLOT(CALL0, made, SURFACE8_RELEASE)(made);
    SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex);
    made = image(8, 8, D3DFMT_A8R8G8B8);
    privates("private.surface", made);
    SLOT(CALL0, made, SURFACE8_RELEASE)(made);
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 64, 0, 0, MANAGED, (DWORD)&made);
    privates("private.vertices", made);
    line("priority", SLOT(CALL1, made, VERTEXBUFFER8_SET_PRIORITY)(made, 7));
    line("priority", SLOT(CALL0, made, VERTEXBUFFER8_GET_PRIORITY)(made));
    SLOT(CALL0, made, VERTEXBUFFER8_RELEASE)(made);
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 64, 0, 0, DEFAULT, (DWORD)&made);
    line("priority.default", SLOT(CALL1, made, VERTEXBUFFER8_SET_PRIORITY)(made, 7));
    line("priority.default", SLOT(CALL0, made, VERTEXBUFFER8_GET_PRIORITY)(made));
    SLOT(CALL0, made, VERTEXBUFFER8_RELEASE)(made);
    tex = texture(8, 8, 0, 0, D3DFMT_A8R8G8B8, DEFAULT);
    line("lod.default", SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 2));
    line("lod.default", SLOT(CALL0, tex, TEXTURE8_GET_LOD)(tex));
    SLOT(CALL0, tex, TEXTURE8_RELEASE)(tex);
}

static void present_words(DWORD *words) {
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 64;
    words[1] = 48;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
}

/* 語 `at` を `value` に変えたスワップチェーン。 */
static void chain_with(DWORD at, DWORD value, DWORD at2, DWORD value2) {
    DWORD words[PRESENT8_WORDS];
    void *chain = (void *)UNTOUCHED;
    DWORD hr, i;
    present_words(words);
    words[at] = value;
    words[at2] = value2;
    hr = SLOT(CALL2, dev, DEVICE8_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&chain);
    made_line("chain", hr, (DWORD)chain);
    words[6] = (HWND)words[6] == window;
    d3d_words(" words", 0, words, PRESENT8_WORDS);
    if (hr != 0) {
        return;
    }
    for (i = 0; i < 4; i++) {
        void *back = (void *)UNTOUCHED;
        DWORD desc[8];
        hr = SLOT(CALL3, chain, SWAPCHAIN8_GET_BACK_BUFFER)(chain, i, 0, (DWORD)&back);
        if (hr != 0) {
            made_line(" back", hr, (DWORD)back);
            continue;
        }
        SLOT(CALL1, back, SURFACE8_GET_DESC)(back, (DWORD)desc);
        d3d_words(" back", hr, desc, 8);
        SLOT(CALL0, back, SURFACE8_RELEASE)(back);
    }
    d3d_release(" release", chain);
}

static void chains(void) {
    DWORD i;
    for (i = 0; i <= 5; i++) {
        chain_with(5, i, 3, 1);
        chain_with(5, i, 3, 2);
    }
    chain_with(3, 0, 5, 1);
    chain_with(3, 4, 5, 1);
    chain_with(0, 0, 1, 0);
    chain_with(2, 0, 5, 1);
    chain_with(2, 21, 5, 1);
    chain_with(2, 23, 5, 1);
    chain_with(8, 1, 9, 80);
    chain_with(10, 1, 5, 1);
    chain_with(12, 1, 5, 1);
    chain_with(4, 2, 5, 1);
    line("dev.refs", d3d8_count(dev));
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    DWORD words[PRESENT8_WORDS];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8lock: start\r\n");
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
    wc.class_name = "SakeD3d8lock";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d8lock", "d3d8lock", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    present_words(words);
    if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev) != 0) {
        ExitProcess(1);
    }
    texture_flags("flags.managed", 0, MANAGED);
    texture_flags("flags.system", 0, SYSTEMMEM);
    texture_flags("flags.dynamic", DYNAMIC, DEFAULT);
    surface_flags("flags.image", image(8, 8, D3DFMT_A8R8G8B8));
    {
        void *target = NULL;
        SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, 8, 8, D3DFMT_A8R8G8B8, 0, 1, (DWORD)&target);
        surface_flags("flags.target", target);
    }
    buffer_flags("buffer.dynamic", 0, DYNAMIC | 8, DEFAULT);
    buffer_flags("buffer.default", 0, 0, DEFAULT);
    buffer_flags("buffer.managed", 0, 0, MANAGED);
    buffer_flags("buffer.system", 0, DYNAMIC, SYSTEMMEM);
    buffer_flags("indices.dynamic", 1, DYNAMIC | 8, DEFAULT);
    buffer_flags("indices.managed", 1, 0, MANAGED);
    rect_locks(D3DFMT_A8R8G8B8);
    rect_locks(23);
    rect_locks(0x31545844);
    surface_forms();
    clears();
    usages();
    all_privates();
    chains();
    boxes();
    partial_updates();
    d3d_release("dev.release", dev);
    d3d_release("d3d.release", d3d);
    put("d3d8lock: end\r\n");
    ExitProcess(42);
}
