/*
 * 標本の番号 16 から後 (D3DDMAPSAMPLER の 256、D3DVERTEXTEXTURESAMPLER0 からの 257..260) の、状態とテクスチャの読み書きと、
 * 状態のブロックが覚えて戻すもの。
 */
#include "d3d9target.h"

static DWORD call2(DWORD slot, DWORD a, DWORD b) {
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

static void *textures[2];

/* 標本 `sampler` の 1 番から 13 番の状態を読んで書く。 */
static void states_of(const char *name, DWORD sampler) {
    DWORD words[13];
    DWORD state, hr = 0;
    for (state = 1; state <= 13; state++) {
        words[state - 1] = 0xCCCCCCCCu;
        hr |= call3(DEVICE9_GET_SAMPLER_STATE, sampler, state, (DWORD)&words[state - 1]);
    }
    d3d_words(name, hr, words, 13);
}

static void texture_at(const char *name, DWORD sampler) {
    void *texture = (void *)0xCCCCCCCCu;
    DWORD words[2];
    DWORD hr = call2(DEVICE9_GET_TEXTURE, sampler, (DWORD)&texture);
    words[0] = texture == NULL ? 0 : (texture == textures[0] ? 1 : (texture == textures[1] ? 2 : 3));
    if (words[0] == 1 || words[0] == 2) {
        SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    }
    words[1] = count_of(textures[0]);
    d3d_words(name, hr, words, 2);
}

static const DWORD numbers[] = {15, 16, 17, 255, 256, 257, 258, 259, 260, 261, 0xFFFFFFFFu};

/* 標本 256..260 の状態とテクスチャを `which` の値にする。 */
static void give_vertex(DWORD which) {
    DWORD sampler, state;
    for (sampler = 256; sampler <= 260; sampler++) {
        for (state = 1; state <= 13; state++) {
            call3(DEVICE9_SET_SAMPLER_STATE, sampler, state, 1 + which);
        }
        call2(DEVICE9_SET_TEXTURE, sampler, (DWORD)textures[which]);
    }
}

static void vertex_values(const char *name) {
    DWORD sampler;
    put(name);
    put("\r\n");
    for (sampler = 256; sampler <= 260; sampler++) {
        states_of("states", sampler);
        texture_at("texture", sampler);
    }
}

static void applied(const char *name, void *block) {
    line("apply", SLOT(CALL0, block, STATEBLOCK9_APPLY)(block));
    vertex_values(name);
    SLOT(CALL0, block, D3D9_RELEASE)(block);
}

void entry(void) {
    DWORD i, type;
    void *block;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9vsampler: start\r\n");
    open_device(64, 48);
    for (i = 0; i < 2; i++) {
        textures[i] = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    }
    for (i = 0; i < sizeof numbers / sizeof numbers[0]; i++) {
        line("sampler", numbers[i]);
        states_of("initial", numbers[i]);
        texture_at("initial.texture", numbers[i]);
        line("set", call3(DEVICE9_SET_SAMPLER_STATE, numbers[i], 6, 2));
        states_of("after", numbers[i]);
        line("set.texture", call2(DEVICE9_SET_TEXTURE, numbers[i], (DWORD)textures[0]));
        texture_at("after.texture", numbers[i]);
        line("clear.texture", call2(DEVICE9_SET_TEXTURE, numbers[i], 0));
    }
    for (type = 1; type <= 3; type++) {
        line("type", type);
        give_vertex(0);
        block = NULL;
        line("create", call2(DEVICE9_CREATE_STATE_BLOCK, type, (DWORD)&block));
        give_vertex(1);
        if (block != NULL) {
            applied("created", block);
        }
    }
    give_vertex(0);
    line("begin", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    call3(DEVICE9_SET_SAMPLER_STATE, 257, 6, 3);
    call2(DEVICE9_SET_TEXTURE, 258, (DWORD)textures[1]);
    block = NULL;
    line("end", SLOT(CALL1, dev, DEVICE9_END_STATE_BLOCK)(dev, (DWORD)&block));
    give_vertex(1);
    if (block != NULL) {
        applied("recorded", block);
    }
    put("d3d9vsampler: end\r\n");
    ExitProcess(42);
}
