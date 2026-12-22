/*
 * Direct3D 9 の装置と資源の縦断シナリオ (d3d9)。体験版 4907 (DXUT と D3DX の静的ライブラリ) が最初の画面までに呼ぶ順で、
 * CreateDevice (窓・SOFTWARE_VERTEXPROCESSING・DISCARD・自動の深度バッファ・IMMEDIATE)、裏の面と描く先、頂点の宣言、
 * 状態のブロック、テクスチャ (MANAGED の 11 段と DEFAULT・MANAGED の 1 段) と段の面の Lock、頂点バッファ、Clear、SetTransform を呼ぶ。
 *
 * 参照の数、書かれた構造体、Lock の行の幅と中身、GetRenderTargetData で読んだ Clear の色を書く。番地とハンドルは書かず、
 * 同じかだけを書く。
 */
#include "out.h"
#include "d3d9.h"

#ifndef WM_GETICON
#define WM_GETICON 0x007Fu
#endif

#define DEFAULT 0u
#define MANAGED 1u
#define SYSTEMMEM 2u

static void *dev;

static DWORD count_of(void *object) {
    SLOT(CALL0, object, D3D9_ADD_REF)(object);
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

/* 装置を作る・消す間に窓へ届くメッセージを書く。 */
static int watching;

static LRESULT CALLBACK watch(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watching && msg < 0xC000u && msg != WM_GETICON && msg != 0x003Du) {
        line("window.message", msg);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* x87 の制御語を既定 (倍精度) に戻す。 */
static void float_usual(void) {
    static const unsigned short control = 0x027F;
    __asm__ volatile("fldcw %0" : : "m"(control));
}

/* x87 の制御語と MXCSR (下の状態の旗を除く)。 */
static void float_controls(const char *name) {
    unsigned short control = 0;
    DWORD words[2];
    __asm__ volatile("fnstcw %0" : "=m"(control));
    __asm__ volatile("stmxcsr %0" : "=m"(words[1]));
    words[0] = control;
    words[1] &= 0xFFC0u;
    d3d_words(name, 0, words, 2);
}

static void surface_desc(const char *name, void *surface) {
    DWORD words[8];
    DWORD hr;
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, surface, SURFACE9_GET_DESC)(surface, (DWORD)words);
    d3d_words(name, hr, words, 8);
}

/* Lock して行の幅と、底の番地からの差を書く。 */
static DWORD *lock_surface(const char *name, void *surface, const RECT *rect, DWORD flags) {
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, (DWORD)rect, flags);
    put(name);
    put("=");
    put_hex(hr);
    put(" pitch=");
    put_hex(locked[0]);
    put(" bits=");
    put_hex((DWORD)(locked[1] != 0 && locked[1] != 0xCCCCCCCCu));
    put("\r\n");
    return hr == 0 ? (DWORD *)locked[1] : NULL;
}

static DWORD *lock_texture(const char *name, void *texture, DWORD level, const RECT *rect, DWORD flags, DWORD *pitch) {
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = SLOT(CALL4, texture, TEXTURE9_LOCK_RECT)(texture, level, (DWORD)locked, (DWORD)rect, flags);
    put(name);
    put("=");
    put_hex(hr);
    put(" pitch=");
    put_hex(locked[0]);
    put(" bits=");
    put_hex((DWORD)(locked[1] != 0 && locked[1] != 0xCCCCCCCCu));
    put("\r\n");
    *pitch = locked[0];
    return hr == 0 ? (DWORD *)locked[1] : NULL;
}

static void *texture(const char *name, DWORD w, DWORD h, DWORD levels, DWORD usage, DWORD format, DWORD pool) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, w, h, levels, usage, format, pool, (DWORD)&made, 0);
    DWORD level, levels_made;
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u));
    if (hr != 0) {
        put("\r\n");
        return NULL;
    }
    levels_made = SLOT(CALL0, made, TEXTURE9_GET_LEVEL_COUNT)(made);
    put(" levels=");
    put_hex(levels_made);
    put(" type=");
    put_hex(SLOT(CALL0, made, TEXTURE9_GET_TYPE)(made));
    put(" refs=");
    put_hex(count_of(made));
    put(" dev=");
    put_hex(count_of(dev));
    put("\r\n");
    for (level = 0; level <= levels_made; level++) {
        DWORD words[8];
        d3d_fill(words, 8, 0xCCCCCCCCu);
        hr = SLOT(CALL2, made, TEXTURE9_GET_LEVEL_DESC)(made, level, (DWORD)words);
        d3d_words(" level", hr, words, 8);
    }
    return made;
}

static void clear(const char *name, DWORD count, const RECT *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil) {
    line(name, SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, count, (DWORD)rects, flags, color, z, stencil));
}

/* 描く先を SYSTEMMEM の面に写し、四隅と中の画素を書く。 */
static void pixels(const char *name, void *target, void *memory) {
    static const DWORD at[5][2] = {{0, 0}, {639, 0}, {0, 479}, {639, 479}, {320, 240}};
    DWORD got[5];
    DWORD locked[2] = {0, 0};
    DWORD i, hr;
    line(name, SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)target, (DWORD)memory));
    hr = SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 5; i++) {
        got[i] = hr == 0 ? *(DWORD *)(locked[1] + at[i][1] * locked[0] + 4 * at[i][0]) : 0;
    }
    SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory);
    d3d_words(" pixels", hr, got, 5);
}

static void buffer_of(const char *name, DWORD length, DWORD usage, DWORD fvf, DWORD pool) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[6];
    DWORD *data = NULL;
    DWORD *again = NULL;
    DWORD i;
    DWORD hr = SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, length, usage, fvf, pool, (DWORD)&made, 0);
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u));
    put("\r\n");
    if (hr != 0) {
        return;
    }
    d3d_fill(words, 6, 0xCCCCCCCCu);
    hr = SLOT(CALL1, made, VERTEXBUFFER9_GET_DESC)(made, (DWORD)words);
    d3d_words(" desc", hr, words, 6);
    line(" type", SLOT(CALL0, made, VERTEXBUFFER9_GET_TYPE)(made));
    line(" lock", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 0, length, (DWORD)&data, 0));
    for (i = 0; data != NULL && i < length / 4; i++) {
        data[i] = 0x01010101u * i;
    }
    line(" unlock", SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made));
    line(" unlock2", SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made));
    line(" relock", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 8, 8, (DWORD)&again, 0));
    if (again != NULL) {
        d3d_words(" data", 0, again, 2);
    }
    SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made);
    again = (DWORD *)1;
    line(" lock.all", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 0, 0, (DWORD)&again, 0));
    line(" lock.all.data", again != NULL && again != (DWORD *)1 ? again[length / 4 - 1] : 0);
    SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made);
    line(" lock.past", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, length, 8, (DWORD)&again, 0));
    SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made);
    line(" refs", count_of(made));
    line(" dev", count_of(dev));
    d3d_release(" release", made);
}

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    void *d3d;
    void *other = NULL;
    void *back = NULL;
    void *target = NULL;
    void *depth = NULL;
    void *memory = NULL;
    void *block = NULL;
    void *tex;
    void *decls[2];
    DWORD words[76];
    DWORD caps[76];
    DWORD hr, i, pitch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9init: start\r\n");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = watch;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD3d9init";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeD3d9init", "d3d9init", 0x00CA0000u, 26, 26, 656, 519, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    SetLastError(1234);
    d3d = Direct3DCreate9(32);
    line("create.error", GetLastError());
    if (d3d == NULL) {
        ExitProcess(1);
    }
    line("d3d.refs", count_of(d3d));
    d3d_fill(words, 14, 0);
    words[0] = 640;
    words[1] = 480;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 2;
    words[6] = 1;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[9] = 1;
    words[10] = 80;
    words[11] = 2;
    words[13] = 0x80000000u;
    float_controls("float.before");
    SetLastError(1234);
    watching = 1;
    hr = SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev);
    watching = 0;
    line("device.error", GetLastError());
    words[7] = (HWND)words[7] == window;
    d3d_words("device", hr, words, 14);
    if (hr != 0) {
        ExitProcess(1);
    }
    float_controls("float.device");
    line("window.style", (DWORD)GetWindowLongA(window, -16));
    line("d3d.refs", count_of(d3d));
    line("dev.refs", count_of(dev));
    line("cooperative", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    line("swapchains", SLOT(CALL0, dev, DEVICE9_GET_NUMBER_OF_SWAP_CHAINS)(dev));
    line("getd3d", SLOT(CALL1, dev, DEVICE9_GET_DIRECT3D)(dev, (DWORD)&other));
    line("getd3d.same", other == d3d);
    d3d_release("getd3d.release", other);
    d3d_fill(caps, 76, 0);
    d3d_fill(words, 76, 0);
    SLOT(CALL3, d3d, D3D9_GET_DEVICE_CAPS)(d3d, 0, 1, (DWORD)caps);
    line("caps", SLOT(CALL1, dev, DEVICE9_GET_DEVICE_CAPS)(dev, (DWORD)words));
    for (i = 0; i < 76; i++) {
        if (caps[i] != words[i]) {
            d3d_words(" caps.differ", i, &words[i], 1);
        }
    }
    hr = SLOT(CALL2, dev, DEVICE9_GET_DISPLAY_MODE)(dev, 0, (DWORD)words);
    d3d_words("mode", hr, words, 4);
    hr = SLOT(CALL1, dev, DEVICE9_GET_CREATION_PARAMETERS)(dev, (DWORD)words);
    words[2] = (HWND)words[2] == window;
    d3d_words("creation", hr, words, 4);

    line("back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back));
    surface_desc("back.desc", back);
    line("back.type", SLOT(CALL0, back, SURFACE9_GET_TYPE)(back));
    line("back.refs", count_of(back));
    line("dev.refs", count_of(dev));
    lock_surface("back.lock", back, NULL, 0);
    line("target", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&target));
    line("target.same", target == back);
    line("target.refs", count_of(target));
    line("target1", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 1, (DWORD)&other));
    line("target1.out", other == NULL ? 0u : (other == d3d ? 2u : 1u));
    line("target4", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 4, (DWORD)&other));
    line("dev.refs", count_of(dev));
    line("depth", SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&depth));
    surface_desc("depth.desc", depth);
    line("target4.same", other == depth);
    d3d_release("target4.release", other);
    lock_surface("depth.lock", depth, NULL, 0);
    d3d_release("depth.release", depth);
    d3d_release("back.release", back);
    hr = SLOT(CALL1, dev, DEVICE9_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words("viewport", hr, words, 6);

    {
        static const DWORD elements[] = {0, 2, 0x000C0000u, 0x000A0004u, 0x00100000u, 0x00050001u, 0xFFu, 0x11u};
        for (i = 0; i < 2; i++) {
            line("decl", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_DECLARATION)(dev, (DWORD)elements, (DWORD)&decls[i]));
        }
        line("decl.same", decls[0] == decls[1]);
        line("decl.refs", count_of(decls[0]));
        line("dev.refs", count_of(dev));
        d3d_release("decl.release", decls[1]);
        d3d_release("decl.release", decls[0]);
    }
    line("block", SLOT(CALL2, dev, DEVICE9_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&block));
    line("block.refs", count_of(block));
    line("dev.refs", count_of(dev));

    tex = texture("managed11", 1024, 1024, 11, 0, D3DFMT_A8R8G8B8, MANAGED);
    if (tex != NULL) {
        void *level = NULL;
        void *level2 = NULL;
        static const RECT part = {3, 5, 20, 30};
        DWORD *bits;
        DWORD first = 0;
        line("level0", SLOT(CALL2, tex, TEXTURE9_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level));
        line("level0.again", SLOT(CALL2, tex, TEXTURE9_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level2));
        line("level0.same", level == level2);
        other = d3d;
        line("level11", SLOT(CALL2, tex, TEXTURE9_GET_SURFACE_LEVEL)(tex, 11, (DWORD)&other));
        line("level11.out", other == NULL ? 0u : (other == d3d ? 2u : 1u));
        line("tex.refs", count_of(tex));
        line("level.refs", count_of(level));
        d3d_release("level.release", level2);
        surface_desc("level0.desc", level);
        bits = lock_surface("level0.lock", level, NULL, 0x800);
        for (i = 0; bits != NULL && i < 1024 * 1024; i++) {
            first |= bits[i];
        }
        line("level0.zero", first == 0);
        for (i = 0; bits != NULL && i < 1024 * 1024; i++) {
            bits[i] = i;
        }
        lock_surface("level0.lock2", level, NULL, 0x800);
        line("level0.unlock", SLOT(CALL0, level, SURFACE9_UNLOCK_RECT)(level));
        line("level0.unlock2", SLOT(CALL0, level, SURFACE9_UNLOCK_RECT)(level));
        bits = lock_surface("level0.part", level, &part, 0x810);
        line("level0.part.first", bits != NULL ? bits[0] : 0);
        line("level0.unlock", SLOT(CALL0, level, SURFACE9_UNLOCK_RECT)(level));
        d3d_release("level.release", level);
        line("tex.refs", count_of(tex));
        for (i = 0; i < 12; i += 5) {
            bits = lock_texture("texlock", tex, i, NULL, 0x800, &pitch);
            line("texunlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, i));
        }
        lock_texture("texlock.past", tex, 11, NULL, 0x800, &pitch);
        line("texunlock.past", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 11));
        d3d_release("tex.release", tex);
        line("dev.refs", count_of(dev));
    }
    tex = texture("default1", 32, 32, 1, 0, D3DFMT_A8R8G8B8, DEFAULT);
    if (tex != NULL) {
        lock_texture("default1.lock", tex, 0, NULL, 0, &pitch);
        d3d_release("tex.release", tex);
    }
    tex = texture("managed1", 32, 32, 1, 0, D3DFMT_A8R8G8B8, MANAGED);
    if (tex != NULL) {
        DWORD *bits = lock_texture("managed1.lock", tex, 0, NULL, 0x2000, &pitch);
        if (bits != NULL) {
            bits[33] = 0x12345678u;
        }
        line("managed1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        bits = lock_texture("managed1.lock", tex, 0, NULL, 0x2000, &pitch);
        line("managed1.kept", bits != NULL ? bits[33] : 0);
        line("managed1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        d3d_release("tex.release", tex);
    }
    tex = texture("dynamic1", 32, 32, 1, 0x200, D3DFMT_X8R8G8B8, DEFAULT);
    if (tex != NULL) {
        lock_texture("dynamic1.lock", tex, 0, NULL, 0x8000, &pitch);
        line("dynamic1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        lock_texture("dynamic1.lock", tex, 0, NULL, 0x2000, &pitch);
        line("dynamic1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        line("dynamic1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        d3d_release("tex.release", tex);
    }
    tex = texture("system1", 1024, 1024, 1, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    if (tex != NULL) {
        lock_texture("system1.lock", tex, 0, NULL, 0x8000, &pitch);
        line("system1.unlock", SLOT(CALL1, tex, TEXTURE9_UNLOCK_RECT)(tex, 0));
        d3d_release("tex.release", tex);
    }
    tex = texture("managed0", 100, 30, 0, 0, D3DFMT_X8R8G8B8, MANAGED);
    if (tex != NULL) {
        d3d_release("tex.release", tex);
    }
    texture("dynamic.managed", 32, 32, 1, 0x200, D3DFMT_A8R8G8B8, MANAGED);
    texture("zero", 0, 32, 1, 0, D3DFMT_A8R8G8B8, MANAGED);
    texture("toomany", 32, 32, 7, 0, D3DFMT_A8R8G8B8, MANAGED);
    texture("r8g8b8", 32, 32, 1, 0, 20, MANAGED);
    texture("toolarge", 16385, 32, 1, 0, D3DFMT_A8R8G8B8, MANAGED);

    buffer_of("vb.default", 144, 0, 0x244, DEFAULT);
    buffer_of("vb.managed", 144, 0, 0, MANAGED);
    buffer_of("vb.writeonly", 144, 8, 0x244, DEFAULT);
    buffer_of("vb.zero", 0, 0, 0x244, DEFAULT);

    line("memory", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 640, 480, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0));
    surface_desc("memory.desc", memory);
    clear("clear.both", 0, NULL, 3, 0, 0x3F800000u, 0);
    pixels("read", target, memory);
    clear("clear.color", 0, NULL, 3, 0x002D32AAu, 0x3F800000u, 0);
    pixels("read", target, memory);
    {
        static const RECT rects[2] = {{0, 0, 10, 10}, {300, 200, 400, 300}};
        clear("clear.rects", 2, rects, 1, 0xFF8040C0u, 0, 0);
        pixels("read", target, memory);
    }
    clear("clear.stencil", 0, NULL, 4, 0, 0, 0);
    clear("clear.none", 0, NULL, 0, 0, 0, 0);
    clear("clear.z2", 0, NULL, 2, 0, 0x40000000u, 0);
    {
        static const DWORD identity[16] = {0x3F800000u, 0, 0, 0, 0, 0x3F800000u, 0, 0, 0, 0, 0x3F800000u, 0, 0, 0, 0, 0x3F800000u};
        line("transform", SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 256, (DWORD)identity));
        d3d_fill(words, 16, 0xCCCCCCCCu);
        hr = SLOT(CALL2, dev, DEVICE9_GET_TRANSFORM)(dev, 256, (DWORD)words);
        d3d_words("transform.get", hr, words, 16);
    }
    d3d_release("memory.release", memory);
    d3d_release("target.release", target);
    d3d_release("block.release", block);
    watching = 1;
    d3d_release("dev.release", dev);
    watching = 0;
    float_controls("float.released");
    for (i = 0; i < 8; i++) {
        static const DWORD behaviors[] = {0x40, 0x42, 0x24, 0x44, 0x50, 0x52, 0x54, 0x80};
        DWORD k;
        d3d_fill(words, 14, 0);
        words[6] = 3;
        words[7] = (DWORD)window;
        words[8] = 1;
        words[10] = 80;
        dev = NULL;
        float_usual();
        SetLastError(1234);
        hr = SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, behaviors[i], (DWORD)words, (DWORD)&dev);
        words[7] = (HWND)words[7] == window;
        line("behavior.error", GetLastError());
        put("behavior.");
        put_hex(behaviors[i]);
        d3d_words("", hr, words, 14);
        float_controls(" float");
        if (hr != 0) {
            continue;
        }
        d3d_fill(words, 76, 0);
        SLOT(CALL1, dev, DEVICE9_GET_DEVICE_CAPS)(dev, (DWORD)words);
        for (k = 0; k < 76; k++) {
            if (caps[k] != words[k]) {
                d3d_words(" caps.differ", k, &words[k], 1);
            }
        }
        hr = SLOT(CALL1, dev, DEVICE9_GET_CREATION_PARAMETERS)(dev, (DWORD)words);
        words[2] = (HWND)words[2] == window;
        d3d_words(" creation", hr, words, 4);
        line(" depth", SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&depth));
        line(" depth.null", depth == NULL);
        d3d_release(" release", dev);
        float_controls(" float");
    }
    d3d_release("d3d.release", d3d);
    put("d3d9init: end\r\n");
    ExitProcess(42);
}
