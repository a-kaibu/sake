/*
 * Direct3D 8 の装置と資源の縦断シナリオ (d3d8)。CreateDevice (窓・D3DPRESENT_PARAMETERS の組・振る舞いの旗)、裏の面と描く先、
 * 深度の面、テクスチャ・立方体・立体のテクスチャと段の面の Lock、頂点と番号のバッファ、面 (CreateImageSurface・
 * CreateRenderTarget・CreateDepthStencilSurface)、CopyRects、Clear、Present、Reset、追加のスワップチェーンを呼ぶ。
 *
 * 参照の数、書かれた構造体、Lock の行の幅と中身、CopyRects で読んだ Clear の色を書く。番地とハンドルは書かず、同じかだけを書く。
 */
#include "out.h"
#include "d3d8.h"

#define DEFAULT 0u
#define MANAGED 1u
#define SYSTEMMEM 2u
#define UNTOUCHED ((void *)0xCCCCCCCCu)

static void *d3d;
static void *dev;
static HWND window;

/* 書かれた番地: NULL 0・書かれた 1・書かれない 2。 */
static DWORD written(const void *made) {
    return made == NULL ? 0u : (made == UNTOUCHED ? 2u : 1u);
}

/* 答えと、書かれた番地の種類。 */
static void made_line(const char *name, DWORD hr, const void *made) {
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(written(made));
    put("\r\n");
}

/* x87 の制御語を既定 (倍精度) に戻す。 */
static void float_usual(void) {
    static const unsigned short control = 0x027F;
    __asm__ volatile("fldcw %0" : : "m"(control));
}

static void float_control(const char *name) {
    unsigned short control = 0;
    __asm__ volatile("fnstcw %0" : "=m"(control));
    line(name, control);
}

static void surface_desc(const char *name, void *surface) {
    DWORD words[9];
    DWORD hr;
    d3d_fill(words, 9, 0xCCCCCCCCu);
    hr = SLOT(CALL1, surface, SURFACE8_GET_DESC)(surface, (DWORD)words);
    d3d_words(name, hr, words, 9);
}

/* 0xCCCCCCCC で埋めた D3DLOCKED_RECT の、行の幅と番地の種類。 */
static DWORD *locked_line(const char *name, DWORD hr, const DWORD *locked) {
    put(name);
    put("=");
    put_hex(hr);
    put(" pitch=");
    put_hex(locked[0]);
    put(" bits=");
    put_hex(written((void *)locked[1]));
    put("\r\n");
    return hr == 0 ? (DWORD *)locked[1] : NULL;
}

static DWORD *lock_surface(const char *name, void *surface, const RECT *rect, DWORD flags, DWORD *pitch) {
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, (DWORD)rect, flags);
    *pitch = locked[0];
    return locked_line(name, hr, locked);
}

static DWORD *lock_texture(const char *name, void *texture, DWORD level, const RECT *rect, DWORD flags, DWORD *pitch) {
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, level, (DWORD)locked, (DWORD)rect, flags);
    *pitch = locked[0];
    return locked_line(name, hr, locked);
}

static void unlock_texture(const char *name, void *texture, DWORD level) {
    line(name, SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, level));
}

static void *texture(const char *name, DWORD w, DWORD h, DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, levels, usage, format, pool, (DWORD)&made);
    DWORD level, count;
    made_line(name, hr, made);
    if (hr != 0) {
        return NULL;
    }
    count = SLOT(CALL0, made, TEXTURE8_GET_LEVEL_COUNT)(made);
    line(" levels", count);
    line(" type", SLOT(CALL0, made, TEXTURE8_GET_TYPE)(made));
    line(" refs", d3d8_count(made));
    line(" dev", d3d8_count(dev));
    for (level = 0; level <= count; level++) {
        DWORD words[9];
        d3d_fill(words, 9, 0xCCCCCCCCu);
        hr = SLOT(CALL2, made, TEXTURE8_GET_LEVEL_DESC)(made, level, (DWORD)words);
        d3d_words(" level", hr, words, 9);
    }
    return made;
}

/* 形式と置き場所ごとの、作れるか・段の大きさ・Lock の行の幅。 */
static void texture_form(DWORD w, DWORD h, DWORD usage, DWORD format, DWORD pool) {
    void *made = UNTOUCHED;
    DWORD words[8];
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, 1, usage, format, pool, (DWORD)&made);
    put("form.");
    put_hex(format);
    put(" ");
    put_hex(usage);
    put(" ");
    put_hex(pool);
    put(" ");
    put_hex(w);
    made_line("", hr, made);
    if (hr != 0) {
        return;
    }
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL2, made, TEXTURE8_GET_LEVEL_DESC)(made, 0, (DWORD)words);
    d3d_words(" desc", hr, words, 8);
    hr = SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, 0, (DWORD)locked, 0, 0);
    locked_line(" lock", hr, locked);
    SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, 0);
    SLOT(CALL0, made, TEXTURE8_RELEASE)(made);
}

static void clear(const char *name, DWORD count, const RECT *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil) {
    line(name, SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, count, (DWORD)rects, flags, color, z, stencil));
}

/* 描く先を SYSTEMMEM の面に写し、四隅と中の画素を書く。 */
static void pixels(const char *name, void *target, void *memory) {
    static const DWORD at[5][2] = {{0, 0}, {319, 0}, {0, 239}, {319, 239}, {160, 120}};
    DWORD got[5];
    DWORD locked[2] = {0, 0};
    DWORD i, hr;
    line(name, SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)target, 0, 0, (DWORD)memory, 0));
    hr = SLOT(CALL3, memory, SURFACE8_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 5; i++) {
        got[i] = hr == 0 ? *(DWORD *)(locked[1] + at[i][1] * locked[0] + 4 * at[i][0]) : 0;
    }
    SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory);
    d3d_words(" pixels", hr, got, 5);
}

static void vertex_buffer(const char *name, DWORD length, DWORD usage, DWORD fvf, DWORD pool) {
    void *made = UNTOUCHED;
    DWORD words[7];
    DWORD *data = NULL;
    DWORD *again = NULL;
    DWORD i;
    DWORD hr = SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, length, usage, fvf, pool, (DWORD)&made);
    made_line(name, hr, made);
    if (hr != 0) {
        return;
    }
    d3d_fill(words, 7, 0xCCCCCCCCu);
    hr = SLOT(CALL1, made, VERTEXBUFFER8_GET_DESC)(made, (DWORD)words);
    d3d_words(" desc", hr, words, 7);
    line(" type", SLOT(CALL0, made, VERTEXBUFFER8_GET_TYPE)(made));
    line(" lock", SLOT(CALL4, made, VERTEXBUFFER8_LOCK)(made, 0, length, (DWORD)&data, 0));
    for (i = 0; data != NULL && i < length / 4; i++) {
        data[i] = 0x01010101u * i;
    }
    line(" unlock", SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made));
    line(" unlock2", SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made));
    line(" relock", SLOT(CALL4, made, VERTEXBUFFER8_LOCK)(made, 8, 8, (DWORD)&again, 0));
    if (again != NULL) {
        d3d_words(" data", 0, again, 2);
    }
    SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made);
    again = UNTOUCHED;
    hr = SLOT(CALL4, made, VERTEXBUFFER8_LOCK)(made, 0, 0, (DWORD)&again, 0);
    made_line(" lock.all", hr, again);
    if (hr == 0) {
        line(" lock.all.data", again[length / 4 - 1]);
    }
    SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made);
    again = UNTOUCHED;
    hr = SLOT(CALL4, made, VERTEXBUFFER8_LOCK)(made, length, 8, (DWORD)&again, 0);
    made_line(" lock.past", hr, again);
    SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made);
    line(" refs", d3d8_count(made));
    line(" dev", d3d8_count(dev));
    d3d_release(" release", made);
}

static void index_buffer(const char *name, DWORD length, DWORD usage, DWORD format, DWORD pool) {
    void *made = UNTOUCHED;
    DWORD words[6];
    void *data = UNTOUCHED;
    DWORD hr = SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, length, usage, format, pool, (DWORD)&made);
    made_line(name, hr, made);
    if (hr != 0) {
        return;
    }
    d3d_fill(words, 6, 0xCCCCCCCCu);
    hr = SLOT(CALL1, made, INDEXBUFFER8_GET_DESC)(made, (DWORD)words);
    d3d_words(" desc", hr, words, 6);
    line(" type", SLOT(CALL0, made, INDEXBUFFER8_GET_TYPE)(made));
    hr = SLOT(CALL4, made, INDEXBUFFER8_LOCK)(made, 0, 0, (DWORD)&data, 0);
    made_line(" lock", hr, data);
    line(" unlock", SLOT(CALL0, made, INDEXBUFFER8_UNLOCK)(made));
    d3d_release(" release", made);
}

static void present_words(DWORD *words) {
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
}

/* 装置の D3DCAPS8 の、アダプターの HAL のものと違う語。 */
static void caps_differ(void *made) {
    static DWORD adapter[CAPS8_WORDS], own[CAPS8_WORDS];
    DWORD i;
    SLOT(CALL3, d3d, D3D8_GET_DEVICE_CAPS)(d3d, 0, 1, (DWORD)adapter);
    SLOT(CALL1, made, DEVICE8_GET_DEVICE_CAPS)(made, (DWORD)own);
    for (i = 0; i < CAPS8_WORDS; i++) {
        if (adapter[i] != own[i]) {
            d3d_words(" caps.differ", i, &own[i], 1);
        }
    }
}

/* 語 `at` を `value` に変えた D3DPRESENT_PARAMETERS で装置を作り、すぐ消す。 */
static void device_with(DWORD at, DWORD value, DWORD at2, DWORD value2, DWORD behavior) {
    DWORD words[PRESENT8_WORDS];
    DWORD hr;
    void *made = UNTOUCHED;
    present_words(words);
    words[at] = value;
    words[at2] = value2;
    SetLastError(1234);
    float_usual();
    hr = SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, behavior, (DWORD)words, (DWORD)&made);
    put("with.");
    put_hex(at);
    put(" ");
    put_hex(value);
    put(" ");
    put_hex(at2);
    put(" ");
    put_hex(value2);
    put(" ");
    put_hex(behavior);
    made_line("", hr, made);
    line(" error", GetLastError());
    words[6] = (HWND)words[6] == window;
    d3d_words(" words", 0, words, PRESENT8_WORDS);
    float_control(" float");
    if (hr == 0) {
        void *depth = UNTOUCHED;
        DWORD creation[4];
        caps_differ(made);
        hr = SLOT(CALL1, made, DEVICE8_GET_CREATION_PARAMETERS)(made, (DWORD)creation);
        creation[2] = (HWND)creation[2] == window;
        d3d_words(" creation", hr, creation, 4);
        hr = SLOT(CALL1, made, DEVICE8_GET_DEPTH_STENCIL_SURFACE)(made, (DWORD)&depth);
        made_line(" depth", hr, depth);
        if (hr == 0) {
            SLOT(CALL0, depth, SURFACE8_RELEASE)(depth);
        }
        d3d_release(" release", made);
    }
}

static void surfaces(void) {
    void *back = NULL;
    void *target = NULL;
    void *depth = NULL;
    void *other = NULL;
    void *memory = NULL;
    void *surface;
    DWORD words[8];
    DWORD hr, pitch;
    DWORD *bits;
    static const RECT part = {3, 5, 20, 30};
    line("back", SLOT(CALL3, dev, DEVICE8_GET_BACK_BUFFER)(dev, 0, 0, (DWORD)&back));
    surface_desc("back.desc", back);
    line("back.refs", d3d8_count(back));
    line("dev.refs", d3d8_count(dev));
    lock_surface("back.lock", back, NULL, 0, &pitch);
    other = UNTOUCHED;
    hr = SLOT(CALL3, dev, DEVICE8_GET_BACK_BUFFER)(dev, 1, 0, (DWORD)&other);
    made_line("back1", hr, other);
    d3d_release("back1.release", other);
    other = UNTOUCHED;
    hr = SLOT(CALL3, dev, DEVICE8_GET_BACK_BUFFER)(dev, 2, 0, (DWORD)&other);
    made_line("back2", hr, other);
    other = UNTOUCHED;
    hr = SLOT(CALL3, dev, DEVICE8_GET_BACK_BUFFER)(dev, 0, 1, (DWORD)&other);
    made_line("back.left", hr, other);
    if (hr == 0) {
        d3d_release("back.left.release", other);
    }
    line("target", SLOT(CALL1, dev, DEVICE8_GET_RENDER_TARGET)(dev, (DWORD)&target));
    line("target.same", target == back);
    line("target.refs", d3d8_count(target));
    line("depth", SLOT(CALL1, dev, DEVICE8_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&depth));
    surface_desc("depth.desc", depth);
    line("depth.refs", d3d8_count(depth));
    line("dev.refs", d3d8_count(dev));
    lock_surface("depth.lock", depth, NULL, 0, &pitch);
    d3d8_query("back.query.unknown", back, IID8_UNKNOWN);
    d3d8_query("back.query.surface", back, IID8_SURFACE);
    d3d8_query("back.query.resource", back, IID8_RESOURCE);
    other = UNTOUCHED;
    hr = SLOT(CALL2, back, SURFACE8_GET_CONTAINER)(back, (DWORD)IID8_DEVICE, (DWORD)&other);
    made_line("back.container.device", hr, other);
    if (hr == 0) {
        line("back.container.same", other == dev);
        d3d_release("back.container.release", other);
    }
    other = UNTOUCHED;
    hr = SLOT(CALL2, back, SURFACE8_GET_CONTAINER)(back, (DWORD)IID8_SWAP_CHAIN, (DWORD)&other);
    made_line("back.container.chain", hr, other);
    if (hr == 0) {
        line("back.container.refs", d3d8_count(other));
        d3d_release("back.container.release", other);
    }
    other = UNTOUCHED;
    hr = SLOT(CALL1, back, SURFACE8_GET_DEVICE)(back, (DWORD)&other);
    made_line("back.device", hr, other);
    line("back.device.same", other == dev);
    d3d_release("back.device.release", other);

    line("memory", SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 320, 240, D3DFMT_X8R8G8B8, (DWORD)&memory));
    surface_desc("memory.desc", memory);
    line("memory.refs", d3d8_count(memory));
    line("dev.refs", d3d8_count(dev));
    other = UNTOUCHED;
    hr = SLOT(CALL2, memory, SURFACE8_GET_CONTAINER)(memory, (DWORD)IID8_DEVICE, (DWORD)&other);
    made_line("memory.container", hr, other);
    if (hr == 0) {
        d3d_release("memory.container.release", other);
    }
    bits = lock_surface("memory.lock", memory, &part, 0, &pitch);
    if (bits != NULL) {
        bits[0] = 0x12345678u;
    }
    lock_surface("memory.lock2", memory, NULL, 0, &pitch);
    line("memory.unlock", SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory));
    line("memory.unlock2", SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory));
    bits = lock_surface("memory.lock3", memory, NULL, 0x10, &pitch);
    line("memory.kept", bits != NULL ? bits[5 * (pitch / 4) + 3] : 0);
    line("memory.unlock", SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory));

    clear("clear.color", 0, NULL, 1, 0x002D32AAu, 0x3F800000u, 0);
    pixels("read", target, memory);
    clear("clear.both", 0, NULL, 3, 0xFF102030u, 0x3F800000u, 0);
    pixels("read", target, memory);
    {
        static const RECT rects[2] = {{0, 0, 10, 10}, {150, 100, 200, 150}};
        static const RECT outside[1] = {{-5, -5, 5, 500}};
        static const RECT backward[1] = {{200, 200, 100, 100}};
        clear("clear.rects", 2, rects, 1, 0xFF8040C0u, 0, 0);
        pixels("read", target, memory);
        clear("clear.outside", 1, outside, 1, 0x11223344u, 0, 0);
        pixels("read", target, memory);
        clear("clear.backward", 1, backward, 1, 0x55667788u, 0, 0);
        pixels("read", target, memory);
        clear("clear.count0", 0, rects, 1, 0xFFFFFFFFu, 0, 0);
        pixels("read", target, memory);
        clear("clear.null1", 1, NULL, 1, 0xFF00FF00u, 0, 0);
        pixels("read", target, memory);
    }
    clear("clear.stencil", 0, NULL, 4, 0, 0, 0);
    clear("clear.color.stencil", 0, NULL, 5, 0xFFABCDEFu, 0, 0);
    pixels("read", target, memory);
    clear("clear.none", 0, NULL, 0, 0, 0, 0);
    clear("clear.z2", 0, NULL, 2, 0, 0x40000000u, 0);
    clear("clear.flags8", 0, NULL, 8, 0, 0, 0);
    line("scene.end", SLOT(CALL0, dev, DEVICE8_END_SCENE)(dev));
    line("scene.begin", SLOT(CALL0, dev, DEVICE8_BEGIN_SCENE)(dev));
    line("scene.begin2", SLOT(CALL0, dev, DEVICE8_BEGIN_SCENE)(dev));
    line("scene.present", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0));
    line("scene.end", SLOT(CALL0, dev, DEVICE8_END_SCENE)(dev));
    SetLastError(1234);
    line("present", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0));
    line("present.error", GetLastError());
    {
        static const RECT small = {0, 0, 100, 100};
        line("present.rect", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, (DWORD)&small, 0, 0, 0));
        line("present.dest", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, (DWORD)&small, 0, 0));
        line("present.window", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, (DWORD)window, 0));
    }

    /* 描く先と深度の面を作って据える。 */
    surface = UNTOUCHED;
    hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, 64, 32, D3DFMT_A8R8G8B8, 0, 1, (DWORD)&surface);
    made_line("render", hr, surface);
    surface_desc("render.desc", surface);
    lock_surface("render.lock", surface, NULL, 0, &pitch);
    line("render.unlock", SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface));
    line("render.set", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)surface, 0));
    line("render.refs", d3d8_count(surface));
    d3d_release("render.release", surface);
    other = UNTOUCHED;
    hr = SLOT(CALL1, dev, DEVICE8_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&other);
    made_line("render.depth", hr, other);
    hr = SLOT(CALL1, dev, DEVICE8_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words("render.viewport", hr, words, 6);
    clear("render.clear", 0, NULL, 1, 0x80112233u, 0, 0);
    clear("render.clear.z", 0, NULL, 3, 0xFF000000u, 0, 0);
    bits = lock_surface("render.lock", surface, NULL, 0x10, &pitch);
    line("render.pixel", bits != NULL ? bits[0] : 0);
    line("render.unlock", SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface));
    line("render.back", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)back, (DWORD)depth));
    hr = SLOT(CALL1, dev, DEVICE8_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words("back.viewport", hr, words, 6);
    line("render.null", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, 0));
    line("render.null.same", SLOT(CALL1, dev, DEVICE8_GET_RENDER_TARGET)(dev, (DWORD)&other));
    line("render.null.back", other == back);
    d3d_release("render.null.release", other);
    line("render.memory", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)memory, 0));
    line("render.back", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)back, (DWORD)depth));

    {
        static const DWORD view[6] = {8, 9, 10, 11, 0, 0x3F800000u};
        line("view.set", SLOT(CALL1, dev, DEVICE8_SET_VIEWPORT)(dev, (DWORD)view));
        line("view.depth", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, (DWORD)depth));
        hr = SLOT(CALL1, dev, DEVICE8_GET_VIEWPORT)(dev, (DWORD)words);
        d3d_words("view.kept", hr, words, 6);
        line("view.target", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, (DWORD)back, (DWORD)depth));
        hr = SLOT(CALL1, dev, DEVICE8_GET_VIEWPORT)(dev, (DWORD)words);
        d3d_words("view.whole", hr, words, 6);
    }

    surface = UNTOUCHED;
    hr = SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, 320, 240, 75, 0, (DWORD)&surface);
    made_line("stencil", hr, surface);
    surface_desc("stencil.desc", surface);
    line("stencil.set", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, (DWORD)surface));
    clear("stencil.clear", 0, NULL, 7, 0, 0x3F800000u, 3);
    line("stencil.unset", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, (DWORD)depth));
    d3d_release("stencil.release", surface);
    surface = UNTOUCHED;
    hr = SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, 100, 100, 80, 0, (DWORD)&surface);
    made_line("small", hr, surface);
    line("small.set", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, (DWORD)surface));
    line("small.unset", SLOT(CALL2, dev, DEVICE8_SET_RENDER_TARGET)(dev, 0, (DWORD)depth));
    d3d_release("small.release", surface);

    d3d_release("memory.release", memory);
    d3d_release("depth.release", depth);
    d3d_release("target.release", target);
    d3d_release("back.release", back);
    line("dev.refs", d3d8_count(dev));
}

/* 面 `surface` の `w` x `h` の画素を、番号から決まる値で埋める。 */
static void pattern(void *surface, DWORD w, DWORD h, DWORD seed) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    if (SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0) != 0) {
        put("pattern: failed\r\n");
        return;
    }
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = seed + (y << 8) + x;
        }
    }
    SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
}

static void show(const char *name, void *surface, DWORD w, DWORD h) {
    DWORD locked[2] = {0, 0};
    DWORD y;
    if (SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0x10) != 0) {
        put("show: failed\r\n");
        return;
    }
    for (y = 0; y < h; y++) {
        d3d_words(name, y, (DWORD *)(locked[1] + y * locked[0]), w);
    }
    SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
}

static void copies(void) {
    static const RECT rects[2] = {{1, 1, 3, 3}, {4, 0, 8, 2}};
    static const POINT points[2] = {{5, 5}, {0, 6}};
    static const RECT past[1] = {{6, 6, 10, 10}};
    static const RECT empty[1] = {{2, 2, 2, 4}};
    static const POINT edge[1] = {{7, 7}};
    void *a = NULL;
    void *b = NULL;
    void *c = NULL;
    void *d = NULL;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 8, 8, D3DFMT_X8R8G8B8, (DWORD)&a);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 8, 8, D3DFMT_X8R8G8B8, (DWORD)&b);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 8, 8, D3DFMT_A8R8G8B8, (DWORD)&c);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 4, 4, D3DFMT_X8R8G8B8, (DWORD)&d);
    pattern(a, 8, 8, 0xAA100000u);
    pattern(b, 8, 8, 0xBB200000u);
    pattern(d, 4, 4, 0xDD400000u);
    line("copy.points", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)rects, 2, (DWORD)b, (DWORD)points));
    show(" b", b, 8, 8);
    pattern(b, 8, 8, 0xBB200000u);
    line("copy.nopoints", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)rects, 2, (DWORD)b, 0));
    show(" b", b, 8, 8);
    line("copy.past", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)past, 1, (DWORD)b, (DWORD)points));
    line("copy.empty", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)empty, 1, (DWORD)b, 0));
    line("copy.edge", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)rects, 1, (DWORD)b, (DWORD)edge));
    line("copy.count0", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)rects, 0, (DWORD)b, 0));
    line("copy.format", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, 0, 0, (DWORD)c, 0));
    line("copy.smaller", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)d, 0, 0, (DWORD)b, 0));
    show(" b", b, 8, 8);
    line("copy.self", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)a, (DWORD)rects, 1, (DWORD)a, (DWORD)points));
    d3d_release("copy.release", a);
    d3d_release("copy.release", b);
    d3d_release("copy.release", c);
    d3d_release("copy.release", d);
}

/* テクスチャ `from` を `into` に写し、`into` の `level` 段の初めの画素を SYSTEMMEM の面で読む。 */
static void update(const char *name, void *from, void *into, DWORD level, DWORD size) {
    void *surface = NULL;
    void *memory = NULL;
    line(name, SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)into));
    SLOT(CALL2, into, TEXTURE8_GET_SURFACE_LEVEL)(into, level, (DWORD)&surface);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, size, size, D3DFMT_A8R8G8B8, (DWORD)&memory);
    if (surface != NULL && memory != NULL) {
        line(" copy", SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)surface, 0, 0, (DWORD)memory, 0));
        show(" row", memory, size, 1);
    }
    d3d_release(" release", memory);
    d3d_release(" release", surface);
}

static void updates(void) {
    void *from = NULL;
    void *into = NULL;
    void *other = NULL;
    void *surface = NULL;
    DWORD level;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 0, 0, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&from);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 0, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&into);
    for (level = 0; level < 4; level++) {
        SLOT(CALL2, from, TEXTURE8_GET_SURFACE_LEVEL)(from, level, (DWORD)&surface);
        pattern(surface, 8u >> level, 8u >> level, 0xC0000000u + (level << 20));
        SLOT(CALL0, surface, SURFACE8_RELEASE)(surface);
    }
    update("update", from, into, 0, 8);
    update("update", from, into, 2, 2);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 4, 4, 0, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&other);
    update("update.tail", from, other, 0, 4);
    d3d_release("update.release", other);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 0, 0, D3DFMT_X8R8G8B8, DEFAULT, (DWORD)&other);
    line("update.format", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)other));
    d3d_release("update.release", other);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 0, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&other);
    line("update.managed", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)other));
    line("update.from.managed", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)other, (DWORD)into));
    d3d_release("update.release", other);
    line("update.default", SLOT(CALL2, dev, DEVICE8_UPDATE_TEXTURE)(dev, (DWORD)into, (DWORD)into));
    d3d_release("update.release", into);
    d3d_release("update.release", from);
}

static void textures(void) {
    static const DWORD forms[] = {20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 41, 50, 51, 52, 60, 61, 62, 63, 65, 0x31545844, 0x33545844, 0x35545844, 0x32595559, 80, 100};
    static const RECT part = {4, 4, 12, 12};
    static const RECT past = {4, 4, 65, 12};
    void *tex, *level, *level2, *other;
    DWORD hr, i, pitch;
    DWORD *bits;
    tex = texture("managed", 64, 32, 0, 0, D3DFMT_A8R8G8B8, MANAGED);
    d3d8_query("tex.query.unknown", tex, IID8_UNKNOWN);
    d3d8_query("tex.query.resource", tex, IID8_RESOURCE);
    d3d8_query("tex.query.base", tex, IID8_BASE_TEXTURE);
    d3d8_query("tex.query.texture", tex, IID8_TEXTURE);
    d3d8_query("tex.query.cube", tex, IID8_CUBE_TEXTURE);
    line("level0", SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level));
    line("level0.again", SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level2));
    line("level0.same", level == level2);
    other = UNTOUCHED;
    hr = SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 7, (DWORD)&other);
    made_line("level7", hr, other);
    line("tex.refs", d3d8_count(tex));
    line("level.refs", d3d8_count(level));
    d3d_release("level.release", level2);
    surface_desc("level0.desc", level);
    other = UNTOUCHED;
    hr = SLOT(CALL2, level, SURFACE8_GET_CONTAINER)(level, (DWORD)IID8_TEXTURE, (DWORD)&other);
    made_line("level.container", hr, other);
    line("level.container.same", other == tex);
    d3d_release("level.container.release", other);
    d3d_release("level.release", level);
    line("tex.refs", d3d8_count(tex));
    bits = lock_texture("tex.lock", tex, 0, NULL, 0, &pitch);
    if (bits != NULL) {
        DWORD any = 0;
        for (i = 0; i < 64 * 32; i++) {
            any |= bits[i];
            bits[i] = i;
        }
        line("tex.zero", any == 0);
    }
    lock_texture("tex.lock2", tex, 0, NULL, 0, &pitch);
    unlock_texture("tex.unlock", tex, 0);
    unlock_texture("tex.unlock2", tex, 0);
    bits = lock_texture("tex.part", tex, 0, &part, 0x10, &pitch);
    line("tex.part.first", bits != NULL ? bits[0] : 0);
    unlock_texture("tex.unlock", tex, 0);
    lock_texture("tex.past", tex, 0, &past, 0, &pitch);
    unlock_texture("tex.unlock", tex, 0);
    line("tex.lod", SLOT(CALL0, tex, TEXTURE8_GET_LOD)(tex));
    line("tex.setlod", SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 2));
    line("tex.setlod", SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 100));
    line("tex.setlod", SLOT(CALL1, tex, TEXTURE8_SET_LOD)(tex, 0));
    line("tex.priority", SLOT(CALL0, tex, TEXTURE8_GET_PRIORITY)(tex));
    line("tex.setpriority", SLOT(CALL1, tex, TEXTURE8_SET_PRIORITY)(tex, 5));
    line("tex.setpriority", SLOT(CALL1, tex, TEXTURE8_SET_PRIORITY)(tex, 0));
    line("tex.preload", SLOT(CALL0, tex, TEXTURE8_PRE_LOAD)(tex));
    line("tex.dirty", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, (DWORD)&part));
    line("tex.dirty.null", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, 0));
    line("tex.dirty.past", SLOT(CALL1, tex, TEXTURE8_ADD_DIRTY_RECT)(tex, (DWORD)&past));
    other = UNTOUCHED;
    hr = SLOT(CALL1, tex, TEXTURE8_GET_DEVICE)(tex, (DWORD)&other);
    line("tex.device", hr);
    line("tex.device.same", other == dev);
    d3d_release("tex.device.release", other);
    {
        /* 私有のデータ。 */
        static const DWORD key[4] = {1, 2, 3, 4};
        static const DWORD data[3] = {0x11111111u, 0x22222222u, 0x33333333u};
        DWORD got[4];
        DWORD size = 4;
        d3d_fill(got, 4, 0xCCCCCCCCu);
        hr = SLOT(CALL3, tex, TEXTURE8_GET_PRIVATE_DATA)(tex, (DWORD)key, (DWORD)got, (DWORD)&size);
        d3d_words("private.none", hr, &size, 1);
        line("private.set", SLOT(CALL4, tex, TEXTURE8_SET_PRIVATE_DATA)(tex, (DWORD)key, (DWORD)data, 12, 0));
        size = 4;
        hr = SLOT(CALL3, tex, TEXTURE8_GET_PRIVATE_DATA)(tex, (DWORD)key, (DWORD)got, (DWORD)&size);
        d3d_words("private.small", hr, &size, 1);
        d3d_words("private.small.data", 0, got, 4);
        size = 0;
        hr = SLOT(CALL3, tex, TEXTURE8_GET_PRIVATE_DATA)(tex, (DWORD)key, 0, (DWORD)&size);
        d3d_words("private.size", hr, &size, 1);
        size = 16;
        hr = SLOT(CALL3, tex, TEXTURE8_GET_PRIVATE_DATA)(tex, (DWORD)key, (DWORD)got, (DWORD)&size);
        d3d_words("private.get", hr, &size, 1);
        d3d_words("private.data", 0, got, 4);
        line("private.free", SLOT(CALL1, tex, TEXTURE8_FREE_PRIVATE_DATA)(tex, (DWORD)key));
        line("private.free2", SLOT(CALL1, tex, TEXTURE8_FREE_PRIVATE_DATA)(tex, (DWORD)key));
    }
    d3d_release("tex.release", tex);
    line("dev.refs", d3d8_count(dev));
    tex = texture("default", 32, 32, 1, 0, D3DFMT_A8R8G8B8, DEFAULT);
    if (tex != NULL) {
        lock_texture("default.lock", tex, 0, NULL, 0, &pitch);
        d3d_release("tex.release", tex);
    }
    tex = texture("target", 32, 32, 1, 1, D3DFMT_A8R8G8B8, DEFAULT);
    if (tex != NULL) {
        lock_texture("target.lock", tex, 0, NULL, 0, &pitch);
        d3d_release("tex.release", tex);
    }
    texture("dynamic.managed", 32, 32, 1, 0x200, D3DFMT_A8R8G8B8, MANAGED);
    texture("target.managed", 32, 32, 1, 1, D3DFMT_A8R8G8B8, MANAGED);
    texture("zero", 0, 32, 1, 0, D3DFMT_A8R8G8B8, MANAGED);
    texture("toomany", 32, 32, 7, 0, D3DFMT_A8R8G8B8, MANAGED);
    texture("toolarge", 16385, 32, 1, 0, D3DFMT_A8R8G8B8, MANAGED);
    tex = texture("scratch", 16, 16, 1, 0, D3DFMT_A8R8G8B8, 3);
    if (tex != NULL) {
        d3d_release("tex.release", tex);
    }
    texture("pool4", 16, 16, 1, 0, D3DFMT_A8R8G8B8, 4);
    for (i = 0; i < sizeof forms / sizeof forms[0]; i++) {
        texture_form(16, 16, 0, forms[i], MANAGED);
        texture_form(16, 16, 0, forms[i], SYSTEMMEM);
        texture_form(16, 16, 0x200, forms[i], DEFAULT);
        texture_form(10, 6, 0, forms[i], MANAGED);
    }
    /* 立方体と立体のテクスチャ。 */
    other = UNTOUCHED;
    hr = SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 16, 0, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&other);
    made_line("cube", hr, other);
    if (hr == 0) {
        DWORD words[9];
        line("cube.levels", SLOT(CALL0, other, CUBETEXTURE8_GET_LEVEL_COUNT)(other));
        line("cube.type", SLOT(CALL0, other, CUBETEXTURE8_GET_TYPE)(other));
        d3d_fill(words, 9, 0xCCCCCCCCu);
        hr = SLOT(CALL2, other, CUBETEXTURE8_GET_LEVEL_DESC)(other, 1, (DWORD)words);
        d3d_words("cube.desc", hr, words, 9);
        for (i = 0; i < 7; i++) {
            DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
            hr = SLOT(CALL5, other, CUBETEXTURE8_LOCK_RECT)(other, i, 0, (DWORD)locked, 0, 0);
            locked_line("cube.lock", hr, locked);
            line("cube.unlock", SLOT(CALL2, other, CUBETEXTURE8_UNLOCK_RECT)(other, i, 0));
        }
        level = UNTOUCHED;
        hr = SLOT(CALL3, other, CUBETEXTURE8_GET_CUBE_MAP_SURFACE)(other, 5, 4, (DWORD)&level);
        made_line("cube.surface", hr, level);
        if (hr == 0) {
            surface_desc("cube.surface.desc", level);
            d3d_release("cube.surface.release", level);
        }
        d3d_release("cube.release", other);
    }
    other = UNTOUCHED;
    hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 16, 8, 4, 0, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&other);
    made_line("volume", hr, other);
    if (hr == 0) {
        DWORD words[9];
        DWORD box[3] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
        line("volume.levels", SLOT(CALL0, other, VOLUMETEXTURE8_GET_LEVEL_COUNT)(other));
        line("volume.type", SLOT(CALL0, other, VOLUMETEXTURE8_GET_TYPE)(other));
        d3d_fill(words, 9, 0xCCCCCCCCu);
        hr = SLOT(CALL2, other, VOLUMETEXTURE8_GET_LEVEL_DESC)(other, 0, (DWORD)words);
        d3d_words("volume.desc", hr, words, 9);
        hr = SLOT(CALL4, other, VOLUMETEXTURE8_LOCK_BOX)(other, 0, (DWORD)box, 0, 0);
        box[2] = written((void *)box[2]);
        d3d_words("volume.lock", hr, box, 3);
        line("volume.unlock", SLOT(CALL1, other, VOLUMETEXTURE8_UNLOCK_BOX)(other, 0));
        level = UNTOUCHED;
        hr = SLOT(CALL2, other, VOLUMETEXTURE8_GET_VOLUME_LEVEL)(other, 1, (DWORD)&level);
        made_line("volume.level", hr, level);
        if (hr == 0) {
            d3d_fill(words, 9, 0xCCCCCCCCu);
            hr = SLOT(CALL1, level, VOLUME8_GET_DESC)(level, (DWORD)words);
            d3d_words("volume.level.desc", hr, words, 9);
            d3d_release("volume.level.release", level);
        }
        d3d_release("volume.release", other);
    }
}

/* Reset の後の、状態と据えた物。 */
static void after_reset(void) {
    DWORD words[6];
    void *got = UNTOUCHED;
    DWORD hr = SLOT(CALL2, dev, DEVICE8_GET_RENDER_STATE)(dev, 60, (DWORD)words);
    d3d_words("after.render", hr, words, 1);
    hr = SLOT(CALL1, dev, DEVICE8_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words("after.viewport", hr, words, 6);
    hr = SLOT(CALL2, dev, DEVICE8_GET_TEXTURE)(dev, 0, (DWORD)&got);
    made_line("after.texture", hr, got);
    hr = SLOT(CALL1, dev, DEVICE8_GET_VERTEX_SHADER)(dev, (DWORD)words);
    d3d_words("after.shader", hr, words, 1);
    line("after.scene", SLOT(CALL0, dev, DEVICE8_END_SCENE)(dev));
}

static void resets(void) {
    DWORD words[PRESENT8_WORDS];
    DWORD hr;
    void *tex = NULL;
    void *back = NULL;
    void *chain = UNTOUCHED;
    present_words(words);
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&tex);
    SLOT(CALL2, dev, DEVICE8_SET_TEXTURE)(dev, 0, (DWORD)tex);
    d3d_release("reset.bound.release", tex);
    tex = NULL;
    SLOT(CALL2, dev, DEVICE8_SET_RENDER_STATE)(dev, 60, 0x12345678u);
    SLOT(CALL1, dev, DEVICE8_SET_VERTEX_SHADER)(dev, 0x142);
    SLOT(CALL0, dev, DEVICE8_BEGIN_SCENE)(dev);
    line("reset.first", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    after_reset();
    line("dev.refs", d3d8_count(dev));
    words[0] = 0;
    words[1] = 0;
    words[2] = 0;
    words[3] = 0;
    SetLastError(1234);
    hr = SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words);
    line("reset.error", GetLastError());
    words[6] = (HWND)words[6] == window;
    d3d_words("reset", hr, words, PRESENT8_WORDS);
    line("reset.level", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&tex);
    present_words(words);
    line("reset.held", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    line("reset.held.level", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    line("reset.held.present", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0));
    if (tex != NULL) {
        d3d_release("reset.held.release", tex);
    }
    line("dev.refs", d3d8_count(dev));
    line("reset.again", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    line("reset.again.level", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    words[5] = 0;
    line("reset.swap0", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    line("reset.swap0.level", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    present_words(words);
    line("reset.again", SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words));
    words[0] = 64;
    words[1] = 48;
    hr = SLOT(CALL2, dev, DEVICE8_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&chain);
    made_line("chain", hr, chain);
    if (hr == 0) {
        line("chain.refs", d3d8_count(chain));
        line("dev.refs", d3d8_count(dev));
        back = UNTOUCHED;
        hr = SLOT(CALL3, chain, SWAPCHAIN8_GET_BACK_BUFFER)(chain, 0, 0, (DWORD)&back);
        made_line("chain.back", hr, back);
        if (hr == 0) {
            surface_desc("chain.back.desc", back);
            line("chain.back.refs", d3d8_count(back));
            line("chain.refs", d3d8_count(chain));
            line("dev.refs", d3d8_count(dev));
            d3d_release("chain.back.release", back);
        }
        line("chain.present", SLOT(CALL4, chain, SWAPCHAIN8_PRESENT)(chain, 0, 0, 0, 0));
        d3d_release("chain.release", chain);
        line("dev.refs", d3d8_count(dev));
    }
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    void *other = NULL;
    DWORD words[56];
    DWORD caps[56];
    DWORD hr, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8init: start\r\n");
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
    wc.class_name = "SakeD3d8init";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeD3d8init", "d3d8init", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    present_words(words);
    words[3] = 2;
    words[8] = 1;
    words[9] = 80;
    float_control("float.before");
    SetLastError(1234);
    hr = SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev);
    line("device.error", GetLastError());
    words[6] = (HWND)words[6] == window;
    d3d_words("device", hr, words, PRESENT8_WORDS);
    if (hr != 0) {
        ExitProcess(1);
    }
    float_control("float.device");
    line("d3d.refs", d3d8_count(d3d));
    line("dev.refs", d3d8_count(dev));
    d3d8_query("dev.query.unknown", dev, IID8_UNKNOWN);
    d3d8_query("dev.query.device", dev, IID8_DEVICE);
    d3d8_query("dev.query.d3d", dev, IID8_D3D);
    line("cooperative", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    line("discard", SLOT(CALL1, dev, DEVICE8_RESOURCE_MANAGER_DISCARD_BYTES)(dev, 0));
    line("getd3d", SLOT(CALL1, dev, DEVICE8_GET_DIRECT3D)(dev, (DWORD)&other));
    line("getd3d.same", other == d3d);
    d3d_release("getd3d.release", other);
    line("getd3d.null", SLOT(CALL1, dev, DEVICE8_GET_DIRECT3D)(dev, 0));
    d3d_fill(caps, 56, 0);
    d3d_fill(words, 56, 0);
    SLOT(CALL3, d3d, D3D8_GET_DEVICE_CAPS)(d3d, 0, 1, (DWORD)caps);
    line("caps", SLOT(CALL1, dev, DEVICE8_GET_DEVICE_CAPS)(dev, (DWORD)words));
    for (i = 0; i < 56; i++) {
        if (caps[i] != words[i]) {
            d3d_words(" caps.differ", i, &words[i], 1);
        }
    }
    hr = SLOT(CALL1, dev, DEVICE8_GET_DISPLAY_MODE)(dev, (DWORD)words);
    d3d_words("mode", hr, words, 4);
    hr = SLOT(CALL1, dev, DEVICE8_GET_CREATION_PARAMETERS)(dev, (DWORD)words);
    words[2] = (HWND)words[2] == window;
    d3d_words("creation", hr, words, 4);
    surfaces();
    copies();
    updates();
    textures();
    vertex_buffer("vb.default", 144, 0, 0x244, DEFAULT);
    vertex_buffer("vb.managed", 144, 0, 0, MANAGED);
    vertex_buffer("vb.system", 144, 0, 0x142, SYSTEMMEM);
    vertex_buffer("vb.writeonly", 144, 8, 0x244, DEFAULT);
    vertex_buffer("vb.dynamic", 144, 0x208, 0x244, DEFAULT);
    vertex_buffer("vb.zero", 0, 0, 0x244, DEFAULT);
    vertex_buffer("vb.short", 8, 0, 0x244, DEFAULT);
    vertex_buffer("vb.scratch", 144, 0, 0x244, 3);
    index_buffer("ib.managed", 24, 0, 101, MANAGED);
    index_buffer("ib.default", 24, 8, 102, DEFAULT);
    index_buffer("ib.zero", 0, 0, 101, MANAGED);
    index_buffer("ib.format", 24, 0, 21, MANAGED);
    index_buffer("ib.short", 1, 0, 101, MANAGED);
    line("dev.refs", d3d8_count(dev));
    resets();
    d3d_release("dev.release", dev);
    float_control("float.released");

    /* 自動の深度、裏の面の数、標本、表への出し方、形式、旗、間隔の組。 */
    for (i = 0; i <= 5; i++) {
        device_with(5, i, 3, 1, 0x20);
        device_with(5, i, 3, 2, 0x20);
    }
    device_with(3, 0, 5, 1, 0x20);
    device_with(3, 3, 5, 1, 0x20);
    device_with(3, 4, 5, 1, 0x20);
    device_with(0, 0, 1, 0, 0x20);
    device_with(0, 0, 1, 100, 0x20);
    for (i = 20; i <= 26; i++) {
        device_with(2, i, 5, 1, 0x20);
    }
    device_with(2, 0, 5, 1, 0x20);
    for (i = 70; i <= 80; i++) {
        device_with(8, 1, 9, i, 0x20);
    }
    device_with(8, 0, 9, 80, 0x20);
    device_with(10, 1, 5, 1, 0x20);
    device_with(10, 2, 5, 1, 0x20);
    device_with(12, 1, 5, 1, 0x20);
    device_with(12, 2, 5, 1, 0x20);
    device_with(12, 0x80000000u, 5, 1, 0x20);
    device_with(11, 60, 5, 1, 0x20);
    device_with(6, 0, 5, 1, 0x20);
    device_with(4, 2, 5, 1, 0x20);
    device_with(4, 2, 5, 3, 0x20);
    {
        static const DWORD behaviors[] = {0, 0x40, 0x42, 0x24, 0x22, 0x44, 0x50, 0x80, 0x90, 0x60, 0x30, 0x120};
        for (i = 0; i < sizeof behaviors / sizeof behaviors[0]; i++) {
            device_with(5, 1, 3, 1, behaviors[i]);
        }
    }
    for (i = 0; i <= 4; i++) {
        present_words(words);
        other = UNTOUCHED;
        hr = SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, i, (DWORD)window, 0x20, (DWORD)words, (DWORD)&other);
        made_line("kind", hr, other);
        if (hr == 0) {
            d3d_release(" release", other);
        }
    }
    present_words(words);
    other = UNTOUCHED;
    hr = SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 1, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&other);
    made_line("adapter1", hr, other);
    d3d_release("d3d.release", d3d);
    put("d3d8init: end\r\n");
    ExitProcess(42);
}
