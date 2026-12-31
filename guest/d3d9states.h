/* 装置が覚える全ての値を書き、読んで比べる (`guest/d3d9block.c`、`guest/d3dxfxsave.c`)。`d3d9target.h` の後で取り込む。 */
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
