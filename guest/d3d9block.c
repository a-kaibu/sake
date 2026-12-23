/*
 * Direct3D 9 の状態のブロックの規則 (d3d9): 種類 (ALL・PIXELSTATE・VERTEXSTATE) ごとに覚える値、Capture と Apply、設定を記録する
 * BeginStateBlock と EndStateBlock、記録の間の設定と読みの答え、覚えた資源の参照の数。
 */
#include "d3d9target.h"

typedef float(WINAPI *FLOAT_CALL0)(void *self);

static DWORD call1(DWORD slot, DWORD a) {
    return SLOT(CALL1, dev, slot)(dev, a);
}

static DWORD call2(DWORD slot, DWORD a, DWORD b) {
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

/* 二通りの資源。 */
static void *textures[2];
static void *buffers[2];
static void *indices[2];
static void *declarations[2];

/* 装置が覚える値の種類。 */
enum {
    RENDER,
    STAGE,
    SAMPLER,
    TEXTURE,
    TRANSFORM,
    MATERIAL,
    LIGHT,
    LIGHT_ON,
    PLANE,
    VIEWPORT,
    SCISSOR,
    PATCH,
    STREAM,
    STREAM_PLACE,
    FREQUENCY,
    INDICES,
    DECLARATION,
    VERTEX_FLOAT,
    VERTEX_INT,
    VERTEX_BOOL,
    PIXEL_FLOAT,
    PIXEL_INT,
    PIXEL_BOOL,
    PALETTE_NOW,
    CLIP_STATUS,
    KINDS,
};

typedef struct {
    const char *name;
    DWORD count;
} KIND;

static const KIND kinds[KINDS] = {
    {"render", 210}, {"stage", 8 * 33}, {"sampler", 16 * 14}, {"texture", 16}, {"transform", 512}, {"material", 1}, {"light", 3},
    {"light.on", 3}, {"plane", 6}, {"viewport", 1}, {"scissor", 1}, {"patch", 1}, {"stream", 16}, {"stream.place", 16},
    {"frequency", 16}, {"indices", 1}, {"declaration", 1}, {"vertex.float", 256}, {"vertex.int", 16}, {"vertex.bool", 16},
    {"pixel.float", 224}, {"pixel.int", 16}, {"pixel.bool", 16}, {"palette", 1}, {"clip.status", 1},
};

static int is_transform(DWORD index) {
    return index == 2 || index == 3 || (index >= 16 && index < 24) || index == 256 || index == 257 || index == 511;
}

/* 種類 `kind` の値の語の数の上限。 */
static DWORD words_of(DWORD kind) {
    return kind == TRANSFORM || kind == MATERIAL || kind == LIGHT ? 26 : 6;
}

/* 種類 `kind` の `index` 番を `which` (0 か 1) の値にする。 */
static DWORD give(DWORD kind, DWORD index, DWORD which) {
    DWORD words[26];
    DWORD i;
    d3d_fill(words, words_of(kind), 0x3F800000u + (which << 20) + index);
    switch (kind) {
    case RENDER:
        return call2(DEVICE9_SET_RENDER_STATE, index, 1 + which);
    case STAGE:
        return call3(DEVICE9_SET_TEXTURE_STAGE_STATE, index / 33, index % 33, 1 + which);
    case SAMPLER:
        return call3(DEVICE9_SET_SAMPLER_STATE, index / 14, index % 14, 1 + which);
    case TEXTURE:
        return call2(DEVICE9_SET_TEXTURE, index, (DWORD)textures[which]);
    case TRANSFORM:
        return is_transform(index) ? call2(DEVICE9_SET_TRANSFORM, index, (DWORD)words) : 0;
    case MATERIAL:
        return call1(DEVICE9_SET_MATERIAL, (DWORD)words);
    case LIGHT:
        words[0] = 1;
        return call2(DEVICE9_SET_LIGHT, index, (DWORD)words);
    case LIGHT_ON:
        return call2(DEVICE9_LIGHT_ENABLE, index, which);
    case PLANE:
        return call2(DEVICE9_SET_CLIP_PLANE, index, (DWORD)words);
    case VIEWPORT:
        for (i = 0; i < 4; i++) {
            words[i] = 1 + i + 10 * which;
        }
        words[4] = 0;
        words[5] = 0x3F800000u;
        return call1(DEVICE9_SET_VIEWPORT, (DWORD)words);
    case SCISSOR:
        words[0] = words[1] = 0;
        words[2] = words[3] = 5 + which;
        return call1(DEVICE9_SET_SCISSOR_RECT, (DWORD)words);
    case PATCH:
        return call1(DEVICE9_SET_N_PATCH_MODE, words[0]);
    case STREAM:
    case STREAM_PLACE:
        return SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, index, (DWORD)buffers[which], 4 * which, 16 + 4 * which);
    case FREQUENCY:
        return call2(DEVICE9_SET_STREAM_SOURCE_FREQ, index, 1 + which);
    case INDICES:
        return call1(DEVICE9_SET_INDICES, (DWORD)indices[which]);
    case DECLARATION:
        return call1(DEVICE9_SET_VERTEX_DECLARATION, (DWORD)declarations[which]);
    case VERTEX_FLOAT:
        return call3(DEVICE9_SET_VERTEX_SHADER_CONSTANT_F, index, (DWORD)words, 1);
    case VERTEX_INT:
        return call3(DEVICE9_SET_VERTEX_SHADER_CONSTANT_I, index, (DWORD)words, 1);
    case VERTEX_BOOL:
        words[0] = which;
        return call3(DEVICE9_SET_VERTEX_SHADER_CONSTANT_B, index, (DWORD)words, 1);
    case PIXEL_FLOAT:
        return call3(DEVICE9_SET_PIXEL_SHADER_CONSTANT_F, index, (DWORD)words, 1);
    case PIXEL_INT:
        return call3(DEVICE9_SET_PIXEL_SHADER_CONSTANT_I, index, (DWORD)words, 1);
    case PIXEL_BOOL:
        words[0] = which;
        return call3(DEVICE9_SET_PIXEL_SHADER_CONSTANT_B, index, (DWORD)words, 1);
    case PALETTE_NOW:
        return call1(DEVICE9_SET_CURRENT_TEXTURE_PALETTE, 1 + which);
    case CLIP_STATUS:
        return call1(DEVICE9_SET_CLIP_STATUS, (DWORD)words);
    }
    return 0xCCCCCCCCu;
}

/* 種類 `kind` の `index` 番の値を一語にまとめる。読めなければ 0xCCCCCCCC。資源は 0・1、NULL は 2、他は 3。 */
static DWORD take(DWORD kind, DWORD index) {
    DWORD words[26];
    DWORD hr = 1;
    void *made = NULL;
    void *const *known = NULL;
    float mode;
    DWORD hash = 0x811C9DC5u;
    DWORD i;
    d3d_fill(words, words_of(kind), 0);
    switch (kind) {
    case RENDER:
        hr = call2(DEVICE9_GET_RENDER_STATE, index, (DWORD)words);
        break;
    case STAGE:
        hr = call3(DEVICE9_GET_TEXTURE_STAGE_STATE, index / 33, index % 33, (DWORD)words);
        break;
    case SAMPLER:
        hr = call3(DEVICE9_GET_SAMPLER_STATE, index / 14, index % 14, (DWORD)words);
        break;
    case TEXTURE:
        hr = call2(DEVICE9_GET_TEXTURE, index, (DWORD)&made);
        known = textures;
        break;
    case TRANSFORM:
        hr = is_transform(index) ? call2(DEVICE9_GET_TRANSFORM, index, (DWORD)words) : 1;
        break;
    case MATERIAL:
        hr = call1(DEVICE9_GET_MATERIAL, (DWORD)words);
        break;
    case LIGHT:
        hr = call2(DEVICE9_GET_LIGHT, index, (DWORD)words);
        break;
    case LIGHT_ON:
        hr = call2(DEVICE9_GET_LIGHT_ENABLE, index, (DWORD)words);
        break;
    case PLANE:
        hr = call2(DEVICE9_GET_CLIP_PLANE, index, (DWORD)words);
        break;
    case VIEWPORT:
        hr = call1(DEVICE9_GET_VIEWPORT, (DWORD)words);
        break;
    case SCISSOR:
        hr = call1(DEVICE9_GET_SCISSOR_RECT, (DWORD)words);
        break;
    case PATCH:
        mode = SLOT(FLOAT_CALL0, dev, DEVICE9_GET_N_PATCH_MODE)(dev);
        words[0] = *(DWORD *)&mode;
        hr = 0;
        break;
    case STREAM:
        hr = SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, index, (DWORD)&made, (DWORD)&words[0], (DWORD)&words[1]);
        known = buffers;
        break;
    case STREAM_PLACE:
        hr = SLOT(CALL4, dev, DEVICE9_GET_STREAM_SOURCE)(dev, index, (DWORD)&made, (DWORD)&words[0], (DWORD)&words[1]);
        if (made != NULL) {
            SLOT(CALL0, made, D3D9_RELEASE)(made);
        }
        break;
    case FREQUENCY:
        hr = call2(DEVICE9_GET_STREAM_SOURCE_FREQ, index, (DWORD)words);
        break;
    case INDICES:
        hr = call1(DEVICE9_GET_INDICES, (DWORD)&made);
        known = indices;
        break;
    case DECLARATION:
        hr = call1(DEVICE9_GET_VERTEX_DECLARATION, (DWORD)&made);
        known = declarations;
        break;
    case VERTEX_FLOAT:
        hr = call3(DEVICE9_GET_VERTEX_SHADER_CONSTANT_F, index, (DWORD)words, 1);
        break;
    case VERTEX_INT:
        hr = call3(DEVICE9_GET_VERTEX_SHADER_CONSTANT_I, index, (DWORD)words, 1);
        break;
    case VERTEX_BOOL:
        hr = call3(DEVICE9_GET_VERTEX_SHADER_CONSTANT_B, index, (DWORD)words, 1);
        break;
    case PIXEL_FLOAT:
        hr = call3(DEVICE9_GET_PIXEL_SHADER_CONSTANT_F, index, (DWORD)words, 1);
        break;
    case PIXEL_INT:
        hr = call3(DEVICE9_GET_PIXEL_SHADER_CONSTANT_I, index, (DWORD)words, 1);
        break;
    case PIXEL_BOOL:
        hr = call3(DEVICE9_GET_PIXEL_SHADER_CONSTANT_B, index, (DWORD)words, 1);
        break;
    case PALETTE_NOW:
        hr = call1(DEVICE9_GET_CURRENT_TEXTURE_PALETTE, (DWORD)words);
        break;
    case CLIP_STATUS:
        hr = call1(DEVICE9_GET_CLIP_STATUS, (DWORD)words);
        break;
    }
    if (hr != 0) {
        return 0xCCCCCCCCu;
    }
    if (known != NULL) {
        if (made == NULL) {
            return 2;
        }
        SLOT(CALL0, made, D3D9_RELEASE)(made);
        return made == known[0] ? 0u : (made == known[1] ? 1u : 3u);
    }
    for (i = 0; i < words_of(kind); i++) {
        hash = (hash ^ words[i]) * 0x01000193u;
    }
    return hash;
}

/* 全ての値を `which` にする。 */
static void give_all(DWORD which) {
    DWORD kind, index;
    for (kind = 0; kind < KINDS; kind++) {
        for (index = 0; index < kinds[kind].count; index++) {
            give(kind, index, which);
        }
    }
}

/* 全ての値を並べる。 */
static DWORD take_all(DWORD *into) {
    DWORD kind, index, at = 0;
    for (kind = 0; kind < KINDS; kind++) {
        for (index = 0; index < kinds[kind].count; index++) {
            into[at++] = take(kind, index);
        }
    }
    return at;
}

#define MOST 2048
static DWORD values[2][MOST];
static DWORD now[MOST];

/* 今の値が `like` の値と同じ番号の範囲を、種類ごとに一行で書く。二つの値で同じ番号 (読めないもの) は飛ばす。 */
static void same_as(const char *name, const DWORD *like, const DWORD *unlike) {
    DWORD kind, index, at = 0;
    take_all(now);
    for (kind = 0; kind < KINDS; kind++) {
        DWORD start = 0xFFFFFFFFu;
        DWORD odd = 0;
        put(name);
        put(".");
        put(kinds[kind].name);
        put("=");
        for (index = 0; index <= kinds[kind].count; index++) {
            int in = 0;
            if (index < kinds[kind].count) {
                if (like[at] == unlike[at]) {
                    at++;
                    continue;
                }
                in = now[at] == like[at];
                odd += !in && now[at] != unlike[at];
                at++;
            }
            if (in && start == 0xFFFFFFFFu) {
                start = index;
                put(" ");
                put_hex(index);
            } else if (!in && start != 0xFFFFFFFFu) {
                put("-");
                put_hex(index);
                start = 0xFFFFFFFFu;
            }
        }
        if (odd != 0) {
            put(" odd ");
            put_hex(odd);
        }
        put("\r\n");
    }
}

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
