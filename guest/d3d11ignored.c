/*
 * 働かない呼び出しの答え。縮小した段を作る旗の無い資源の GenerateMips と、2D でない資源の ResolveSubresource。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

typedef void(WINAPI *RESOLVE)(void *context, void *to, DWORD to_sub, void *from, DWORD from_sub, DWORD format);
typedef void(WINAPI *GENERATE)(void *context, void *view);
typedef void(WINAPI *PLAIN_CALL)(void *context);

/* 次元 0 はバッファ、1 は長さ 16 の 1D、2 は 4x4 の 2D、3 は 4x4x2 の 3D。中身は `start` からの連番。 */
static void *made_of(DWORD shape, DWORD start, DWORD usage) {
    static DWORD words[32];
    DWORD bind = usage == USAGE_STAGING ? 0 : BIND_SRV, cpu = usage == USAGE_STAGING ? CPU_READ : 0, i;
    DWORD flat[6] = {64, usage, bind, cpu, 0, 0};
    DWORD line[8] = {16, 1, 1, 28, usage, bind, cpu, 0};
    TEXTURE2 plane = {4, 4, 1, 1, 28, 1, 0, usage, bind, cpu, 0};
    DWORD deep[9] = {4, 4, 2, 1, 28, usage, bind, cpu, 0};
    INITIAL data = {words, 16, 64};
    void *made = NULL;
    for (i = 0; i < 32; i++) {
        words[i] = start + i;
    }
    if (shape == 0) {
        must("buffer", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, flat, &data, &made));
    } else if (shape == 1) {
        must("line", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, line, &data, &made));
    } else if (shape == 2) {
        must("plane", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &plane, &data, &made));
    } else {
        must("deep", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, deep, &data, &made));
    }
    return made;
}

/* 資源の番 `sub` の語を `count` 個書く。 */
static void read_back(void *staging, void *resource, DWORD sub, DWORD count) {
    MAPPED got;
    DWORD i;
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, staging, sub, 1, 0, &got));
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(((const DWORD *)got.data)[i]);
    }
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, staging, sub);
}

static void resolves(void) {
    static const DWORD PAIRS[][2] = {{0, 0}, {1, 1}, {3, 3}, {2, 3}, {3, 2}, {2, 0}, {0, 2}, {2, 1}, {1, 2}};
    DWORD i;
    for (i = 0; i < MANY(PAIRS); i++) {
        void *to = made_of(PAIRS[i][0], 0x100, USAGE_DEFAULT), *from = made_of(PAIRS[i][1], 0x200, USAGE_DEFAULT), *staging = made_of(PAIRS[i][0], 0, USAGE_STAGING);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, to, 0, from, 0, 28);
        put_value("to", PAIRS[i][0]);
        put_value("from", PAIRS[i][1]);
        read_back(staging, to, 0, 16);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        release(to);
        release(from);
        release(staging);
    }
}

/* 1D の写し元が写し先より大きい組。実機は装置を失うので、最後に測る。 */
static void overflow(void);

/* 1D と 3D の、寸法と形の合わない組と、段と枚の番。`to` は長さ・一辺 `width`、奥行き `depth`、段 `levels` の形 `format`。 */
static void *shaped(DWORD shape, DWORD width, DWORD depth, DWORD levels, DWORD format, DWORD start, DWORD usage) {
    static DWORD words[256];
    DWORD bind = usage == USAGE_STAGING ? 0 : BIND_SRV, cpu = usage == USAGE_STAGING ? CPU_READ : 0, i, level;
    DWORD line[8] = {width, levels, 1, format, usage, bind, cpu, 0};
    DWORD deep[9] = {width, width, depth, levels, format, usage, bind, cpu, 0};
    INITIAL data[4];
    void *made = NULL;
    for (i = 0; i < 256; i++) {
        words[i] = start + i;
    }
    for (level = 0; level < 4; level++) {
        DWORD edge = width >> level ? width >> level : 1;
        data[level].memory = words + level * 64;
        data[level].pitch = edge * 4;
        data[level].slice = edge * edge * 4;
    }
    if (shape == 1) {
        must("line", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, line, data, &made));
    } else {
        must("deep", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, deep, data, &made));
    }
    return made;
}

static void shapes(void) {
    /* 写し先の寸法・奥行き・形、写し元の寸法・奥行き・形、呼び出しの形、写し先の番、写し元の番。 */
    static const DWORD CASES[][9] = {
        {4, 2, 28, 4, 2, 28, 28, 0, 0}, {4, 2, 28, 4, 2, 28, 28, 1, 1}, {4, 2, 28, 4, 2, 28, 28, 0, 1},
        {8, 2, 28, 4, 2, 28, 28, 0, 0}, {4, 4, 28, 4, 2, 28, 28, 0, 0},
        {4, 2, 87, 4, 2, 28, 28, 0, 0}, {4, 2, 28, 4, 2, 87, 28, 0, 0}, {4, 2, 28, 4, 2, 28, 87, 0, 0}, {4, 2, 27, 4, 2, 27, 28, 0, 0},
        {4, 2, 27, 4, 2, 27, 29, 0, 0}, {4, 2, 29, 4, 2, 29, 29, 0, 0}, {4, 2, 28, 4, 2, 28, 28, 3, 0}, {4, 2, 28, 4, 2, 28, 28, 0, 3},
    };
    DWORD shape, i;
    for (shape = 1; shape <= 3; shape += 2) {
        for (i = 0; i < MANY(CASES); i++) {
            const DWORD *of = CASES[i];
            DWORD level = of[7] < 3 ? of[7] : 0, edge = of[0] >> level ? of[0] >> level : 1;
            DWORD deep = of[1] >> level ? of[1] >> level : 1, count = shape == 1 ? edge : edge * edge * deep;
            void *to = shaped(shape, of[0], of[1], 3, of[2], 0x100, USAGE_DEFAULT);
            void *from = shaped(shape, of[3], of[4], 3, of[5], 0x90000200, USAGE_DEFAULT);
            void *staging = shaped(shape, of[0], of[1], 3, of[2], 0, USAGE_STAGING);
            CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, to, of[7], from, of[8], of[6]);
            put_value("shape", shape);
            put_value("case", i);
            read_back(staging, to, level, count);
            put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
            done();
            release(to);
            release(from);
            release(staging);
        }
    }
}

static void overflow(void) {
    void *to = shaped(1, 4, 2, 3, 28, 0x100, USAGE_DEFAULT), *from = shaped(1, 8, 2, 3, 28, 0x200, USAGE_DEFAULT);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, to, 0, from, 0, 28);
    CTX(PLAIN_CALL, CONTEXT2_FLUSH)(context);
    put_value("overflow", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

static void mips(void) {
    static DWORD words[64];
    static const DWORD BINDS[3] = {BIND_SRV | BIND_RTV, BIND_SRV, BIND_SRV | BIND_RTV};
    static const DWORD FORMATS[3] = {28, 28, 41};
    DWORD at, level, i;
    for (i = 0; i < 64; i++) {
        words[i] = 0x3f800000 + i * 0x10000;
    }
    for (at = 0; at < 3; at++) {
        TEXTURE2 desc = {4, 4, 3, 1, FORMATS[at], 1, 0, USAGE_DEFAULT, BINDS[at], 0, 0}, copy = {4, 4, 3, 1, FORMATS[at], 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
        INITIAL data[3] = {{words, 16, 0}, {words + 16, 8, 0}, {words + 20, 4, 0}};
        void *resource = texture(&desc, data), *staging = texture(&copy, NULL), *view = NULL;
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, resource, NULL, &view));
        CTX(GENERATE, CONTEXT2_GENERATE_MIPS)(context, view);
        put_value("mips", at);
        for (level = 0; level < 3; level++) {
            read_back(staging, resource, level, level == 0 ? 16 : level == 1 ? 4 : 1);
        }
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        release(view);
        release(staging);
        release(resource);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11ignored: start\r\n");
    open_device();
    resolves();
    shapes();
    mips();
    overflow();
    put("d3d11ignored: end\r\n");
    ExitProcess(42);
}
