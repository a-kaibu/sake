/*
 * Direct3D 11 のバッファ・テクスチャ・見え方・状態・問い合わせを作る縦断シナリオ (体験版 35b2 の Unity が作るもの)。
 *
 * - 作る答え、説明 (GetDesc)、種類、参照の数、装置の参照の数の変わり方、出力の番地が NULL のとき。
 * - 誤った説明の答えと、失敗したときに出力の番地へ書くもの。
 * - 各々の物の QueryInterface の通る形と、付けたデータ (SetPrivateData・GetPrivateData)。
 * - 同じ説明の状態は同じ物か。
 */
#include "d3d11.h"

static unsigned char zeros[0x20000];
static DWORD device_before;

/* 説明の共用体のうち、次元ごとに使う語 (最初の語からのビット) の表。使わない語を装置は書かないので、書き出さない。 */
static DWORD used(DWORD slot, const DWORD *desc) {
    static const DWORD SRV[] = {0x3, 0xF, 0xF, 0x3F, 0xF, 0x3F, 0x3, 0x33, 0xF, 0xF, 0x3F};
    static const DWORD TARGET[] = {0x3, 0xF, 0x7, 0x1F, 0x7, 0x1F, 0x3, 0x1B, 0x1F};
    static const DWORD DSV[] = {0x7, 0xF, 0x3F, 0xF, 0x3F, 0x7, 0x37};
    return slot == DEVICE3_CREATE_SHADER_RESOURCE_VIEW ? SRV[desc[1]] : slot == DEVICE3_CREATE_DEPTH_STENCIL_VIEW ? DSV[desc[1]] : slot == DEVICE3_CREATE_RENDER_TARGET_VIEW || slot == DEVICE3_CREATE_UNORDERED_ACCESS_VIEW ? TARGET[desc[1]] : 0xFFFFFFFF;
}

/* 作った答えを書き、`words` 語の説明を書いて手放す。`maker` は作った手続きの番号。 */
static void *report(const char *name, DWORD answer, void *made, DWORD maker, DWORD slot, DWORD words) {
    static DWORD desc[96];
    DWORD i, mask;
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    put_value("count", count(made));
    put_value("device", count(device) - device_before);
    if (words != 0) {
        fill(desc, sizeof desc, 0xCC);
        SLOT(DESC, made, slot)(made, desc);
        mask = words < 32 ? used(maker, desc) | ~0u << words : 0xFFFFFFFF;
        for (i = 0; i < words && i < 32; i++) {
            desc[i] = mask >> i & 1 ? desc[i] : 0;
        }
        if (maker == DEVICE3_CREATE_DEPTH_STENCIL_STATE) {
            desc[4] &= 0xFFFF; /* 後ろの 2 バイトは詰め物 */
        }
        put_words(desc, words + 1);
    }
    return made;
}

static void drop(void *made) {
    if (made != NULL) {
        put_value("release", SLOT(COUNT, made, RELEASE)(made));
        put_value("device", count(device) - device_before);
        done();
    }
}

static void kind(void *made) {
    DWORD type = 0xCCCCCCCC;
    if (made != NULL) {
        SLOT(DESC, made, RESOURCE_TYPE)(made, &type);
        put_value("type", type);
        put_value("priority", SLOT(COUNT, made, RESOURCE_GET_PRIORITY)(made));
    }
}

static void buffer(const char *name, DWORD size, DWORD usage, DWORD bind, DWORD cpu, DWORD misc, DWORD stride, const void *memory) {
    DWORD desc[6] = {size, usage, bind, cpu, misc, stride};
    INITIAL data = {memory, 0, 0};
    void *made = (void *)0x11;
    DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, memory == (void *)1 ? NULL : &data, &made);
    made = report(name, answer, made, 0, RESOURCE_DESC, 6);
    kind(made);
    drop(made);
}

typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} TEXTURE2;

static void *texture(const char *name, const TEXTURE2 *desc, DWORD filled) {
    static INITIAL data[96];
    void *made = (void *)0x11;
    DWORD i, answer;
    for (i = 0; i < 96; i++) {
        data[i].memory = zeros;
        data[i].pitch = 1024;
        data[i].slice = 0;
    }
    answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, filled ? data : NULL, &made);
    made = report(name, answer, made, 0, RESOURCE_DESC, 11);
    kind(made);
    return made;
}

static void buffers(void) {
    void *none = (void *)1;
    static const DWORD sizes[] = {0, 1, 4, 15, 16, 20, 1088, 65536, 65552, 0x8000000, 0x80000000};
    DWORD i;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        buffer("buffer.constant", sizes[i], USAGE_DYNAMIC, BIND_CB, CPU_WRITE, 0, 0, none);
    }
    buffer("buffer.vertex.odd", 5, USAGE_DEFAULT, BIND_VB, 0, 0, 0, none);
    buffer("buffer.zeros", 64, USAGE_DEFAULT, BIND_VB, 0, 0, 0, zeros);
    buffer("buffer.null_memory", 64, USAGE_DEFAULT, BIND_VB, 0, 0, 0, NULL);
    buffer("buffer.immutable", 64, USAGE_IMMUTABLE, BIND_VB, 0, 0, 0, zeros);
    buffer("buffer.immutable.empty", 64, USAGE_IMMUTABLE, BIND_VB, 0, 0, 0, none);
    buffer("buffer.default.cpu", 64, USAGE_DEFAULT, BIND_VB, CPU_WRITE, 0, 0, none);
    buffer("buffer.dynamic.no_cpu", 64, USAGE_DYNAMIC, BIND_VB, 0, 0, 0, none);
    buffer("buffer.dynamic.read", 64, USAGE_DYNAMIC, BIND_VB, CPU_READ, 0, 0, none);
    buffer("buffer.dynamic.no_bind", 64, USAGE_DYNAMIC, 0, CPU_WRITE, 0, 0, none);
    buffer("buffer.staging", 64, USAGE_STAGING, 0, CPU_WRITE | CPU_READ, 0, 0, none);
    buffer("buffer.staging.bind", 64, USAGE_STAGING, BIND_VB, CPU_WRITE, 0, 0, none);
    buffer("buffer.staging.no_cpu", 64, USAGE_STAGING, 0, 0, 0, 0, none);
    buffer("buffer.no_bind", 64, USAGE_DEFAULT, 0, 0, 0, 0, none);
    buffer("buffer.constant.vertex", 64, USAGE_DEFAULT, BIND_VB | BIND_CB, 0, 0, 0, none);
    buffer("buffer.vertex.index", 64, USAGE_DEFAULT, BIND_VB | BIND_IB, 0, 0, 0, none);
    buffer("buffer.stride", 64, USAGE_DEFAULT, BIND_VB, 0, 0, 16, none);
    buffer("buffer.usage4", 64, 4, BIND_VB, 0, 0, 0, none);
    buffer("buffer.bind400", 64, USAGE_DEFAULT, 0x400, 0, 0, 0, none);
    buffer("buffer.target", 64, USAGE_DEFAULT, BIND_RTV, 0, 0, 0, none);
    buffer("buffer.depth", 64, USAGE_DEFAULT, BIND_DSV, 0, 0, 0, none);
    buffer("buffer.indirect", 64, USAGE_DEFAULT, 0, 0, 0x10, 0, none);
    buffer("buffer.structured", 64, USAGE_DEFAULT, BIND_SRV, 0, 0x40, 16, none);
    buffer("buffer.raw", 64, USAGE_DEFAULT, BIND_SRV, 0, 0x20, 0, none);
}

static void views(const char *name, void *resource, DWORD slot, DWORD words, const DWORD *desc) {
    void *made = (void *)0x11, *back = NULL;
    DWORD before = count(resource);
    DWORD answer = SLOT(MAKE_VIEW, device, slot)(device, resource, desc, &made);
    put(" ");
    made = report(name, answer, made, slot, VIEW_DESC, words);
    if (made != NULL) {
        put_value("resource", count(resource) - before);
        SLOT(TAKE, made, VIEW_RESOURCE)(made, &back);
        put_value("same", back == resource);
        put_value("held", SLOT(COUNT, back, RELEASE)(back) - before);
        drop(made);
    }
}

static void all_views(void *resource) {
    if (resource != NULL) {
        done();
        views("srv", resource, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, 6, NULL);
        views("rtv", resource, DEVICE3_CREATE_RENDER_TARGET_VIEW, 5, NULL);
        views("dsv", resource, DEVICE3_CREATE_DEPTH_STENCIL_VIEW, 6, NULL);
        views("uav", resource, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, 5, NULL);
        put(" ");
        drop(resource);
    }
}

static void textures(void) {
    /* Unity の作る組: 幅・高さ・段・枚数・形・標本・質・使い方・結び先・CPU・その他。 */
    static const TEXTURE2 GOOD[] = {
        {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},          {4, 4, 3, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {4, 4, 0, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},          {16, 16, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {1, 1, 1, 6, 0x1C, 1, 0, 0, BIND_SRV, 0, MISC_CUBE},  {1, 1, 1, 6, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {1, 1, 1, 12, 0x1C, 1, 0, 0, BIND_SRV, 0, MISC_CUBE}, {256, 2, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {128, 128, 8, 1, 0x41, 1, 0, 0, BIND_SRV, 0, 0},      {4, 64, 1, 1, 0x41, 1, 0, 0, BIND_SRV, 0, 0},
        {1024, 1, 1, 1, 0x38, 1, 0, 0, BIND_SRV, 0, 0},       {1, 1, 1, 1, 0x1C, 1, 0, 3, 0, CPU_WRITE, 0},
        {256, 64, 1, 1, 0x38, 1, 0, 3, 0, CPU_WRITE, 0},      {64, 64, 1, 1, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0},
        {64, 64, 1, 1, 0x1C, 1, 0, 0, BIND_RTV, 0, 0},        {64, 64, 1, 1, 0x13, 1, 0, 0, BIND_DSV, 0, 0},
        {64, 64, 1, 1, 0x13, 1, 0, 0, BIND_DSV | BIND_SRV, 0, 0}, {64, 64, 1, 1, 0x14, 1, 0, 0, BIND_DSV, 0, 0},
        {64, 64, 1, 1, 0x2D, 1, 0, 0, BIND_DSV, 0, 0},        {64, 64, 1, 1, 0x1B, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0},
        {64, 64, 1, 1, 0x57, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0}, {64, 64, 1, 1, 0x1C, 4, 0, 0, BIND_RTV, 0, 0},
        {64, 64, 7, 1, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS}, {8, 8, 1, 1, 0x47, 1, 0, 0, BIND_SRV, 0, 0},
        {64, 64, 1, 1, 0x1C, 1, 0, 2, BIND_SRV, CPU_WRITE, 0}, {64, 64, 1, 2, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV | BIND_UAV, 0, 0},
        {64, 64, 1, 1, 0x1C, 1, 0, 0, 0, 0, 0},               {64, 64, 1, 1, 0x1C, 1, 0, 3, 0, CPU_READ, 0},
    };
    /* 誤った組。 */
    static const TEXTURE2 BAD[] = {
        {0, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},          {4, 0, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {16385, 1, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},      {4, 4, 4, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {4, 4, 1, 0, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},          {4, 4, 1, 2049, 0x1C, 1, 0, 0, BIND_SRV, 0, 0},
        {4, 4, 1, 1, 0, 1, 0, 0, BIND_SRV, 0, 0},             {4, 4, 1, 1, 0x100, 1, 0, 0, BIND_SRV, 0, 0},
        {4, 4, 1, 1, 0x1C, 0, 0, 0, BIND_SRV, 0, 0},          {4, 4, 1, 1, 0x1C, 1, 1, 0, BIND_SRV, 0, 0},
        {4, 4, 1, 1, 0x1C, 3, 0, 0, BIND_RTV, 0, 0},          {4, 4, 1, 1, 0x1C, 1, 0, 1, BIND_SRV, 0, 0},
        {4, 4, 3, 1, 0x1C, 1, 0, 2, BIND_SRV, CPU_WRITE, 0},  {4, 4, 1, 2, 0x1C, 1, 0, 2, BIND_SRV, CPU_WRITE, 0},
        {4, 4, 1, 1, 0x1C, 1, 0, 3, BIND_SRV, CPU_WRITE, 0},  {4, 4, 1, 1, 0x1C, 1, 0, 3, 0, 0, 0},
        {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, CPU_WRITE, 0},  {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_DSV, 0, 0},
        {4, 4, 1, 1, 0x47, 1, 0, 0, BIND_RTV, 0, 0},          {6, 4, 1, 1, 0x47, 1, 0, 0, BIND_SRV, 0, 0},
        {4, 4, 1, 5, 0x1C, 1, 0, 0, BIND_SRV, 0, MISC_CUBE},  {4, 8, 1, 6, 0x1C, 1, 0, 0, BIND_SRV, 0, MISC_CUBE},
        {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, MISC_MIPS},  {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_CB, 0, 0},
        {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_RTV | BIND_DSV, 0, 0},
    };
    DWORD i;
    for (i = 0; i < sizeof GOOD / sizeof GOOD[0]; i++) {
        all_views(texture("texture.good", &GOOD[i], 0));
    }
    for (i = 0; i < sizeof BAD / sizeof BAD[0]; i++) {
        drop(texture("texture.bad", &BAD[i], 0));
    }
    for (i = 0; i < 12; i++) {
        drop(texture("texture.filled", &GOOD[i], 1));
    }
}

static void volumes(void) {
    /* 幅・高さ・奥行き・段・形・使い方・結び先・CPU・その他。 */
    static const DWORD DESCS[][9] = {
        {1, 1, 1, 1, 0x1C, 0, BIND_SRV, 0, 0}, {4, 4, 16, 1, 0x41, 0, BIND_SRV, 0, 0}, {4, 4, 16, 0, 0x41, 0, BIND_SRV, 0, 0},
        {4, 4, 16, 6, 0x41, 0, BIND_SRV, 0, 0}, {0, 4, 4, 1, 0x1C, 0, BIND_SRV, 0, 0}, {4, 4, 0, 1, 0x1C, 0, BIND_SRV, 0, 0},
        {2049, 1, 1, 1, 0x1C, 0, BIND_SRV, 0, 0}, {4, 4, 4, 1, 0x1C, 0, BIND_RTV, 0, 0}, {4, 4, 4, 1, 0x13, 0, BIND_DSV, 0, 0},
        {4, 4, 4, 1, 0x1C, 2, BIND_SRV, CPU_WRITE, 0}, {4, 4, 4, 1, 0x1C, 3, 0, CPU_WRITE, 0},
    };
    DWORD i;
    for (i = 0; i < sizeof DESCS / sizeof DESCS[0]; i++) {
        void *made = (void *)0x11;
        DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, DESCS[i], NULL, &made);
        made = report("volume", answer, made, 0, RESOURCE_DESC, 9);
        kind(made);
        all_views(made);
    }
}

static void given_views(void) {
    static const TEXTURE2 CUBES = {4, 4, 3, 12, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_CUBE};
    static const TEXTURE2 TYPELESS = {64, 64, 1, 1, 0x1B, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0};
    static const TEXTURE2 DEPTH = {64, 64, 1, 1, 0x13, 1, 0, 0, BIND_SRV | BIND_DSV, 0, 0};
    /* 形・次元・四つの語 (最初の段・段・最初の枚・枚)。 */
    static const DWORD CUBE_VIEWS[][6] = {
        {0x1C, 9, 0, 3, 0, 0}, {0x1C, 9, 0, 0xFFFFFFFF, 0, 0}, {0x1C, 10, 0, 1, 0, 2}, {0x1C, 10, 1, 2, 6, 1}, {0x1C, 10, 0, 1, 6, 2},
        {0x1C, 5, 0, 1, 0, 12}, {0x1C, 5, 0, 1, 5, 0xFFFFFFFF}, {0x1C, 5, 0, 1, 0, 13}, {0x1C, 5, 3, 1, 0, 1}, {0x1C, 5, 0, 4, 0, 1},
        {0x1C, 5, 0, 0, 0, 1}, {0x1C, 4, 0, 1, 0, 0}, {0, 9, 0, 3, 0, 0}, {0x1D, 9, 0, 3, 0, 0}, {0x57, 9, 0, 3, 0, 0}, {0x1C, 8, 0, 1, 0, 0},
        {0x1C, 0, 0, 0, 0, 0}, {0x1C, 12, 0, 1, 0, 0}, {0x1C, 5, 1, 0xFFFFFFFF, 2, 3},
    };
    static const DWORD TYPED_VIEWS[][6] = {
        {0x1C, 4, 0, 1, 0, 0}, {0x1D, 4, 0, 1, 0, 0}, {0x1E, 4, 0, 1, 0, 0}, {0x1B, 4, 0, 1, 0, 0}, {0x57, 4, 0, 1, 0, 0}, {0x29, 4, 0, 1, 0, 0},
    };
    /* 形・次元・段・枚。 */
    static const DWORD TARGETS[][5] = {
        {0x1C, 4, 0, 0, 0}, {0x1D, 4, 0, 0, 0}, {0x1C, 4, 1, 0, 0}, {0x1C, 5, 0, 0, 1}, {0, 4, 0, 0, 0}, {0x1C, 5, 0, 0, 2}, {0x1C, 0, 0, 0, 0}, {0x57, 4, 0, 0, 0},
    };
    /* 形・次元・旗・段・枚。 */
    static const DWORD DEPTHS[][6] = {
        {0x14, 3, 0, 0, 0, 0}, {0x14, 3, 1, 0, 0, 0}, {0x14, 3, 3, 0, 0, 0}, {0x14, 3, 4, 0, 0, 0}, {0x28, 3, 0, 0, 0, 0}, {0, 3, 0, 0, 0, 0}, {0x14, 4, 0, 0, 0, 1}, {0x14, 3, 0, 1, 0, 0},
    };
    static const DWORD DEPTH_READS[][6] = {{0x15, 4, 0, 1, 0, 0}, {0x16, 4, 0, 1, 0, 0}, {0x14, 4, 0, 1, 0, 0}};
    DWORD i;
    void *made = texture("given.cubes", &CUBES, 0);
    done();
    for (i = 0; i < sizeof CUBE_VIEWS / sizeof CUBE_VIEWS[0]; i++) {
        views("srv", made, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, 6, CUBE_VIEWS[i]);
    }
    drop(made);
    made = texture("given.typeless", &TYPELESS, 0);
    done();
    for (i = 0; i < sizeof TYPED_VIEWS / sizeof TYPED_VIEWS[0]; i++) {
        views("srv", made, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, 6, TYPED_VIEWS[i]);
    }
    for (i = 0; i < sizeof TARGETS / sizeof TARGETS[0]; i++) {
        views("rtv", made, DEVICE3_CREATE_RENDER_TARGET_VIEW, 5, TARGETS[i]);
    }
    drop(made);
    made = texture("given.depth", &DEPTH, 0);
    done();
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        views("dsv", made, DEVICE3_CREATE_DEPTH_STENCIL_VIEW, 6, DEPTHS[i]);
    }
    for (i = 0; i < sizeof DEPTH_READS / sizeof DEPTH_READS[0]; i++) {
        views("srv", made, DEVICE3_CREATE_SHADER_RESOURCE_VIEW, 6, DEPTH_READS[i]);
    }
    drop(made);
}

typedef struct {
    const char *name;
    IID iid;
} NAMED;

static const NAMED NAMES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}},
    {"child", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"resource", {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}}},
    {"buffer", {0x48570b85, 0xd1ee, 0x4fcd, {0xa2, 0x50, 0xeb, 0x35, 0x07, 0x22, 0xb0, 0x37}}},
    {"texture2d", {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}}},
    {"texture3d", {0x037e866e, 0xf56d, 0x4357, {0xa8, 0xaf, 0x9d, 0xab, 0xbe, 0x6e, 0x25, 0x0e}}},
    {"view", {0x839d1216, 0xbb2e, 0x412b, {0xb7, 0xf4, 0xa9, 0xdb, 0xeb, 0xe0, 0x8e, 0xd1}}},
    {"srv", {0xb0e06fe0, 0x8192, 0x4e1a, {0xb1, 0xca, 0x36, 0xd7, 0x41, 0x47, 0x10, 0xb2}}},
    {"rtv", {0xdfdba067, 0x0b8d, 0x4865, {0x87, 0x5b, 0xd7, 0xb4, 0x51, 0x6c, 0xc1, 0x64}}},
    {"dsv", {0x9fdac92a, 0x1876, 0x48c3, {0xaf, 0xad, 0x25, 0xb9, 0x4f, 0x84, 0xa9, 0xb6}}},
    {"blend", {0x75b68faa, 0x347d, 0x4159, {0x8f, 0x45, 0xa0, 0x64, 0x0f, 0x01, 0xcd, 0x9a}}},
    {"blend1", {0xcc86fabe, 0xda55, 0x401d, {0x85, 0xe7, 0xe3, 0xc9, 0xde, 0x28, 0x77, 0xe9}}},
    {"depth", {0x03823efb, 0x8d8f, 0x4e1c, {0x9a, 0xa2, 0xf6, 0x4b, 0xb2, 0xcb, 0xfd, 0xf1}}},
    {"rasterizer", {0x9bb4ab81, 0xab1a, 0x4d8f, {0xb5, 0x06, 0xfc, 0x04, 0x20, 0x0b, 0x6e, 0xe7}}},
    {"rasterizer1", {0x1217d7a6, 0x5039, 0x418c, {0xb0, 0x42, 0x9c, 0xbe, 0x25, 0x6a, 0xfd, 0x6e}}},
    {"sampler", {0xda6fea51, 0x564c, 0x4487, {0x98, 0x10, 0xf0, 0xd0, 0xf9, 0xb4, 0xe3, 0xa5}}},
    {"async", {0x4b35d0cd, 0x1e15, 0x4258, {0x9c, 0x98, 0x1b, 0x13, 0x33, 0xf6, 0xdd, 0x3b}}},
    {"query", {0xd6c00747, 0x87b7, 0x425e, {0xb8, 0x4d, 0x44, 0xd1, 0x08, 0x56, 0x0a, 0xfd}}},
    {"predicate", {0x9eb576dd, 0x9f77, 0x4d86, {0x81, 0xaa, 0x8b, 0xab, 0x5f, 0xe4, 0x90, 0xe2}}},
    {"dxgi.object", {0xaec22fb8, 0x76f3, 0x4639, {0x9b, 0xe0, 0x28, 0xeb, 0x43, 0xa6, 0x7a, 0x2e}}},
    {"dxgi.child", {0x3d3e0379, 0xf9de, 0x4d58, {0xbb, 0x6c, 0x18, 0xd6, 0x29, 0x92, 0xf1, 0xa6}}},
    {"dxgi.resource", {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}}},
    {"dxgi.resource1", {0x30961379, 0x4609, 0x4a41, {0x99, 0x8e, 0x54, 0xfe, 0x56, 0x7e, 0xe0, 0xc1}}},
    {"dxgi.surface", {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}}},
    {"dxgi.surface1", {0x4ae63092, 0x6327, 0x4c1b, {0x80, 0xae, 0xbf, 0xe1, 0x2e, 0xa3, 0x2b, 0x86}}},
    {"dxgi.surface2", {0xaba496dd, 0xb617, 0x4cb8, {0xa8, 0x66, 0xbc, 0x44, 0xd7, 0xeb, 0x1f, 0xa2}}},
    {"dxgi.keyed", {0x9d8e1289, 0xd7b3, 0x465f, {0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d}}},
    {"multithread", {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"buffer10", {0x9b7e4c02, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"nothing", {0x5a5a5a5a, 0x5a5a, 0x5a5a, {0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a}}},
};

typedef DWORD(WINAPI *PRIVATE_SET)(void *object, const IID *name, DWORD size, const void *data);
typedef DWORD(WINAPI *PRIVATE_GET)(void *object, const IID *name, DWORD *size, void *data);

/* 物の QueryInterface・付けたデータ・持ち主。 */
static void inspect(const char *who, void *object) {
    static const IID NAME = {0x429b8c22, 0x9188, 0x4b0c, {0x87, 0x42, 0xac, 0xb0, 0xbf, 0x85, 0xc2, 0x00}};
    DWORD i, size, answer;
    void *owner = NULL;
    char data[16];
    put(who);
    put(" queries");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *got = (void *)0x11;
        DWORD base = count(object);
        answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, &NAMES[i].iid, &got);
        if (answer == 0) {
            put(" ");
            put(NAMES[i].name);
            put(got == object ? "=" : "~");
            put_hex(count(object) - base);
            SLOT(COUNT, got, RELEASE)(got);
        } else if (answer != 0x80004002 || got != NULL) {
            put(" ");
            put(NAMES[i].name);
            put_value("hr", answer);
            put_value("out", (DWORD)got);
        }
    }
    done();
    put(who);
    SLOT(TAKE, object, CHILD_DEVICE)(object, &owner);
    put_value("owner", owner == device);
    SLOT(COUNT, owner, RELEASE)(owner);
    size = 16;
    put_value("missing", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, data));
    put_value("size", size);
    put_value("remove", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 0, NULL));
    put_value("set", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 5, "abcde"));
    size = 0;
    put_value("ask", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, NULL));
    put_value("size", size);
    size = 4;
    fill(data, 16, 'z');
    data[15] = 0;
    put_value("short", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, data));
    put_value("size", size);
    size = 16;
    put_value("get", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, data));
    put_value("size", size);
    put(" ");
    put(data);
    put_value("replace", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 2, "xy"));
    size = 16;
    put_value("get", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, data));
    put_value("size", size);
    put_value("zero", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 0, "xy"));
    put_value("remove", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 0, NULL));
    put_value("again", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, 0, NULL));
    size = 16;
    put_value("gone", SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, data));
    done();
}

/* 状態を二度作り、同じ物かと説明を書く。 */
static void state(const char *name, DWORD slot, const DWORD *desc, DWORD words) {
    void *made = (void *)0x11, *again = (void *)0x11;
    DWORD answer = SLOT(MAKE, device, slot)(device, desc, &made);
    made = report(name, answer, made, slot, STATE_DESC, words);
    if (made != NULL) {
        SLOT(MAKE, device, slot)(device, desc, &again);
        put_value("again.same", again == made);
        put_value("again.release", SLOT(COUNT, again, RELEASE)(again));
        put_value("only", SLOT(MAKE, device, slot)(device, desc, NULL));
        drop(made);
    }
}

static void states(void) {
    /* 二つの全体の旗と、八つの描く先ごとの八つの語 (最後は書く色)。 */
    static DWORD blend[66], depth[13], raster[10], sampler[13];
    DWORD i, bad;
    state("blend.zero", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    for (i = 0; i < 8; i++) {
        DWORD *target = blend + 2 + i * 8;
        target[0] = 0;
        target[1] = 2;
        target[2] = 1;
        target[3] = 1;
        target[4] = 2;
        target[5] = 1;
        target[6] = 1;
        target[7] = 15;
    }
    state("blend.default", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[2] = 1;
    blend[3] = 5;
    blend[4] = 6;
    state("blend.alpha", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[2] = 2;
    state("blend.enable2", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[2] = 0;
    blend[3] = 5;
    blend[4] = 99;
    state("blend.off.garbage", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[2] = 1;
    state("blend.on.garbage", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[4] = 6;
    blend[12] = 7;
    state("blend.dependent.ignored", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[1] = 1;
    state("blend.independent", DEVICE3_CREATE_BLEND_STATE, blend, 66);
    blend[9] = 0x1F;
    state("blend.mask", DEVICE3_CREATE_BLEND_STATE, blend, 66);

    state("depth.zero", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);
    depth[0] = 1;
    depth[1] = 1;
    depth[2] = 2;
    state("depth.default.no_stencil", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);
    depth[4] = 0xFFFF;
    for (i = 5; i < 13; i += 4) {
        depth[i] = depth[i + 1] = depth[i + 2] = 1;
        depth[i + 3] = 8;
    }
    state("depth.default", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);
    depth[3] = 1;
    state("depth.stencil", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);
    depth[2] = 9;
    state("depth.bad", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);
    depth[0] = 0;
    state("depth.off.bad", DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth, 13);

    state("raster.zero", DEVICE3_CREATE_RASTERIZER_STATE, raster, 10);
    raster[0] = 3;
    raster[1] = 3;
    raster[6] = 1;
    state("raster.default", DEVICE3_CREATE_RASTERIZER_STATE, raster, 10);
    raster[2] = 5;
    raster[7] = 7;
    state("raster.bools", DEVICE3_CREATE_RASTERIZER_STATE, raster, 10);
    raster[1] = 0;
    state("raster.cull0", DEVICE3_CREATE_RASTERIZER_STATE, raster, 10);

    state("sampler.zero", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    sampler[0] = 0x15;
    sampler[1] = sampler[2] = sampler[3] = 3;
    sampler[5] = 1;
    sampler[6] = 1;
    sampler[11] = 0xFF7FFFFF;
    sampler[12] = 0x7F7FFFFF;
    state("sampler.default", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    sampler[5] = 16;
    sampler[6] = 4;
    state("sampler.ignored", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    sampler[0] = 0x55;
    state("sampler.anisotropic", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    sampler[5] = 17;
    state("sampler.anisotropy17", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    sampler[5] = 1;
    sampler[1] = 6;
    state("sampler.address6", DEVICE3_CREATE_SAMPLER_STATE, sampler, 13);
    for (bad = 0; bad < 18; bad++) {
        DWORD desc[2] = {bad, 0};
        void *made = (void *)0x11;
        DWORD answer = SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, desc, &made);
        put_value("index", bad);
        put(" ");
        made = report("query", answer, made, DEVICE3_CREATE_QUERY, QUERY_DESC, 2);
        if (made != NULL) {
            put_value("size", SLOT(COUNT, made, ASYNC_SIZE)(made));
        }
        drop(made);
    }
}

static void objects(void) {
    static const TEXTURE2 TARGET = {64, 64, 1, 1, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0};
    static const TEXTURE2 LAYERS = {64, 64, 2, 2, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0};
    static const TEXTURE2 DEPTH = {64, 64, 1, 1, 0x14, 1, 0, 0, BIND_DSV, 0, 0};
    static const DWORD BUFFER[6] = {64, USAGE_DYNAMIC, BIND_CB, CPU_WRITE, 0, 0};
    static const DWORD VOLUME[9] = {4, 4, 4, 1, 0x1C, 0, BIND_SRV, 0, 0};
    static const DWORD EVENT[2] = {0, 0}, PREDICATE[2] = {5, 0};
    static DWORD blend[66], raster[10] = {3, 3, 0, 0, 0, 0, 1, 0, 0, 0}, depth[13], sampler[13] = {0x15, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0};
    void *texture2, *made;
    DWORD i;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &TARGET, NULL, &texture2);
    inspect("target", texture2);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture2, NULL, &made);
    inspect("srv", made);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture2, NULL, &made);
    inspect("rtv", made);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &LAYERS, NULL, &made);
    inspect("layers", made);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &DEPTH, NULL, &texture2);
    inspect("depth", texture2);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, texture2, NULL, &made);
    inspect("dsv", made);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BUFFER, NULL, &made);
    inspect("buffer", made);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, VOLUME, NULL, &made);
    inspect("volume", made);
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, EVENT, &made);
    inspect("query", made);
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, PREDICATE, &made);
    inspect("predicate", made);
    for (i = 0; i < 8; i++) {
        blend[2 + i * 8 + 1] = blend[2 + i * 8 + 4] = 2;
        blend[2 + i * 8 + 2] = blend[2 + i * 8 + 3] = blend[2 + i * 8 + 5] = blend[2 + i * 8 + 6] = 1;
        blend[2 + i * 8 + 7] = 15;
    }
    SLOT(MAKE, device, DEVICE3_CREATE_BLEND_STATE)(device, blend, &made);
    inspect("blend", made);
    SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE)(device, raster, &made);
    inspect("rasterizer", made);
    depth[0] = depth[1] = depth[2] = 1;
    SLOT(MAKE, device, DEVICE3_CREATE_DEPTH_STENCIL_STATE)(device, depth, &made);
    inspect("depth_stencil", made);
    SLOT(MAKE, device, DEVICE3_CREATE_SAMPLER_STATE)(device, sampler, &made);
    inspect("sampler", made);
}

/* 出力の番地が NULL のとき。 */
static void nulls(void) {
    static const TEXTURE2 GOOD = {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0}, BAD = {0, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0};
    static const DWORD BUFFER[6] = {64, USAGE_DYNAMIC, BIND_CB, CPU_WRITE, 0, 0};
    static const DWORD VOLUME[9] = {4, 4, 4, 1, 0x1C, 0, BIND_SRV, 0, 0};
    static const DWORD EVENT[2] = {0, 0};
    void *made = NULL;
    put("null");
    put_value("texture", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &GOOD, NULL, NULL));
    put_value("texture.bad", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &BAD, NULL, NULL));
    put_value("texture.desc", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, NULL, NULL, &made));
    put_value("volume", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, VOLUME, NULL, NULL));
    put_value("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BUFFER, NULL, NULL));
    put_value("query", SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, EVENT, NULL));
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &GOOD, NULL, &made);
    put_value("srv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, NULL));
    put_value("rtv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, NULL, NULL));
    SLOT(COUNT, made, RELEASE)(made);
    made = (void *)0x11;
    put_value("srv.null", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, NULL, NULL, &made));
    put_value("out", (DWORD)made);
    done();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11make: start\r\n");
    open_device();
    device_before = count(device);
    SetLastError(1234u);
    buffers();
    textures();
    volumes();
    given_views();
    states();
    nulls();
    line("error", GetLastError());
    objects();
    put("d3d11make: end\r\n");
    ExitProcess(42);
}
