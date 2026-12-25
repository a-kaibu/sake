/*
 * 四角の中だけを塗る方法 (ID3D11DeviceContext1::ClearView)。
 *
 * 描く先・書く側の見え方・深さを、逆さや外へ出る四角と、数 0 と NULL で塗る。
 */
#include "d3d11.h"

typedef void(WINAPI *CLEAR_RECTS)(void *context, void *view, const DWORD *color, const LONG *rects, DWORD count);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, MAPPED *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);

#define CTX(type, slot) SLOT(type, context, slot)

static const DWORD HALF[4] = {0x3F000000, 0x3E99999A, 0, 0x3F800000}, WHOLE[4] = {0x40A00000, 0xC0000000, 0x437F0000, 0x3F000000};

static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static void *plane(DWORD format, DWORD usage, DWORD bind, DWORD cpu) {
    static DWORD noise[64];
    const DWORD desc[] = {4, 4, 1, 1, format, 1, 0, usage, bind, cpu, 0};
    INITIAL data = {noise, 32, 0};
    void *made = NULL;
    DWORD i, answer;
    for (i = 0; i < 64; i++) {
        noise[i] = 0x5A5A5A5A;
    }
    answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, bind == BIND_DSV ? NULL : &data, &made);
    if (answer != 0) {
        line("plane", answer);
    }
    return made;
}

/* 4 行を、一行 `words` 語ずつ書く。 */
static void show(void *resource, DWORD format, DWORD words) {
    MAPPED got = {0};
    void *staging = plane(format, USAGE_STAGING, 0, CPU_READ);
    DWORD row;
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    if (CTX(MAP, CONTEXT2_MAP)(context, staging, 0, 1, 0, &got) == 0) {
        for (row = 0; row < 4; row++) {
            put_words((const DWORD *)((char *)got.data + row * got.row), words);
        }
        CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, 0);
    }
    drop(staging);
}

static void rects(void) {
    static const struct {
        const char *name;
        LONG rects[8];
        DWORD count;
    } CASES[] = {
        {"one", {1, 1, 3, 2}, 1},         {"two", {0, 0, 1, 1, 2, 2, 4, 4}, 2}, {"empty", {1, 1, 1, 3}, 1},       {"flipped", {3, 3, 1, 1}, 1},
        {"outside", {2, 2, 9, 9}, 1},     {"negative", {-2, -2, 2, 2}, 1},      {"beyond", {5, 5, 9, 9}, 1},      {"zero", {1, 1, 3, 2}, 0},
        {"mixed", {3, 3, 1, 1, 0, 0, 2, 2}, 2}, {"overlap", {0, 0, 3, 3, 1, 1, 4, 4}, 2},
    };
    DWORD i;
    for (i = 0; i <= sizeof CASES / sizeof CASES[0]; i++) {
        BOOL last = i == sizeof CASES / sizeof CASES[0];
        void *made = plane(28, USAGE_DEFAULT, BIND_RTV, 0), *view = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, NULL, &view);
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, HALF, last ? NULL : CASES[i].rects, last ? 0 : CASES[i].count);
        put(last ? "null" : CASES[i].name);
        show(made, 28, 4);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop(view);
        drop(made);
    }
}

static void kinds(void) {
    static const DWORD FORMATS[][2] = {{28, 4}, {29, 4}, {30, 4}, {31, 4}, {32, 4}, {42, 4}, {43, 4}, {41, 4}, {10, 8}, {12, 8}, {24, 4}, {25, 4}, {26, 4}, {61, 1}, {87, 4}};
    static const LONG RECT[4] = {1, 1, 3, 3};
    DWORD i, turn, color;
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        for (turn = 0; turn < 2; turn++) {
            for (color = 0; color < 2; color++) {
                DWORD format = FORMATS[i][0];
                void *made, *view = NULL;
                if (turn == 1 && (format == 29 || format == 26 || format == 87)) {
                    continue;
                }
                made = plane(format, USAGE_DEFAULT, turn ? BIND_UAV : BIND_RTV, 0);
                if (made == NULL) {
                    continue;
                }
                SLOT(MAKE_VIEW, device, turn ? DEVICE3_CREATE_UNORDERED_ACCESS_VIEW : DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, NULL, &view);
                if (view != NULL) {
                    CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, color ? WHOLE : HALF, RECT, 1);
                    put(turn ? "uav" : "rtv");
                    put_value("format", format);
                    show(made, format, FORMATS[i][1]);
                    done();
                }
                drop(view);
                drop(made);
            }
        }
    }
}

/* 見る側と深さの見え方。 */
static void others(void) {
    static const LONG RECT[4] = {1, 1, 3, 3};
    static const DWORD FORMATS[] = {40, 55, 45};
    DWORD i;
    void *made = plane(28, USAGE_DEFAULT, BIND_SRV, 0), *view = NULL;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
    CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, HALF, RECT, 1);
    put("srv");
    show(made, 28, 4);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
    for (i = 0; i < 3; i++) {
        void *deep = plane(FORMATS[i], USAGE_DEFAULT, BIND_DSV, 0), *depth = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, deep, NULL, &depth);
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, depth, HALF, RECT, 1);
        put("dsv");
        put_value("format", FORMATS[i]);
        show(deep, FORMATS[i], 2);
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, depth, HALF, NULL, 0);
        show(deep, FORMATS[i], 2);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
    }
}

/* 枚の並び・段・奥行き・バッファの見え方。中身は全て読み出しの面で書く。 */
static void shapes(void) {
    static DWORD noise[256];
    static const LONG RECT[8] = {1, 0, 3, 1, 0, 1, 1, 2}, WIDE[4] = {3, 0, 9, 1}, LOW[4] = {3, 1, 9, 2};
    static const struct {
        const char *name;
        DWORD create, desc[12], view_create, view[5];
        const LONG *rects;
        DWORD count, subs;
    } CASES[] = {
        {"array", DEVICE3_CREATE_TEXTURE_2D, {4, 2, 1, 3, 28, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0}, DEVICE3_CREATE_RENDER_TARGET_VIEW, {28, 5, 0, 1, 2}, RECT, 2, 3},
        {"level", DEVICE3_CREATE_TEXTURE_2D, {8, 4, 2, 1, 28, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0}, DEVICE3_CREATE_RENDER_TARGET_VIEW, {28, 4, 1, 0, 0}, RECT, 2, 2},
        {"volume", DEVICE3_CREATE_TEXTURE_3D, {4, 2, 3, 1, 28, USAGE_DEFAULT, BIND_RTV, 0, 0}, DEVICE3_CREATE_RENDER_TARGET_VIEW, {28, 8, 0, 1, 2}, RECT, 2, 1},
        {"line", DEVICE3_CREATE_TEXTURE_1D, {4, 1, 2, 28, USAGE_DEFAULT, BIND_RTV, 0, 0}, DEVICE3_CREATE_RENDER_TARGET_VIEW, {28, 3, 0, 0, 2}, RECT, 2, 2},
        {"buffer.rtv", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_RTV, 0, 0, 0}, DEVICE3_CREATE_RENDER_TARGET_VIEW, {42, 1, 2, 8, 0}, WIDE, 1, 1},
        {"buffer.uav", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {42, 1, 2, 8, 0}, WIDE, 1, 1},
        {"buffer.below", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {42, 1, 2, 8, 0}, LOW, 1, 1},
        {"buffer.all", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {42, 1, 2, 8, 0}, NULL, 0, 1},
        {"raw", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0x20, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {39, 1, 4, 8, 1}, WIDE, 1, 1},
        {"raw.all", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0x20, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {39, 1, 4, 8, 1}, NULL, 0, 1},
        {"structured", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0x40, 8}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {0, 1, 1, 6, 0}, WIDE, 1, 1},
        {"structured.all", DEVICE3_CREATE_BUFFER, {64, USAGE_DEFAULT, BIND_UAV, 0, 0x40, 8}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {0, 1, 1, 6, 0}, NULL, 0, 1},
        {"cube.uav", DEVICE3_CREATE_TEXTURE_2D, {4, 2, 1, 3, 42, 1, 0, USAGE_DEFAULT, BIND_UAV, 0, 0}, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, {42, 5, 0, 1, 2}, RECT, 2, 3},
    };
    DWORD i, sub, k;
    for (i = 0; i < 256; i++) {
        noise[i] = 0x5A5A5A5A;
    }
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        const INITIAL data[3] = {{noise, 32, 128}, {noise, 32, 128}, {noise, 32, 128}};
        DWORD copy[12];
        void *made = NULL, *view = NULL, *staging = NULL;
        put(CASES[i].name);
        put_value("make", SLOT(MAKE_DATA, device, CASES[i].create)(device, CASES[i].desc, data, &made));
        put_value("view", SLOT(MAKE_VIEW, device, CASES[i].view_create)(device, made, CASES[i].view, &view));
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, WHOLE, CASES[i].rects, CASES[i].count);
        for (k = 0; k < 12; k++) {
            copy[k] = CASES[i].desc[k];
        }
        k = CASES[i].create == DEVICE3_CREATE_BUFFER ? 1 : CASES[i].create == DEVICE3_CREATE_TEXTURE_1D ? 4 : CASES[i].create == DEVICE3_CREATE_TEXTURE_3D ? 5 : 7;
        copy[k] = USAGE_STAGING;
        copy[k + 1] = 0;
        copy[k + 2] = CPU_READ;
        if (k == 1) {
            copy[4] = 0;
            copy[5] = 0;
        }
        SLOT(MAKE_DATA, device, CASES[i].create)(device, copy, NULL, &staging);
        CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
        for (sub = 0; sub < CASES[i].subs; sub++) {
            MAPPED got = {0};
            if (CTX(MAP, CONTEXT2_MAP)(context, staging, sub, 1, 0, &got) == 0) {
                put_words(got.data, k == 1 ? 16 : k == 5 ? 24 : k == 4 ? 4 : 8);
                CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, sub);
            }
        }
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop(staging);
        drop(view);
        drop(made);
    }
}

/* 語の並びとして見えるバッファと、整数の形のバッファを、端の値で塗る。 */
static void words(void) {
    static const DWORD COLORS[] = {0xC0000000, 0x7FC00000, 0x7F800000, 0xFF800000, 0x4F000000, 0x4F800000, 0x3F7FFFFF};
    static const struct {
        const char *name;
        DWORD misc, stride, view[5];
    } CASES[] = {{"words.raw", 0x20, 0, {39, 1, 0, 4, 1}}, {"words.structured", 0x40, 4, {0, 1, 0, 4, 0}}, {"words.uint", 0, 0, {42, 1, 0, 4, 0}}, {"words.sint", 0, 0, {43, 1, 0, 4, 0}}};
    DWORD i, k;
    for (k = 0; k < sizeof CASES / sizeof CASES[0]; k++) {
        for (i = 0; i < sizeof COLORS / sizeof COLORS[0]; i++) {
            const DWORD desc[6] = {16, USAGE_DEFAULT, BIND_UAV, 0, CASES[k].misc, CASES[k].stride}, copy[6] = {16, USAGE_STAGING, 0, CPU_READ, 0, 0}, color[4] = {COLORS[i], 0x3F800000, 0x40000000, 0x40400000};
            void *made = NULL, *view = NULL, *staging = NULL;
            MAPPED got = {0};
            SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made);
            put(CASES[k].name);
            put_value("view", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, made, CASES[k].view, &view));
            CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, color, NULL, 0);
            SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, copy, NULL, &staging);
            CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
            if (CTX(MAP, CONTEXT2_MAP)(context, staging, 0, 1, 0, &got) == 0) {
                put_words(got.data, 4);
                CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, 0);
            }
            done();
            drop(staging);
            drop(view);
            drop(made);
        }
    }
}

/* 深さとステンシルの外の値と、書くのを止めた深さの見え方。 */
static void deep(void) {
    static const LONG RECT[4] = {1, 1, 3, 3};
    static const DWORD BASE[4] = {0x3F000000, 0x42B40000, 0, 0};
    static const DWORD COLORS[][4] = {{0x40A00000, 0, 0, 0}, {0xBF800000, 0xC0000000, 0, 0}, {0x7FC00000, 0x7FC00000, 0, 0}, {0x3E99999A, 0x43960000, 0, 0}, {0x00000001, 0x42FFF000, 0, 0}, {0x7F800000, 0x7F800000, 0, 0}, {0x80000000, 0x3F7FFFFF, 0, 0}, {0xFF800000, 0x437F0000, 0, 0}};
    static const struct {
        DWORD format, words, most;
    } FORMATS[] = {{45, 4, 4}, {40, 4, 2}, {55, 2, 2}, {20, 8, 4}};
    DWORD i, only, k;
    for (k = 0; k < sizeof FORMATS / sizeof FORMATS[0]; k++) {
        for (only = 0; only < FORMATS[k].most; only += FORMATS[k].most - 1) {
            for (i = 0; i < sizeof COLORS / sizeof COLORS[0]; i++) {
                const DWORD desc[4] = {FORMATS[k].format, 3, only, 0};
                void *made = plane(FORMATS[k].format, USAGE_DEFAULT, BIND_DSV, 0), *view = NULL;
                put("depth");
                put_value("format", FORMATS[k].format);
                put_value("only", only);
                put_value("view", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, made, desc, &view));
                CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, BASE, NULL, 0);
                CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, COLORS[i], RECT, 1);
                show(made, FORMATS[k].format, FORMATS[k].words);
                put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
                done();
                drop(view);
                drop(made);
            }
        }
    }
}

/* ステンシルの値の丸め方。 */
static void stencils(void) {
    static const DWORD GREENS[] = {0x3EFFFFFF, 0x3F000000, 0x3F000001, 0x3FC00000, 0x40200000, 0x40600000, 0x42FC0000, 0x42FD0000, 0x42FF0000, 0x43008000, 0x437E8000, 0x437F8000, 0x437EC000, 0x41480000, 0x41580000, 0x40490FDB};
    static const LONG RECT[4] = {0, 0, 1, 1};
    DWORD i;
    for (i = 0; i < sizeof GREENS / sizeof GREENS[0]; i++) {
        const DWORD color[4] = {0x3E800000, GREENS[i], 0x3F800000, 0x3F800000};
        void *made = plane(45, USAGE_DEFAULT, BIND_DSV, 0), *view = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, made, NULL, &view);
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, color, RECT, 1);
        put("stencil");
        put_value("green", GREENS[i]);
        show(made, 45, 1);
        done();
        drop(view);
        drop(made);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    rects();
    kinds();
    others();
    shapes();
    words();
    deep();
    stencils();
    ExitProcess(42);
}
