/*
 * Direct3D 9 の装置の Reset の規則 (d3d9): 通る設定と通らない設定、書き戻す語、持ったままで通るもの、戻る状態、失われた装置の方法の答え。
 */
#include "d3d9guard.h"

static HWND other;

static void *vertices;
static void *indices;
static void *texture;

static DWORD what(void *made) {
    return made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void parameters(DWORD *words) {
    d3d_fill(words, 14, 0);
    words[3] = 1;
    words[6] = 3;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[10] = 80;
}

/* Reset の答えと、書き戻した語と、装置の様子。 */
static DWORD reset(const char *name, DWORD *words) {
    void *back = NULL;
    void *chain = NULL;
    DWORD desc[14];
    DWORD hr, made;
    SetLastError(1234);
    hr = SLOT(CALL1, dev, DEVICE9_RESET)(dev, (DWORD)words);
    made = hr;
    put("reset.");
    line(name, hr);
    line(" error", GetLastError());
    words[7] = words[7] == 0 ? 0u : (words[7] == (DWORD)window ? 1u : 2u);
    d3d_words(" words", 0, words, 14);
    line(" level", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    line(" dev.refs", count_of(dev));
    if (hr != 0) {
        return made;
    }
    if (SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back) == 0) {
        hr = SLOT(CALL1, back, SURFACE9_GET_DESC)(back, (DWORD)desc);
        d3d_words(" back", hr, desc, 8);
        d3d_release(" back.release", back);
    }
    if (SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&chain) == 0) {
        d3d_fill(desc, 14, 0xCCCCCCCCu);
        hr = SLOT(CALL1, chain, SWAPCHAIN9_GET_PRESENT_PARAMETERS)(chain, (DWORD)desc);
        desc[7] = desc[7] == 0 ? 0u : (desc[7] == (DWORD)window ? 1u : 2u);
        d3d_words(" chain", hr, desc, 14);
        d3d_release(" chain.release", chain);
    }
    return made;
}

static void again(const char *name) {
    DWORD words[14];
    parameters(words);
    reset(name, words);
}

/* 設定の語 `at` を `value` に変えた Reset。通らなければ、次に通る設定で戻す。 */
static void changed(DWORD at, DWORD value) {
    DWORD words[14];
    parameters(words);
    words[at] = value;
    put("change.");
    put_hex(at);
    put(".");
    put_hex(at == 7 ? (value == 0 ? 0u : 2u) : value);
    put("\r\n");
    if (reset("changed", words) != 0) {
        again("restore");
    }
}

/* 裏の面と間隔と標本の数の組。 */
static void combined(DWORD count, DWORD sample, DWORD swap, DWORD interval) {
    DWORD words[14];
    parameters(words);
    words[3] = count;
    words[4] = sample;
    words[6] = swap;
    words[13] = interval;
    d3d_words("combine", 0, words, 14 - 7);
    if (reset("combined", words) != 0) {
        again("restore");
    }
}

/* 方法 `slot` の読む語。 */
static void got(const char *name, DWORD slot, DWORD count, DWORD a, DWORD b, DWORD size) {
    static DWORD words[256]; /* 色の表は 256 語 */
    DWORD hr;
    d3d_fill(words, 256, 0xCCCCCCCCu);
    if (count == 1) {
        hr = SLOT(CALL1, dev, slot)(dev, (DWORD)words);
    } else if (count == 2) {
        hr = SLOT(CALL2, dev, slot)(dev, a, (DWORD)words);
    } else {
        hr = SLOT(CALL3, dev, slot)(dev, a, b, (DWORD)words);
    }
    d3d_words(name, hr, words, size);
}

/* 据えた物の有る無し。 */
static void bound(const char *name, DWORD slot, DWORD count, DWORD a) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD more[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD words[3];
    DWORD hr;
    if (count == 1) {
        hr = SLOT(CALL1, dev, slot)(dev, (DWORD)&made);
    } else if (count == 2) {
        hr = SLOT(CALL2, dev, slot)(dev, a, (DWORD)&made);
    } else {
        hr = SLOT(CALL4, dev, slot)(dev, a, (DWORD)&made, (DWORD)&more[0], (DWORD)&more[1]);
    }
    words[0] = what(made);
    words[1] = more[0];
    words[2] = more[1];
    d3d_words(name, hr, words, 3);
    if (what(made) == 1) {
        SLOT(CALL0, made, D3D9_RELEASE)(made);
    }
}

/* 装置の状態の全部の種類を一つずつ。 */
static void state(const char *name) {
    static const DWORD STATES[] = {7, 9, 14, 15, 19, 20, 22, 23, 27, 28, 34, 60, 137, 139, 168, 174, 194};
    static DWORD colors[256];
    DWORD i;
    put("state.");
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof(STATES) / sizeof(STATES[0]); i++) {
        got(" render", DEVICE9_GET_RENDER_STATE, 2, STATES[i], 0, 1);
    }
    got(" viewport", DEVICE9_GET_VIEWPORT, 1, 0, 0, 6);
    got(" scissor", DEVICE9_GET_SCISSOR_RECT, 1, 0, 0, 4);
    got(" world", DEVICE9_GET_TRANSFORM, 2, 256, 0, 16);
    got(" projection", DEVICE9_GET_TRANSFORM, 2, 3, 0, 16);
    got(" material", DEVICE9_GET_MATERIAL, 1, 0, 0, 8);
    got(" light", DEVICE9_GET_LIGHT, 2, 1, 0, 8);
    got(" light.on", DEVICE9_GET_LIGHT_ENABLE, 2, 1, 0, 1);
    got(" plane", DEVICE9_GET_CLIP_PLANE, 2, 0, 0, 4);
    got(" clip", DEVICE9_GET_CLIP_STATUS, 1, 0, 0, 2);
    got(" stage", DEVICE9_GET_TEXTURE_STAGE_STATE, 3, 0, 1, 1);
    got(" sampler", DEVICE9_GET_SAMPLER_STATE, 3, 0, 6, 1);
    d3d_fill(colors, 256, 0xCCCCCCCCu);
    try_line(" palette", dev, DEVICE9_GET_PALETTE_ENTRIES, 2, 3, (DWORD)colors, 0, 0); /* 決めていない色の表を読むと例外 */
    d3d_words(" colors", 0, colors, 4);
    got(" palette.current", DEVICE9_GET_CURRENT_TEXTURE_PALETTE, 1, 0, 0, 1);
    got(" fvf", DEVICE9_GET_FVF, 1, 0, 0, 1);
    got(" frequency", DEVICE9_GET_STREAM_SOURCE_FREQ, 2, 0, 0, 1);
    line(" software", SLOT(CALL0, dev, DEVICE9_GET_SOFTWARE_VERTEX_PROCESSING)(dev));
    bound(" texture", DEVICE9_GET_TEXTURE, 2, 0);
    bound(" stream", DEVICE9_GET_STREAM_SOURCE, 4, 0);
    bound(" indices", DEVICE9_GET_INDICES, 1, 0);
    bound(" declaration", DEVICE9_GET_VERTEX_DECLARATION, 1, 0);
    bound(" target", DEVICE9_GET_RENDER_TARGET, 2, 0);
    bound(" depth", DEVICE9_GET_DEPTH_STENCIL_SURFACE, 1, 0);
    {
        float four[4] = {9, 9, 9, 9};
        DWORD hr = SLOT(CALL3, dev, DEVICE9_GET_VERTEX_SHADER_CONSTANT_F)(dev, 2, (DWORD)four, 1);
        d3d_words(" vertex.constant", hr, (const DWORD *)four, 4);
        hr = SLOT(CALL3, dev, DEVICE9_GET_PIXEL_SHADER_CONSTANT_F)(dev, 2, (DWORD)four, 1);
        d3d_words(" pixel.constant", hr, (const DWORD *)four, 4);
    }
}


/* 全部の種類の状態を、初めの値と違う値にする。資源は MANAGED。 */
static void disturb(void) {
    static const DWORD VIEW[6] = {4, 5, 20, 21, 0x3E800000u, 0x3F000000u};
    static const DWORD SCISSOR[4] = {1, 2, 30, 31};
    DWORD words[26];
    DWORD entries[256];
    DWORD i;
    for (i = 0; i < 16; i++) {
        words[i] = 0x3F800000u + i;
    }
    render_state(7, 0);
    render_state(15, 1);
    render_state(27, 1);
    render_state(60, 0x11223344u);
    render_state(137, 0);
    render_state(174, 1);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)VIEW);
    SLOT(CALL1, dev, DEVICE9_SET_SCISSOR_RECT)(dev, (DWORD)SCISSOR);
    SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 256, (DWORD)words);
    SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 3, (DWORD)words);
    SLOT(CALL2, dev, DEVICE9_SET_CLIP_PLANE)(dev, 0, (DWORD)words);
    for (i = 16; i < 26; i++) {
        words[i] = 0x3F800000u;
    }
    SLOT(CALL1, dev, DEVICE9_SET_MATERIAL)(dev, (DWORD)words);
    words[0] = 3;
    SLOT(CALL2, dev, DEVICE9_SET_LIGHT)(dev, 1, (DWORD)words);
    SLOT(CALL2, dev, DEVICE9_LIGHT_ENABLE)(dev, 1, 1);
    words[0] = 5;
    words[1] = 6;
    SLOT(CALL1, dev, DEVICE9_SET_CLIP_STATUS)(dev, (DWORD)words);
    stage_state(0, 1, 2);
    sampler_state(6, 2);
    for (i = 0; i < 256; i++) {
        entries[i] = i * 0x01010101u;
    }
    SLOT(CALL2, dev, DEVICE9_SET_PALETTE_ENTRIES)(dev, 3, (DWORD)entries);
    SLOT(CALL1, dev, DEVICE9_SET_CURRENT_TEXTURE_PALETTE)(dev, 3);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF);
    SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, (DWORD)vertices, 28, 28);
    SLOT(CALL2, dev, DEVICE9_SET_STREAM_SOURCE_FREQ)(dev, 0, 0x40000002u);
    SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)indices);
    SLOT(CALL3, dev, DEVICE9_SET_VERTEX_SHADER_CONSTANT_F)(dev, 2, (DWORD)words, 1);
    SLOT(CALL3, dev, DEVICE9_SET_PIXEL_SHADER_CONSTANT_F)(dev, 2, (DWORD)words, 1);
}

/* 失われた装置の、値を据える方法・写す方法・描く方法の答え。 */
static void lost_others(void) {
    static DWORD words[256];
    static const WORD ORDER[3] = {0, 1, 2};
    static const float FOUR[4] = {0, 0, 0, 0};
    static const DWORD VERTEX[] = {0xFFFE0101u, 0x0000001Fu, 0x80000000u, 0x900F0000u, 0x00000001u, 0xC00F0000u, 0x90E40000u, 0x0000FFFFu};
    static const DWORD PIXEL[] = {0xFFFF0101u, 0x00000001u, 0x800F0000u, 0x90E40000u, 0x0000FFFFu};
    static const DWORD ELEMENTS[] = {0x00000000u, 0x00090003u, 0x000000FFu, 0x00000011u};
    void *made = (void *)0xCCCCCCCCu;
    d3d_fill(words, 256, 0);
#define SAY1(name, slot, a) line(name, SLOT(CALL1, dev, slot)(dev, (DWORD)(a)));
#define SAY2(name, slot, a, b) line(name, SLOT(CALL2, dev, slot)(dev, (DWORD)(a), (DWORD)(b)));
#define SAY3(name, slot, a, b, c) line(name, SLOT(CALL3, dev, slot)(dev, (DWORD)(a), (DWORD)(b), (DWORD)(c)));
#define OUT(name, call)                                                                                                                                                                                                                        \
    made = (void *)0xCCCCCCCCu;                                                                                                                                                                                                                \
    line(name, call);                                                                                                                                                                                                                          \
    line(" out", what(made));                                                                                                                                                                                                                  \
    if (what(made) == 1) {                                                                                                                                                                                                                     \
        SLOT(CALL0, made, D3D9_RELEASE)(made);                                                                                                                                                                                                 \
    }
    OUT("lost.direct3d", SLOT(CALL1, dev, DEVICE9_GET_DIRECT3D)(dev, (DWORD)&made))
    SAY1("lost.caps", DEVICE9_GET_DEVICE_CAPS, words)
    d3d_fill(words, 256, 0xCCCCCCCCu);
    SAY1("lost.creation", DEVICE9_GET_CREATION_PARAMETERS, words)
    line(" first", words[0]);
    d3d_fill(words, 256, 0);
    line("lost.available", SLOT(CALL0, dev, DEVICE9_GET_AVAILABLE_TEXTURE_MEM)(dev) != 0);
    SAY1("lost.cursor", DEVICE9_SHOW_CURSOR, 0)
    SAY1("lost.dialog", DEVICE9_SET_DIALOG_BOX_MODE, 0)
    line("lost.update.surface", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)memory, 0, (DWORD)memory, 0));
    SAY2("lost.update.texture", DEVICE9_UPDATE_TEXTURE, texture, texture)
    SAY2("lost.read", DEVICE9_GET_RENDER_TARGET_DATA, memory, memory)
    line("lost.stretch", SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)memory, 0, (DWORD)memory, 0, 0));
    SAY2("lost.set.target", DEVICE9_SET_RENDER_TARGET, 0, memory)
    SAY1("lost.set.depth", DEVICE9_SET_DEPTH_STENCIL_SURFACE, 0)
    SAY2("lost.set.transform", DEVICE9_SET_TRANSFORM, 256, words)
    SAY2("lost.multiply", DEVICE9_MULTIPLY_TRANSFORM, 256, words)
    SAY1("lost.set.viewport", DEVICE9_SET_VIEWPORT, words)
    SAY1("lost.set.material", DEVICE9_SET_MATERIAL, words)
    SAY2("lost.set.light", DEVICE9_SET_LIGHT, 1, words)
    SAY2("lost.light.enable", DEVICE9_LIGHT_ENABLE, 1, 1)
    SAY2("lost.set.plane", DEVICE9_SET_CLIP_PLANE, 0, words)
    line("lost.record", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    OUT("lost.record.end", SLOT(CALL1, dev, DEVICE9_END_STATE_BLOCK)(dev, (DWORD)&made))
    SAY1("lost.set.clip", DEVICE9_SET_CLIP_STATUS, words)
    SAY2("lost.set.texture", DEVICE9_SET_TEXTURE, 0, 0)
    SAY3("lost.set.stage", DEVICE9_SET_TEXTURE_STAGE_STATE, 0, 1, 2)
    SAY3("lost.set.sampler", DEVICE9_SET_SAMPLER_STATE, 0, 6, 2)
    SAY2("lost.set.palette", DEVICE9_SET_PALETTE_ENTRIES, 3, words)
    SAY1("lost.set.current", DEVICE9_SET_CURRENT_TEXTURE_PALETTE, 3)
    SAY1("lost.set.scissor", DEVICE9_SET_SCISSOR_RECT, words)
    SAY1("lost.set.software", DEVICE9_SET_SOFTWARE_VERTEX_PROCESSING, 0)
    SAY1("lost.set.patch", DEVICE9_SET_N_PATCH_MODE, 0)
    SAY3("lost.primitive", DEVICE9_DRAW_PRIMITIVE, 4, 0, 1)
    line("lost.indexed", SLOT(CALL6, dev, DEVICE9_DRAW_INDEXED_PRIMITIVE)(dev, 4, 0, 0, 3, 0, 1));
    line("lost.indexed.up", SLOT(CALL8, dev, DEVICE9_DRAW_INDEXED_PRIMITIVE_UP)(dev, 4, 0, 3, 1, (DWORD)ORDER, 101, (DWORD)words, 28));
    OUT("lost.declaration", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_DECLARATION)(dev, (DWORD)ELEMENTS, (DWORD)&made))
    SAY1("lost.set.declaration", DEVICE9_SET_VERTEX_DECLARATION, 0)
    OUT("lost.vertex.shader", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, (DWORD)VERTEX, (DWORD)&made))
    SAY1("lost.set.vertex.shader", DEVICE9_SET_VERTEX_SHADER, 0)
    SAY3("lost.set.vertex.f", DEVICE9_SET_VERTEX_SHADER_CONSTANT_F, 0, FOUR, 1)
    SAY3("lost.set.vertex.i", DEVICE9_SET_VERTEX_SHADER_CONSTANT_I, 0, FOUR, 1)
    SAY3("lost.set.vertex.b", DEVICE9_SET_VERTEX_SHADER_CONSTANT_B, 0, FOUR, 1)
    line("lost.set.stream", SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, 0, 0, 0));
    SAY2("lost.set.frequency", DEVICE9_SET_STREAM_SOURCE_FREQ, 0, 1)
    SAY1("lost.set.indices", DEVICE9_SET_INDICES, 0)
    OUT("lost.pixel.shader", SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)PIXEL, (DWORD)&made))
    SAY1("lost.set.pixel.shader", DEVICE9_SET_PIXEL_SHADER, 0)
    SAY3("lost.set.pixel.f", DEVICE9_SET_PIXEL_SHADER_CONSTANT_F, 0, FOUR, 1)
    SAY3("lost.set.pixel.i", DEVICE9_SET_PIXEL_SHADER_CONSTANT_I, 0, FOUR, 1)
    SAY3("lost.set.pixel.b", DEVICE9_SET_PIXEL_SHADER_CONSTANT_B, 0, FOUR, 1)
    OUT("lost.cube", SLOT(CALL7, dev, DEVICE9_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&made, 0))
    OUT("lost.depth.surface", SLOT(CALL8, dev, DEVICE9_CREATE_DEPTH_STENCIL_SURFACE)(dev, 8, 8, 80, 0, 0, 0, (DWORD)&made, 0))
    {
        DWORD locked[2] = {0, 0};
        line("lost.lock.texture", SLOT(CALL4, texture, TEXTURE9_LOCK_RECT)(texture, 0, (DWORD)locked, 0, 0));
        line("lost.unlock.texture", SLOT(CALL1, texture, TEXTURE9_UNLOCK_RECT)(texture, 0));
        line("lost.lock.vertices", SLOT(CALL4, vertices, VERTEXBUFFER9_LOCK)(vertices, 0, 0, (DWORD)&locked[0], 0));
        line("lost.unlock.vertices", SLOT(CALL0, vertices, VERTEXBUFFER9_UNLOCK)(vertices));
        line("lost.desc", SLOT(CALL1, memory, SURFACE9_GET_DESC)(memory, (DWORD)words));
    }
}

/* 失われた装置の方法の答え。 */
static void lost(void) {
    DWORD words[16];
    void *made = (void *)0xCCCCCCCCu;
    float place[4] = {0, 0, 4, 4};
    CORNER list[3];
    DWORD i;
    for (i = 0; i < 3; i++) {
        corner(&list[i], (float)(i * 4), (float)(i == 1 ? 8 : 0), 0xFFFFFFFFu, place[0], place[1]);
    }
#define MAKE(name, call)                                                                                                                                                                                                                       \
    made = (void *)0xCCCCCCCCu;                                                                                                                                                                                                                \
    line(name, call);                                                                                                                                                                                                                          \
    line(" out", what(made));                                                                                                                                                                                                                  \
    if (what(made) == 1) {                                                                                                                                                                                                                     \
        SLOT(CALL0, made, D3D9_RELEASE)(made);                                                                                                                                                                                                 \
    }
    MAKE("lost.back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&made))
    MAKE("lost.chain", SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&made))
    MAKE("lost.target", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&made))
    MAKE("lost.depth", SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&made))
    MAKE("lost.texture.managed", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&made, 0))
    MAKE("lost.texture.system", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&made, 0))
    MAKE("lost.texture.default", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 16, 16, 1, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&made, 0))
    MAKE("lost.vertices", SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 64, 0, 0, MANAGED, (DWORD)&made, 0))
    MAKE("lost.indices", SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 64, 0, 101, MANAGED, (DWORD)&made, 0))
    MAKE("lost.plain", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&made, 0))
    MAKE("lost.render", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 8, 8, D3DFMT_X8R8G8B8, 0, 0, 0, (DWORD)&made, 0))
    MAKE("lost.block", SLOT(CALL2, dev, DEVICE9_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&made))
    MAKE("lost.query", SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 8, (DWORD)&made))
    line("lost.begin", SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev));
    line("lost.clear", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF112233u, 0x3F800000u, 0));
    line("lost.state", SLOT(CALL2, dev, DEVICE9_SET_RENDER_STATE)(dev, 137, 0));
    line("lost.state.get", SLOT(CALL2, dev, DEVICE9_GET_RENDER_STATE)(dev, 137, (DWORD)words));
    line(" value", words[0]);
    line("lost.fvf", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF));
    line("lost.viewport", SLOT(CALL1, dev, DEVICE9_GET_VIEWPORT)(dev, (DWORD)words));
    line("lost.draw", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)list, sizeof(CORNER)));
    line("lost.end", SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev));
    line("lost.present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    line("lost.fill", SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)memory, 0, 0));
    line("lost.memory", SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)words, 0, 0));
    line("lost.memory.end", SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory));
    line("lost.mode", SLOT(CALL2, dev, DEVICE9_GET_DISPLAY_MODE)(dev, 0, (DWORD)words));
    line("lost.raster", SLOT(CALL2, dev, DEVICE9_GET_RASTER_STATUS)(dev, 0, (DWORD)words));
    line("lost.chains", SLOT(CALL0, dev, DEVICE9_GET_NUMBER_OF_SWAP_CHAINS)(dev));
    lost_others();
    d3d_fill(words, 14, 0);
    words[0] = words[1] = 8;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = words[6] = words[8] = 1;
    words[7] = (DWORD)window;
    MAKE("lost.additional", SLOT(CALL2, dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&made))
}

static void *additional(DWORD count) {
    DWORD words[14];
    void *made = NULL;
    d3d_fill(words, 14, 0);
    words[0] = 32;
    words[1] = 24;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = count;
    words[6] = 1;
    words[7] = (DWORD)window;
    words[8] = 1;
    line("additional", SLOT(CALL2, dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&made));
    return made;
}

/* 持った物へ呼ぶ方法。 */
enum { HOLDS_NOTHING, HOLDS_CHAIN, HOLDS_BLOCK, HOLDS_QUERY, HOLDS_SURFACE, HOLDS_VERTICES };

static void probe(DWORD kind, void *made) {
    static DWORD words[16];
    void *back = (void *)0xCCCCCCCCu;
    if (kind == HOLDS_CHAIN) {
        line(" present", SLOT(CALL5, made, SWAPCHAIN9_PRESENT)(made, 0, 0, 0, 0, 0));
        line(" back", SLOT(CALL3, made, SWAPCHAIN9_GET_BACK_BUFFER)(made, 0, 0, (DWORD)&back));
        line(" out", what(back));
        line(" parameters", SLOT(CALL1, made, SWAPCHAIN9_GET_PRESENT_PARAMETERS)(made, (DWORD)words));
    } else if (kind == HOLDS_BLOCK) {
        line(" capture", SLOT(CALL0, made, STATEBLOCK9_CAPTURE)(made));
        line(" apply", SLOT(CALL0, made, STATEBLOCK9_APPLY)(made));
    } else if (kind == HOLDS_QUERY) {
        line(" issue", SLOT(CALL1, made, QUERY9_ISSUE)(made, 1));
        line(" data", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, 4, 1));
    } else if (kind == HOLDS_SURFACE) {
        line(" desc", SLOT(CALL1, made, SURFACE9_GET_DESC)(made, (DWORD)words));
    } else if (kind == HOLDS_VERTICES) {
        line(" lock", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 0, 0, (DWORD)&back, 0));
        line(" unlock", SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made));
    }
}

/* 物 `made` を持ったままの Reset。 */
static void holding(const char *name, void *made, DWORD kind) {
    DWORD words[14];
    put("hold.");
    put(name);
    line("", what(made));
    if (what(made) != 1) {
        return;
    }
    parameters(words);
    if (reset("holding", words) != 0) {
        probe(kind, made);
    }
    d3d_release(" release", made);
    line(" level", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    again("released");
}

static void *make_surface(DWORD slot, DWORD format) {
    void *made = NULL;
    SLOT(CALL8, dev, slot)(dev, 64, 48, format, 0, 0, 0, (DWORD)&made, 0);
    return made;
}

static void held(void) {
    void *made = NULL;
    void *seen = NULL;
    DWORD words[14];
    SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&made);
    again("chain");
    SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&seen);
    line("chain.same", seen == made);
    line("chain.refs", count_of(made));
    if (what(seen) == 1) {
        d3d_release("seen.release", seen);
    }
    d3d_release("chain.release", made);
    holding("additional", additional(1), HOLDS_CHAIN);
    made = NULL;
    SLOT(CALL2, dev, DEVICE9_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&made);
    holding("block", made, HOLDS_BLOCK);
    made = NULL;
    SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 8, (DWORD)&made);
    holding("query", made, HOLDS_QUERY);
    holding("depth", make_surface(DEVICE9_CREATE_DEPTH_STENCIL_SURFACE, 80), HOLDS_SURFACE);
    holding("render", make_surface(DEVICE9_CREATE_RENDER_TARGET, D3DFMT_X8R8G8B8), HOLDS_SURFACE);
    made = NULL;
    SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 64, 0, 0, DEFAULT, (DWORD)&made, 0);
    holding("vertices", made, HOLDS_VERTICES);
    made = NULL;
    SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 64, 0, 101, DEFAULT, (DWORD)&made, 0);
    holding("indices", made, HOLDS_NOTHING);
    made = NULL;
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, D3DFMT_X8R8G8B8, DEFAULT, (DWORD)&made, 0);
    holding("plain", made, HOLDS_SURFACE);
    holding("texture.system", texture_of(16, 16, 0, D3DFMT_A8R8G8B8, SYSTEMMEM), HOLDS_NOTHING);
    holding("texture.default", texture_of(16, 16, 0, D3DFMT_A8R8G8B8, DEFAULT), HOLDS_NOTHING);
    holding("texture.managed", texture_of(16, 16, 0, D3DFMT_A8R8G8B8, MANAGED), HOLDS_NOTHING);
    made = NULL;
    SLOT(CALL7, dev, DEVICE9_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, D3DFMT_A8R8G8B8, DEFAULT, (DWORD)&made, 0);
    holding("cube.default", made, HOLDS_NOTHING);
    made = NULL;
    SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&made);
    holding("back", made, HOLDS_SURFACE);
    {
        static const DWORD VERTEX[] = {0xFFFE0101u, 0x0000001Fu, 0x80000000u, 0x900F0000u, 0x00000001u, 0xC00F0000u, 0x90E40000u, 0x0000FFFFu};
        static const DWORD PIXEL[] = {0xFFFF0101u, 0x00000001u, 0x800F0000u, 0x90E40000u, 0x0000FFFFu};
        static const DWORD ELEMENTS[] = {0x00000000u, 0x00090003u, 0x000000FFu, 0x00000011u};
        made = NULL;
        SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, (DWORD)VERTEX, (DWORD)&made);
        holding("shader.vertex", made, HOLDS_NOTHING);
        made = NULL;
        SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)PIXEL, (DWORD)&made);
        holding("shader.pixel", made, HOLDS_NOTHING);
        made = NULL;
        SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_DECLARATION)(dev, (DWORD)ELEMENTS, (DWORD)&made);
        holding("declaration", made, HOLDS_NOTHING);
    }

    /* 据えてから放した DEFAULT の資源 */
    made = texture_of(16, 16, 0, D3DFMT_A8R8G8B8, DEFAULT);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)made);
    d3d_release("bound.release", made);
    again("bound.texture");
    bound("bound.texture", DEVICE9_GET_TEXTURE, 2, 0);
    made = make_surface(DEVICE9_CREATE_RENDER_TARGET, D3DFMT_X8R8G8B8);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)made);
    d3d_release("bound.release", made);
    again("bound.render");
    made = make_surface(DEVICE9_CREATE_DEPTH_STENCIL_SURFACE, 80);
    SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)made);
    d3d_release("bound.release", made);
    again("bound.depth");
    bound("bound.depth", DEVICE9_GET_DEPTH_STENCIL_SURFACE, 1, 0);

    /* 足したスワップチェーンを放し、その裏の面を据えたまま */
    made = additional(1);
    SLOT(CALL3, made, SWAPCHAIN9_GET_BACK_BUFFER)(made, 0, 0, (DWORD)&seen);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)seen);
    SLOT(CALL0, seen, SURFACE9_RELEASE)(seen);
    d3d_release("orphan.release", made);
    again("orphan");

    /* 自動の深度の面 */
    parameters(words);
    words[9] = 1;
    reset("automatic", words);
    bound("automatic.depth", DEVICE9_GET_DEPTH_STENCIL_SURFACE, 1, 0);
    line("automatic.write", (SLOT(CALL2, dev, DEVICE9_GET_RENDER_STATE)(dev, 7, (DWORD)words), words[0]));
    seen = NULL;
    SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&seen);
    again("automatic.held");
    d3d_release("automatic.release", seen);
    again("automatic.free");
    bound("automatic.none", DEVICE9_GET_DEPTH_STENCIL_SURFACE, 1, 0);

    /* 状態のブロックを記録している途中 */
    line("record", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    again("record");
    seen = (void *)0xCCCCCCCCu;
    line("record.end", SLOT(CALL1, dev, DEVICE9_END_STATE_BLOCK)(dev, (DWORD)&seen));
    if (what(seen) == 1) {
        d3d_release("record.release", seen);
    }
    again("record.after");
}

/* Reset の後の描く先の画素。 */
static void pixel(const char *name) {
    DWORD pitch;
    BYTE *bits;
    SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&target);
    bits = read_target(&pitch);
    line(name, word_at(bits, pitch, 3, 3));
    close_target();
    d3d_release(" release", target);
}

void entry(void) {
    static const DWORD CHANGES[][2] = {{2, D3DFMT_A8R8G8B8}, {2, 26}, {3, 0}, {3, 2}, {3, 4}, {4, 1}, {4, 2}, {5, 1}, {6, 0}, {6, 1}, {6, 4}, {6, 5}, {7, 0}, {7, 1}, {10, 22}, {11, 1}, {11, 2}, {11, 4}, {11, 8}, {11, 16}, {12, 60}, {13, 1}, {13, 2}, {13, 4}, {13, 8}, {13, 3}, {13, 0x80000000u}};
    static const DWORD COMBINED[][4] = {{1, 0, 1, 0}, {2, 0, 1, 0}, {3, 0, 1, 0}, {4, 0, 1, 0}, {4, 0, 2, 0}, {1, 2, 2, 0}, {1, 0, 1, 0x80000000u}, {1, 0, 1, 1}, {1, 0, 1, 1}, {1, 0, 1, 0}, {1, 0, 1, 1}};
    DWORD words[14];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9reset: start\r\n");
    open_device(64, 48);
    d3d_release("target.release", target);
    other = CreateWindowExA(0, "SakeD3d9target", "other", 0x80000000u, 0, 0, 40, 30, NULL, NULL, GetModuleHandleA(NULL), NULL);
    texture = texture_of(16, 16, 0, D3DFMT_A8R8G8B8, MANAGED);
    line("vertices", SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 256, 0, CORNER_FVF, MANAGED, (DWORD)&vertices, 0));
    line("indices", SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 64, 0, 101, MANAGED, (DWORD)&indices, 0));
    /* 決めていない色の表の GetPaletteEntries は Windows がアクセス違反で落ちる。 */
    {
        static const DWORD COLORS[256];
        line("palette", SLOT(CALL2, dev, DEVICE9_SET_PALETTE_ENTRIES)(dev, 3, (DWORD)COLORS));
    }
    state("fresh");
    disturb();
    state("disturbed");
    clear_target(0xFF102030u);
    pixel("pixel.before");
    again("success");
    state("success");
    pixel("pixel.after");
    disturb();
    parameters(words);
    words[2] = 0x7FFFFFFFu;
    reset("failure", words);
    state("failure");
    lost();
    again("recover");
    state("recover");
    for (i = 0; i < sizeof(CHANGES) / sizeof(CHANGES[0]); i++) {
        changed(CHANGES[i][0], CHANGES[i][0] == 7 && CHANGES[i][1] == 1 ? (DWORD)other : CHANGES[i][1]);
    }
    for (i = 0; i < sizeof(COMBINED) / sizeof(COMBINED[0]); i++) {
        combined(COMBINED[i][0], COMBINED[i][1], COMBINED[i][2], COMBINED[i][3]);
    }
    held();
    d3d_release("texture.release", texture);
    d3d_release("vertices.release", vertices);
    d3d_release("indices.release", indices);
    d3d_release("memory.release", memory);
    d3d_release("dev.release", dev);
    d3d_release("d3d.release", d3d);
    put("d3d9reset: end\r\n");
    ExitProcess(42);
}
