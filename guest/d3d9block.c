/*
 * Direct3D 9 の状態のブロックの規則 (d3d9): 種類 (ALL・PIXELSTATE・VERTEXSTATE) ごとに覚える値、Capture と Apply、設定を記録する
 * BeginStateBlock と EndStateBlock、記録の間の設定と読みの答え、覚えた資源の参照の数。
 */
#include "d3d9target.h"

#include "d3d9states.h"

static DWORD capture(void *block) {
    return SLOT(CALL0, block, STATEBLOCK9_CAPTURE)(block);
}

static DWORD apply(void *block) {
    return SLOT(CALL0, block, STATEBLOCK9_APPLY)(block);
}

static void resource_refs(const char *name) {
    DWORD words[9];
    DWORD i;
    for (i = 0; i < 2; i++) {
        words[i] = count_of(textures[i]);
        words[2 + i] = count_of(buffers[i]);
        words[4 + i] = count_of(indices[i]);
        words[6 + i] = count_of(declarations[i]);
    }
    words[8] = count_of(dev);
    d3d_words(name, 0, words, 9);
}

/* 範囲の要約に収まらない値そのもの: 後ろの半分のシェーダーの定数と、頂点の流れの始まりと間。 */
static void odd_values(const char *name) {
    static const DWORD spots[] = {0, 127, 128, 200, 223, 255};
    DWORD words[4];
    DWORD i;
    for (i = 0; i < 6; i++) {
        d3d_fill(words, 4, 0xCCCCCCCCu);
        put(name);
        put(".vertex.");
        put_hex(spots[i]);
        d3d_words("", call3(DEVICE9_GET_VERTEX_SHADER_CONSTANT_F, spots[i], (DWORD)words, 1), words, 4);
    }
    for (i = 0; i < 5; i++) {
        d3d_fill(words, 4, 0xCCCCCCCCu);
        put(name);
        put(".pixel.");
        put_hex(spots[i]);
        d3d_words("", call3(DEVICE9_GET_PIXEL_SHADER_CONSTANT_F, spots[i], (DWORD)words, 1), words, 4);
    }
    for (i = 0; i < 16; i += 5) {
        void *made = NULL;
        d3d_fill(words, 4, 0xCCCCCCCCu);
        put(name);
        put(".place.");
        put_hex(i);
        d3d_words("", SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, i, (DWORD)&made, (DWORD)&words[0], (DWORD)&words[1]), words, 2);
        if (made != NULL) {
            SLOT(CALL0, made, D3D9_RELEASE)(made);
        }
    }
}

static void typed(DWORD type) {
    void *block = (void *)0xCCCCCCCCu;
    void *made = NULL;
    line("type", type);
    give_all(0);
    line("create", call2(DEVICE9_CREATE_STATE_BLOCK, type, (DWORD)&block));
    if (block == NULL || block == (void *)0xCCCCCCCCu) {
        line("create.out", (DWORD)block);
        return;
    }
    resource_refs("create.refs");
    line("device", SLOT(CALL1, block, STATEBLOCK9_GET_DEVICE)(block, (DWORD)&made));
    line("device.same", made == dev);
    d3d_release("device.release", made);
    give_all(1);
    line("apply", apply(block));
    same_as("applied", values[0], values[1]);
    odd_values("applied");
    give_all(1);
    line("capture", capture(block));
    give_all(0);
    line("apply", apply(block));
    same_as("captured", values[1], values[0]);
    odd_values("captured");
    d3d_release("block.release", block);
}

/* 記録: 決まった設定だけを覚え、記録の間は装置の値を変えない。 */
static void recorded(void) {
    static const DWORD picks[][2] = {
        {RENDER, 7}, {RENDER, 27}, {STAGE, 1}, {STAGE, 34}, {SAMPLER, 5}, {TEXTURE, 0}, {TEXTURE, 3}, {TRANSFORM, 2}, {TRANSFORM, 256},
        {MATERIAL, 0}, {LIGHT, 1}, {LIGHT_ON, 1}, {PLANE, 2}, {VIEWPORT, 0}, {SCISSOR, 0}, {PATCH, 0}, {STREAM, 0}, {STREAM, 2},
        {FREQUENCY, 1}, {INDICES, 0}, {DECLARATION, 0}, {VERTEX_FLOAT, 4}, {VERTEX_INT, 3}, {VERTEX_BOOL, 2}, {PIXEL_FLOAT, 5},
        {PIXEL_INT, 6}, {PIXEL_BOOL, 7}, {PALETTE_NOW, 0}, {CLIP_STATUS, 0},
    };
    void *block = (void *)0xCCCCCCCCu;
    void *other = (void *)0xCCCCCCCCu;
    void *empty = (void *)0xCCCCCCCCu;
    DWORD i;
    line("recorded", 0);
    line("end.first", call1(DEVICE9_END_STATE_BLOCK, (DWORD)&block));
    line("end.first.out", (DWORD)block);
    give_all(1);
    call2(DEVICE9_CREATE_STATE_BLOCK, 1, (DWORD)&other);
    line("begin", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    line("begin.again", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    line("begin.create", call2(DEVICE9_CREATE_STATE_BLOCK, 1, (DWORD)&empty));
    line("begin.create.out", empty == NULL ? 0u : (empty == (void *)0xCCCCCCCCu ? 2u : 1u));
    if (other != NULL) {
        line("begin.apply", apply(other));
        line("begin.capture", capture(other));
    }
    for (i = 0; i < sizeof(picks) / sizeof(picks[0]); i++) {
        put("pick.");
        put(kinds[picks[i][0]].name);
        line("", give(picks[i][0], picks[i][1], 0));
    }
    resource_refs("begin.refs");
    same_as("recording", values[0], values[1]);
    line("end", call1(DEVICE9_END_STATE_BLOCK, (DWORD)&block));
    line("end.refs", count_of(block));
    resource_refs("end.refs.all");
    same_as("ended", values[0], values[1]);
    line("apply", apply(block));
    same_as("applied", values[0], values[1]);
    /* 覚えた欄だけを取り直す。 */
    give_all(1);
    line("capture", capture(block));
    give_all(0);
    line("apply", apply(block));
    same_as("captured", values[1], values[0]);
    odd_values("recorded");
    /* 空の記録。 */
    line("begin", SLOT(CALL0, dev, DEVICE9_BEGIN_STATE_BLOCK)(dev));
    line("end.empty", call1(DEVICE9_END_STATE_BLOCK, (DWORD)&empty));
    line("apply.empty", apply(empty));
    line("capture.empty", capture(empty));
    d3d_release("empty.release", empty);
    d3d_release("other.release", other);
    d3d_release("block.release", block);
}

static void unset(void) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        call2(DEVICE9_SET_TEXTURE, i, 0);
        SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, i, 0, 0, 0);
    }
    call1(DEVICE9_SET_INDICES, 0);
    call1(DEVICE9_SET_FVF, 0x144);
}

/* 覚えた資源は、ゲストが返しても、ブロックが消えるまで残る。 */
static void kept(void) {
    void *texture = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    void *block = NULL;
    void *got = NULL;
    unset();
    line("kept.set", call2(DEVICE9_SET_TEXTURE, 0, (DWORD)texture));
    line("kept.create", call2(DEVICE9_CREATE_STATE_BLOCK, 1, (DWORD)&block));
    line("kept.unset", call2(DEVICE9_SET_TEXTURE, 0, 0));
    line("kept.refs", count_of(texture));
    line("kept.device", count_of(dev));
    d3d_release("kept.release", texture);
    line("kept.device", count_of(dev));
    line("kept.apply", apply(block));
    line("kept.get", call2(DEVICE9_GET_TEXTURE, 0, (DWORD)&got));
    line("kept.same", got == texture);
    if (got != NULL) {
        d3d_release("kept.release", got);
    }
    line("kept.unset", call2(DEVICE9_SET_TEXTURE, 0, 0));
    d3d_release("kept.block", block);
    line("kept.device", count_of(dev));
}

void entry(void) {
    static const DWORD lists[2][6] = {
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x000A0004u, 0xFFu, 0x11u},
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x00050001u, 0xFFu, 0x11u},
    };
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9block: start\r\n");
    open_device(64, 48);
    SetLastError(1234);
    for (i = 0; i < 2; i++) {
        textures[i] = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
        SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 112, 0, 0, MANAGED, (DWORD)&buffers[i], 0);
        SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 112, 0, 101, MANAGED, (DWORD)&indices[i], 0);
        call2(DEVICE9_CREATE_VERTEX_DECLARATION, (DWORD)lists[i], (DWORD)&declarations[i]);
    }
    /* 色を決めていない番号の表を選ぶと、実機ではプロセスが落ちる。 */
    for (i = 1; i < 3; i++) {
        static const DWORD colors[256];
        line("palette", call2(DEVICE9_SET_PALETTE_ENTRIES, i, (DWORD)colors));
    }
    give_all(0);
    line("values", take_all(values[0]));
    give_all(1);
    take_all(values[1]);
    for (i = 0; i < 5; i++) {
        typed(i);
    }
    recorded();
    kept();
    resource_refs("refs");
    for (i = 0; i < 2; i++) {
        d3d_release("texture.release", textures[i]);
        d3d_release("buffer.release", buffers[i]);
        d3d_release("indices.release", indices[i]);
        d3d_release("declaration.release", declarations[i]);
    }
    line("error", GetLastError());
    close_device();
    put("d3d9block: end\r\n");
    ExitProcess(42);
}
