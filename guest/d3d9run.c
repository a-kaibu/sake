/*
 * 据えた頂点とピクセルのシェーダーで描く縦断シナリオ (d3d9 の SetVertexShader・GetVertexShader・SetPixelShader・GetPixelShader と描画)。
 *
 * 据えることの答えと参照の数の後、一つの命令だけのシェーダーを決まった引数で動かし、A32B32G32R32F の描く先に出た値をビットのまま書く。
 * 頂点シェーダーの命令の答えは、三つの頂点で同じ値のテクスチャ座標としてピクセルシェーダーが受け、そのまま出す。
 */
#include "d3d9target.h"

#define FLOATS 116u
#define SIDE 8u

typedef struct {
    const char *name;
    DWORD op;
    DWORD sources;
    DWORD scalar; /* 1 なら引数はどれも .w の一成分 */
    DWORD mask;
} OP;

static const OP PIXEL_OPS[] = {
    {"mov", 1, 1, 0, 15}, {"add", 2, 2, 0, 15}, {"sub", 3, 2, 0, 15}, {"mad", 4, 3, 0, 15}, {"mul", 5, 2, 0, 15},
    {"rcp", 6, 1, 1, 15}, {"rsq", 7, 1, 1, 15}, {"dp3", 8, 2, 0, 15}, {"dp4", 9, 2, 0, 15}, {"min", 10, 2, 0, 15},
    {"max", 11, 2, 0, 15}, {"exp", 14, 1, 1, 15}, {"log", 15, 1, 1, 15}, {"lrp", 18, 3, 0, 15}, {"frc", 19, 1, 0, 15},
    {"pow", 32, 2, 1, 15}, {"crs", 33, 2, 0, 7}, {"abs", 35, 1, 0, 15}, {"nrm", 36, 1, 0, 15}, {"cmp", 88, 3, 0, 15},
};

static const OP VERTEX_OPS[] = {
    {"mov", 1, 1, 0, 15}, {"add", 2, 2, 0, 15}, {"sub", 3, 2, 0, 15}, {"mad", 4, 3, 0, 15}, {"mul", 5, 2, 0, 15},
    {"rcp", 6, 1, 1, 15}, {"rsq", 7, 1, 1, 15}, {"dp3", 8, 2, 0, 15}, {"dp4", 9, 2, 0, 15}, {"min", 10, 2, 0, 15},
    {"max", 11, 2, 0, 15}, {"slt", 12, 2, 0, 15}, {"sge", 13, 2, 0, 15}, {"exp", 14, 1, 1, 15}, {"log", 15, 1, 1, 15},
    {"lit", 16, 1, 0, 15}, {"dst", 17, 2, 0, 15}, {"lrp", 18, 3, 0, 15}, {"frc", 19, 1, 0, 15}, {"pow", 32, 2, 1, 15},
    {"crs", 33, 2, 0, 7}, {"abs", 35, 1, 0, 15}, {"nrm", 36, 1, 0, 15}, {"expp", 78, 1, 1, 15}, {"logp", 79, 1, 1, 15},
};

/* 三つの引数の組。普通の値、符号と端数、特別な値。 */
static const DWORD VALUES[][12] = {
    {0x3F800000u, 0x40000000u, 0x40400000u, 0x40800000u, 0x3F000000u, 0x3E800000u, 0x3DCCCCCDu, 0x3FC00000u, 0x3EAAAAABu, 0x3F2AAAABu, 0x40A00000u, 0x40E00000u},
    {0xBF99999Au, 0x3FB504F3u, 0xC0490FDBu, 0x402DF854u, 0x40133333u, 0xBF333333u, 0x3FCCCCCDu, 0xBE4CCCCDu, 0xBF000000u, 0x41200000u, 0xC1C80000u, 0x3C23D70Au},
    {0x00000000u, 0x80000000u, 0x3F7FFFFFu, 0xBF800000u, 0x80000000u, 0x00000000u, 0x3F800001u, 0x40400000u, 0x7F7FFFFFu, 0x3F800000u, 0x80000000u, 0x00000000u},
    {0x7F800000u, 0xFF800000u, 0x7FC00000u, 0x00000001u, 0x3F800000u, 0x7F800000u, 0x3F800000u, 0x7F7FFFFFu, 0x7F800000u, 0x7FC00000u, 0x00800000u, 0x80000001u},
    {0x42F70000u, 0x4B189680u, 0xCB189680u, 0x43000000u, 0x3A83126Fu, 0x358637BDu, 0x447A0000u, 0x3E99999Au, 0x3F19999Au, 0xC47A0000u, 0x3F666666u, 0xC2FE0000u},
    {0x3F800000u, 0x3F000000u, 0xBF000000u, 0xC3170000u, 0x40000000u, 0x40000000u, 0xC0000000u, 0x7F800000u, 0x3F800000u, 0x00000000u, 0x3F800000u, 0xFF800000u},
};
#define SETS (sizeof(VALUES) / sizeof(VALUES[0]))

/* (0, 0) から広がる、面を覆う一枚の三角形の、変換の済んだ位置。 */
static const float COVER[3][4] = {{-1.0f, 1.0f, 0.5f, 1.0f}, {3.0f, 1.0f, 0.5f, 1.0f}, {-1.0f, -3.0f, 0.5f, 1.0f}};

static const DWORD PASS_VS[] = {
    0xFFFE0200u, 0x0200001Fu, 0x80000000u, 0x900F0000u, 0x02000001u, 0xC00F0000u, 0x90E40000u, 0x0000FFFFu,
};
static const DWORD PASS_PS[] = {
    0xFFFF0200u, 0x0200001Fu, 0x80000000u, 0xB00F0000u, 0x02000001u, 0x800F0000u, 0xB0E40000u, 0x02000001u, 0x800F0800u, 0x80E40000u, 0x0000FFFFu,
};

static void *floats;
static void *readable;
static DWORD code[64];

static void *vertex_shader(const DWORD *words) {
    void *made = NULL;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, (DWORD)words, (DWORD)&made);
    if (hr != 0) {
        line(" vertex.failed", hr);
        return NULL;
    }
    return made;
}

static void *pixel_shader(const DWORD *words) {
    void *made = NULL;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)words, (DWORD)&made);
    if (hr != 0) {
        line(" pixel.failed", hr);
        return NULL;
    }
    return made;
}

static DWORD set_vertex(void *shader) {
    return SLOT(CALL1, dev, DEVICE9_SET_VERTEX_SHADER)(dev, (DWORD)shader);
}

static DWORD set_pixel(void *shader) {
    return SLOT(CALL1, dev, DEVICE9_SET_PIXEL_SHADER)(dev, (DWORD)shader);
}

/* 引数を r1 から r3 へ移し、`op` を r0 に掛ける命令の列を `code` の `at` から書く。 */
static DWORD body(const OP *op, DWORD at) {
    DWORD i;
    DWORD swizzle = op->scalar ? 0x80FF0000u : 0x80E40000u;
    if (op->mask != 15) {
        code[at++] = 0x02000001u;
        code[at++] = 0x800F0000u;
        code[at++] = 0xA0E40004u;
    }
    for (i = 1; i <= op->sources; i++) {
        code[at++] = 0x02000001u;
        code[at++] = 0x800F0000u | i;
        code[at++] = 0xA0E40000u | i;
    }
    code[at++] = op->op | (op->sources + 1) << 24;
    code[at++] = 0x80000000u | op->mask << 16;
    for (i = 1; i <= op->sources; i++) {
        code[at++] = swizzle | i;
    }
    return at;
}

static void show(const char *name) {
    DWORD locked[2] = {0, 0};
    DWORD hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)floats, (DWORD)readable);
    if (hr == 0) {
        hr = SLOT(CALL3, readable, SURFACE9_LOCK_RECT)(readable, (DWORD)locked, 0, 0x10);
    }
    if (hr != 0) {
        line(" read.failed", hr);
        return;
    }
    d3d_words(name, 0, (const DWORD *)(locked[1] + 3 * locked[0]) + 4 * 4, 4);
    SLOT(CALL0, readable, SURFACE9_UNLOCK_RECT)(readable);
}

static DWORD cover(void) {
    DWORD hr;
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)COVER, sizeof(COVER[0]));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    return hr;
}

static void run(const OP *op, DWORD slot) {
    DWORD i;
    put(op->name);
    put("\r\n");
    for (i = 0; i < SETS; i++) {
        SLOT(CALL3, dev, slot)(dev, 1, (DWORD)VALUES[i], 3);
        if (cover() != 0) {
            put(" draw.failed\r\n");
        }
        show(" out");
    }
}

static void pixels(void) {
    DWORD i, at;
    void *made;
    put("pixel ops\r\n");
    for (i = 0; i < sizeof(PIXEL_OPS) / sizeof(PIXEL_OPS[0]); i++) {
        code[0] = 0xFFFF0200u;
        at = body(&PIXEL_OPS[i], 1);
        code[at++] = 0x02000001u;
        code[at++] = 0x800F0800u;
        code[at++] = 0x80E40000u;
        code[at] = 0x0000FFFFu;
        made = pixel_shader(code);
        if (made != NULL) {
            set_pixel(made);
            run(&PIXEL_OPS[i], DEVICE9_SET_PIXEL_SHADER_CONSTANT_F);
            set_pixel(NULL);
            d3d_release(" release", made);
        }
    }
}

static void vertices(void) {
    DWORD i, at;
    void *made;
    void *pass = pixel_shader(PASS_PS);
    put("vertex ops\r\n");
    set_pixel(pass);
    for (i = 0; i < sizeof(VERTEX_OPS) / sizeof(VERTEX_OPS[0]); i++) {
        for (at = 0; at < 7; at++) {
            code[at] = PASS_VS[at];
        }
        at = body(&VERTEX_OPS[i], at);
        code[at++] = 0x02000001u;
        code[at++] = 0xE00F0000u;
        code[at++] = 0x80E40000u;
        code[at] = 0x0000FFFFu;
        made = vertex_shader(code);
        if (made != NULL) {
            set_vertex(made);
            run(&VERTEX_OPS[i], DEVICE9_SET_VERTEX_SHADER_CONSTANT_F);
            set_vertex(NULL);
            d3d_release(" release", made);
        }
    }
    set_pixel(NULL);
    d3d_release("pass.release", pass);
}

/* 据えることの答え、参照の数、読み戻し。`create` の種類のシェーダー。 */
static void binding(const char *name, void *made, DWORD set, DWORD get) {
    void *found = (void *)0xCCCCCCCCu;
    put(name);
    put("\r\n");
    line(" get.none", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" found", (DWORD)found);
    line(" dev.refs", count_of(dev));
    SetLastError(1234);
    line(" set", SLOT(CALL1, dev, set)(dev, (DWORD)made));
    line(" error", GetLastError());
    line(" refs", count_of(made));
    line(" set.again", SLOT(CALL1, dev, set)(dev, (DWORD)made));
    line(" refs", count_of(made));
    line(" dev.refs", count_of(dev));
    line(" get", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" same", found == made);
    line(" refs", count_of(made));
    d3d_release(" found.release", found);
    d3d_release(" made.release", made);
    line(" dev.refs", count_of(dev));
    found = (void *)0xCCCCCCCCu;
    line(" get.kept", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" same", found == made);
    d3d_release(" found.release", found);
    line(" set.none", SLOT(CALL1, dev, set)(dev, 0));
    line(" dev.refs", count_of(dev));
    line(" get.null", SLOT(CALL1, dev, get)(dev, 0));
}

void entry(void) {
    void *pass;
    static const DWORD SIXTEENTH[4] = {0x3D800000u, 0x3E000000u, 0x3E800000u, 0x3F000000u};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9run: start\r\n");
    open_device(SIDE, SIDE);
    binding("vertex", vertex_shader(PASS_VS), DEVICE9_SET_VERTEX_SHADER, DEVICE9_GET_VERTEX_SHADER);
    binding("pixel", pixel_shader(PASS_PS), DEVICE9_SET_PIXEL_SHADER, DEVICE9_GET_PIXEL_SHADER);
    line("floats", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, SIDE, SIDE, FLOATS, 0, 0, 0, (DWORD)&floats, 0));
    line("readable", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, SIDE, SIDE, FLOATS, SYSTEMMEM, (DWORD)&readable, 0));
    line("target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)floats));
    render_state(22, 1);
    render_state(7, 0);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x4002u);
    pass = vertex_shader(PASS_VS);
    set_vertex(pass);
    SLOT(CALL3, dev, DEVICE9_SET_PIXEL_SHADER_CONSTANT_F)(dev, 4, (DWORD)SIXTEENTH, 1);
    SLOT(CALL3, dev, DEVICE9_SET_VERTEX_SHADER_CONSTANT_F)(dev, 4, (DWORD)SIXTEENTH, 1);
    pixels();
    set_vertex(NULL);
    d3d_release("pass.release", pass);
    vertices();
    line("target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target));
    d3d_release("readable.release", readable);
    d3d_release("floats.release", floats);
    close_device();
    put("d3d9run: end\r\n");
    ExitProcess(42);
}
