/*
 * IDirect3D の最初の版の実行バッファの TEXTURELOAD: 同じ形と違う形のテクスチャ、二つの記録、ミップマップ、読み込んだテクスチャを貼る描画。
 */
#include "d3d1run.h"

int _fltused = 0;

static const GUID TEXTURE1 = {0x2cdcd9e0u, 0x25a0, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* 面と、そのテクスチャの番号。 */
struct held {
    void *surface;
    void *texture;
    DWORD handle;
    DWORD width;
};

static struct held open_texture(const char *name, const struct form *form, DWORD width, DWORD levels) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {TEXTURE | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    struct held held = {NULL, NULL, 0, width};
    DWORD i;
    HRESULT hr;
    wanted.width = width;
    wanted.height = width;
    if (levels != 0) {
        wanted.flags |= HAS_LEVELS;
        wanted.count = levels;
        wanted.caps[0] |= MIPMAP | COMPLEX;
    }
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    put(name);
    hr = make(3, &wanted, &held.surface);
    word("make", (DWORD)hr);
    if (hr != 0) {
        put("\r\n");
        ExitProcess(1);
    }
    word("ask", (DWORD)((CALL3)SLOT(held.surface, 0))(held.surface, &TEXTURE1, &held.texture));
    word("handle", (DWORD)((CALL3)SLOT(held.texture, 4))(held.texture, device, &held.handle));
    end_line();
    return held;
}

static void fill(void *surface, DWORD width, DWORD seed) {
    BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < width; y++) {
        for (x = 0; x < width; x++) {
            store(pixels + y * got[4] + x * 2, 2, seed + (y * width + x) * 0x0843u);
        }
    }
    close_pixels(surface);
}

static void rows(const char *name, void *surface, DWORD width) {
    const BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    put(name);
    for (y = 0; y < width; y++) {
        for (x = 0; x < width; x++) {
            word("", load(pixels + y * got[4] + x * 2, 2));
        }
    }
    end_line();
    close_pixels(surface);
}

/* 一つ下の段の面。無ければ NULL。 */
static void *below(void *surface) {
    DWORD caps[4] = {0x400000u | TEXTURE, 0, 0, 0};
    void *next = NULL;
    word("attached", (DWORD)((CALL3)SLOT(surface, 12))(surface, caps, &next));
    end_line();
    return next;
}

static void show(const char *name, const struct held *held, DWORD levels) {
    void *level = held->surface;
    DWORD width = held->width;
    DWORD i;
    rows(name, level, width);
    for (i = 1; i < levels; i++) {
        level = below(level);
        width /= 2;
        if (level == NULL) {
            return;
        }
        rows(name, level, width);
        release(level);
    }
}

/* 段を全て違う値で埋める。 */
static void fill_levels(const struct held *held, DWORD levels, DWORD seed) {
    void *level = held->surface;
    DWORD width = held->width;
    DWORD i;
    fill(level, width, seed);
    for (i = 1; i < levels; i++) {
        level = below(level);
        width /= 2;
        if (level == NULL) {
            return;
        }
        fill(level, width, seed + i * 0x1111u);
        release(level);
    }
}

/* 読み込みの命令を `count` 個の記録で置いて実行する。 */
static void loads(const char *name, const struct held *to, const struct held *from, const struct held *second_to, const struct held *second_from) {
    DWORD start;
    put(name);
    end_line();
    lock("lock");
    at = 0;
    start = at;
    instruction(10, 8, second_to != NULL ? 2 : 1);
    push_dword(to->handle);
    push_dword(from->handle);
    if (second_to != NULL) {
        push_dword(second_to->handle);
        push_dword(second_from->handle);
    }
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(0, start, at - start);
    run("run", 1);
}

static void corner(float x, float y, float u, float v) {
    push_float(x);
    push_float(y);
    push_float(0.5f);
    push_float(1.0f);
    push_dword(0xffffffffu);
    push_dword(0);
    push_float(u);
    push_float(v);
}

/* 読み込んでから、そのテクスチャを貼った三角形を描く。 */
static void drawn(const char *name, const struct held *to, const struct held *from) {
    DWORD start;
    put(name);
    end_line();
    lock("lock");
    at = 0;
    corner(1.0f, 1.0f, 0.0f, 0.0f);
    corner(13.0f, 1.0f, 1.0f, 0.0f);
    corner(1.0f, 13.0f, 0.0f, 1.0f);
    start = at;
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(3);
    push_dword(0);
    instruction(10, 8, 1);
    push_dword(to->handle);
    push_dword(from->handle);
    instruction(8, 8, 1);
    push_dword(1);
    push_dword(to->handle);
    instruction(3, 8, 1);
    push_dword(0 | 1u << 16);
    push_dword(2 | 0x700u << 16);
    instruction(8, 8, 1);
    push_dword(1);
    push_dword(0);
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(3, start, at - start);
    run("run", 1);
}

static void close_texture(struct held *held) {
    release(held->texture);
    word("left", release(held->surface));
    end_line();
}

static void buffers(void) {
    static const struct form RGB565 = IS_RGB565;
    static const struct form RGB555 = IS_RGB555;
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    struct held from;
    struct held other;
    struct held to;
    struct held onto;
    struct held large;
    struct held mixed;
    struct held tall;
    struct held deep;
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    from = open_texture("from", &RGB565, 4, 0);
    other = open_texture("other", &RGB565, 4, 0);
    to = open_texture("to", &RGB565, 4, 0);
    onto = open_texture("onto", &RGB565, 4, 0);
    large = open_texture("large", &RGB565, 8, 0);
    mixed = open_texture("mixed", &RGB555, 4, 0);
    tall = open_texture("tall", &RGB565, 4, 3);
    deep = open_texture("deep", &RGB565, 4, 3);
    fill(from.surface, 4, 0x1000);
    fill(other.surface, 4, 0x8000);
    fill(to.surface, 4, 0x11);
    fill(onto.surface, 4, 0x22);
    fill(large.surface, 8, 0x33);
    fill(mixed.surface, 4, 0x44);
    loads("same", &to, &from, NULL, NULL);
    show("to", &to, 1);
    loads("two records", &to, &other, &onto, &from);
    show("to", &to, 1);
    show("onto", &onto, 1);
    loads("larger", &large, &from, NULL, NULL);
    show("large", &large, 1);
    loads("other format", &mixed, &from, NULL, NULL);
    show("mixed", &mixed, 1);
    fill_levels(&tall, 3, 0x2000);
    fill_levels(&deep, 3, 0x55);
    loads("levels", &deep, &tall, NULL, NULL);
    show("deep", &deep, 3);
    fill_levels(&deep, 3, 0x55);
    loads("one level into three", &deep, &from, NULL, NULL);
    show("deep", &deep, 3);
    fill(to.surface, 4, 0x11);
    loads("three levels into one", &to, &tall, NULL, NULL);
    show("to", &to, 1);
    fill(to.surface, 4, 0x11);
    fill(onto.surface, 4, 0x22);
    loads("first record fails", &mixed, &from, &to, &from);
    show("to", &to, 1);
    fill(to.surface, 4, 0x11);
    drawn("load then draw", &to, &from);
    close_texture(&deep);
    close_texture(&tall);
    close_texture(&mixed);
    close_texture(&large);
    close_texture(&onto);
    close_texture(&to);
    close_texture(&other);
    close_texture(&from);
    say("release", (HRESULT)release(buffer));
    end_line();
}

void entry(void) {
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1texload: start\r\n");
    open_all(OLD);
    hr = ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d);
    say("root", hr);
    end_line();
    open_device();
    viewport();
    buffers();
    say("delete", DEV(delete_viewport)(device, view));
    end_line();
    word("view", release(view));
    word("device", release(device));
    word("target", release(target));
    end_line();
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1texload: exit\r\n");
    ExitProcess(42);
}
