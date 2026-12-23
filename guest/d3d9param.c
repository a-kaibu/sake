/*
 * Direct3D 9 の装置が覚える値の規則 (d3d9): 材質・灯り・切る面・切った結果・切り抜く矩形・テクスチャの色の表・頂点の処理の場所・
 * N パッチ・ガンマ・行列の積・頂点の流れの繰り返し・シェーダーの定数。始めの値、設定の答え、読んだ値、断る番号を書く。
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

/* 番号の付いた名前と答えと `count` 語。 */
static void indexed(const char *name, DWORD index, DWORD hr, const DWORD *words, DWORD count) {
    put(name);
    put(".");
    put_hex(index);
    d3d_words("", hr, words, count);
}

/* `count` 語を、一語ずつ違う乱数の値にする。 */
static void random_words(DWORD *words, DWORD count, DWORD seed) {
    DWORD i;
    for (i = 0; i < count; i++) {
        words[i] = noise(i, seed);
    }
}

static void material(void) {
    DWORD words[17];
    d3d_fill(words, 17, 0xCCCCCCCCu);
    d3d_words("material.first", call1(DEVICE9_GET_MATERIAL, (DWORD)words), words, 17);
    random_words(words, 17, 1);
    line("material.set", call1(DEVICE9_SET_MATERIAL, (DWORD)words));
    d3d_fill(words, 17, 0xCCCCCCCCu);
    d3d_words("material.get", call1(DEVICE9_GET_MATERIAL, (DWORD)words), words, 17);
}

static void light_get(DWORD index) {
    DWORD words[26];
    d3d_fill(words, 26, 0xCCCCCCCCu);
    indexed("light", index, call2(DEVICE9_GET_LIGHT, index, (DWORD)words), words, 26);
    words[0] = 0xCCCCCCCCu;
    indexed("light.enable", index, call2(DEVICE9_GET_LIGHT_ENABLE, index, (DWORD)words), words, 1);
}

static void light_set(DWORD index, DWORD type) {
    DWORD words[26];
    random_words(words, 26, index + 100 * type);
    words[0] = type;
    put("type.");
    put_hex(type);
    indexed(".light.set", index, call2(DEVICE9_SET_LIGHT, index, (DWORD)words), words, 0);
    light_get(index);
}

static void lights(void) {
    static const DWORD on[] = {1, 2, 0, 0x80000000u, 1};
    DWORD i;
    light_get(0);
    for (i = 0; i < 6; i++) {
        light_set(0, i);
    }
    light_set(1, 1);
    /* 灯りを決めずに点ける。 */
    indexed("light.on", 3, call2(DEVICE9_LIGHT_ENABLE, 3, 1), NULL, 0);
    light_get(3);
    indexed("light.on", 5, call2(DEVICE9_LIGHT_ENABLE, 5, 0), NULL, 0);
    light_get(5);
    for (i = 0; i < 5; i++) {
        indexed("light.on", 0, call2(DEVICE9_LIGHT_ENABLE, 0, on[i]), NULL, 0);
        light_get(0);
    }
    light_set(0, 3);
    light_set(1000, 3);
    indexed("light.on", 1000, call2(DEVICE9_LIGHT_ENABLE, 1000, 1), NULL, 0);
    light_get(1000);
    light_get(999);
    /* 同時に点けられる数 (8) を越える。 */
    for (i = 20; i < 30; i++) {
        indexed("light.many", i, call2(DEVICE9_LIGHT_ENABLE, i, 1), NULL, 0);
    }
    light_get(29);
}

static void planes(void) {
    static const DWORD masks[] = {0, 1, 0x20, 0x3F, 0x40, 0x100, 0xFFFFFFFFu};
    DWORD words[4];
    DWORD i;
    for (i = 0; i < 8; i++) {
        d3d_fill(words, 4, 0xCCCCCCCCu);
        indexed("plane.first", i, call2(DEVICE9_GET_CLIP_PLANE, i, (DWORD)words), words, 4);
    }
    for (i = 0; i < 6; i++) {
        random_words(words, 4, 40 + i);
        indexed("plane.set", i, call2(DEVICE9_SET_CLIP_PLANE, i, (DWORD)words), words, 4);
    }
    for (i = 0; i < 6; i++) {
        d3d_fill(words, 4, 0xCCCCCCCCu);
        indexed("plane.get", i, call2(DEVICE9_GET_CLIP_PLANE, i, (DWORD)words), words, 4);
    }
    for (i = 0; i < 7; i++) {
        words[0] = 0xCCCCCCCCu;
        indexed("plane.enable", masks[i], call2(DEVICE9_SET_RENDER_STATE, 152, masks[i]), words, 0);
        indexed("plane.enabled", masks[i], call2(DEVICE9_GET_RENDER_STATE, 152, (DWORD)words), words, 1);
    }
    call2(DEVICE9_SET_RENDER_STATE, 152, 0);
}

static void clip_status_set(DWORD joined, DWORD common) {
    DWORD words[2] = {joined, common};
    DWORD hr = call1(DEVICE9_SET_CLIP_STATUS, (DWORD)words);
    line("clip.set", hr);
    d3d_fill(words, 2, 0xCCCCCCCCu);
    d3d_words("clip.get", call1(DEVICE9_GET_CLIP_STATUS, (DWORD)words), words, 2);
}

static void clip_status(void) {
    DWORD words[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    d3d_words("clip.first", call1(DEVICE9_GET_CLIP_STATUS, (DWORD)words), words, 2);
    clip_status_set(0, 0xFFFFFFFFu);
    clip_status_set(0x12345678u, 0x9ABCDEF0u);
    clip_status_set(0, 0);
}

static void scissor_get(const char *name) {
    DWORD words[4];
    d3d_fill(words, 4, 0xCCCCCCCCu);
    d3d_words(name, call1(DEVICE9_GET_SCISSOR_RECT, (DWORD)words), words, 4);
}

static void scissors(void) {
    static const int rects[][4] = {
        {1, 2, 30, 40}, {0, 0, 64, 48}, {0, 0, 65, 48}, {0, 0, 64, 49}, {-1, 0, 10, 10}, {0, -1, 10, 10}, {5, 5, 5, 9},
        {5, 5, 9, 5}, {9, 5, 5, 9}, {5, 9, 9, 5}, {100, 100, 200, 200}, {-20, -20, -10, -10}, {3, 4, 20, 21},
    };
    void *other = texture_of(32, 16, 1, D3DFMT_X8R8G8B8, DEFAULT);
    void *level = NULL;
    DWORD i;
    scissor_get("scissor.first");
    for (i = 0; i < 13; i++) {
        indexed("scissor.set", i, call1(DEVICE9_SET_SCISSOR_RECT, (DWORD)rects[i]), NULL, 0);
        scissor_get("scissor.get");
    }
    /* 描く先と視野を変えたとき。 */
    SLOT(CALL2, other, TEXTURE9_GET_SURFACE_LEVEL)(other, 0, (DWORD)&level);
    line("scissor.target", call2(DEVICE9_SET_RENDER_TARGET, 0, (DWORD)level));
    scissor_get("scissor.small");
    line("scissor.set.small", call1(DEVICE9_SET_SCISSOR_RECT, (DWORD)rects[1]));
    scissor_get("scissor.get");
    line("scissor.target", call2(DEVICE9_SET_RENDER_TARGET, 0, (DWORD)target));
    scissor_get("scissor.back");
    call1(DEVICE9_SET_SCISSOR_RECT, (DWORD)rects[0]);
    {
        DWORD view[6] = {2, 3, 20, 10, 0, 0x3F800000u};
        line("scissor.viewport", call1(DEVICE9_SET_VIEWPORT, (DWORD)view));
    }
    scissor_get("scissor.after");
    line("scissor.target.same", call2(DEVICE9_SET_RENDER_TARGET, 0, (DWORD)target));
    scissor_get("scissor.after");
    d3d_release("scissor.level", level);
    d3d_release("scissor.texture", other);
}

/* 色を決めていない番号を選ぶと、実機ではプロセスが落ちる。 */
static void palettes(void) {
    static DWORD colors[256];
    static DWORD got[256];
    static const DWORD numbers[] = {0, 1, 7, 255, 65535};
    DWORD i, k, same;
    DWORD current = 0xCCCCCCCCu;
    d3d_words("palette.current.first", call1(DEVICE9_GET_CURRENT_TEXTURE_PALETTE, (DWORD)&current), &current, 1);
    for (i = 0; i < 5; i++) {
        random_words(colors, 256, 300 + i);
        for (k = 0; k < 256; k++) {
            colors[k] |= i == 1 ? 0 : 0xFF000000u;
        }
        indexed("palette.set", numbers[i], call2(DEVICE9_SET_PALETTE_ENTRIES, numbers[i], (DWORD)colors), NULL, 0);
        d3d_fill(got, 256, 0xCCCCCCCCu);
        indexed("palette.get", numbers[i], call2(DEVICE9_GET_PALETTE_ENTRIES, numbers[i], (DWORD)got), got, 4);
        same = 0;
        for (k = 0; k < 256; k++) {
            same += got[k] == colors[k];
        }
        indexed("palette.same", numbers[i], 0, &same, 1);
        indexed("palette.use", numbers[i], call1(DEVICE9_SET_CURRENT_TEXTURE_PALETTE, numbers[i]), NULL, 0);
        d3d_words("palette.current", call1(DEVICE9_GET_CURRENT_TEXTURE_PALETTE, (DWORD)&current), &current, 1);
    }
}

static void processing(void) {
    static const float patches[] = {1.0f, 0.5f, 0.0f, 4.0f, -1.0f, 100.0f};
    float mode;
    DWORD i;
    line("software.first", SLOT(CALL0, dev, DEVICE9_GET_SOFTWARE_VERTEX_PROCESSING)(dev));
    line("software.on", call1(DEVICE9_SET_SOFTWARE_VERTEX_PROCESSING, 1));
    line("software.get", SLOT(CALL0, dev, DEVICE9_GET_SOFTWARE_VERTEX_PROCESSING)(dev));
    line("software.off", call1(DEVICE9_SET_SOFTWARE_VERTEX_PROCESSING, 0));
    line("software.get", SLOT(CALL0, dev, DEVICE9_GET_SOFTWARE_VERTEX_PROCESSING)(dev));
    mode = SLOT(FLOAT_CALL0, dev, DEVICE9_GET_N_PATCH_MODE)(dev);
    line("patch.first", *(DWORD *)&mode);
    for (i = 0; i < 6; i++) {
        DWORD word = *(const DWORD *)&patches[i];
        indexed("patch.set", word, call1(DEVICE9_SET_N_PATCH_MODE, word), NULL, 0);
        mode = SLOT(FLOAT_CALL0, dev, DEVICE9_GET_N_PATCH_MODE)(dev);
        line("patch.get", *(DWORD *)&mode);
    }
}

/* 窓の装置のガンマは画面を変えない。覚えるかだけを見る。 */
static void gamma(void) {
    static WORD ramp[768];
    static WORD got[768];
    DWORD i, same = 0, straight = 0;
    for (i = 0; i < 768; i++) {
        got[i] = 0xCCCC;
    }
    SLOT(CALL2, dev, DEVICE9_GET_GAMMA_RAMP)(dev, 0, (DWORD)got);
    for (i = 0; i < 768; i++) {
        straight += got[i] == (WORD)((i & 255u) * 257u);
    }
    line("gamma.first.straight", straight);
    line("gamma.first.1", got[1]);
    line("gamma.first.255", got[255]);
    for (i = 0; i < 768; i++) {
        ramp[i] = (WORD)(((i & 255u) * 200u) + (i >> 8));
    }
    SLOT(CALL3, dev, DEVICE9_SET_GAMMA_RAMP)(dev, 0, 0, (DWORD)ramp);
    SLOT(CALL2, dev, DEVICE9_GET_GAMMA_RAMP)(dev, 0, (DWORD)got);
    for (i = 0; i < 768; i++) {
        same += got[i] == ramp[i];
    }
    line("gamma.same", same);
}

static float small(DWORD x, DWORD seed) {
    return (float)(int)(noise(x, seed) >> 12) / 4096.0f - 100.0f;
}

/* 積の丸めが分かるように、端数のある乱数の行列を使う。 */
static void transforms(void) {
    static const DWORD states[] = {2, 3, 16, 23, 256, 257, 511};
    float a[16], b[16];
    DWORD got[16];
    DWORD i, k;
    for (k = 0; k < 7; k++) {
        for (i = 0; i < 16; i++) {
            a[i] = small(i, 500 + k);
            b[i] = small(i, 600 + k);
        }
        indexed("multiply.first", states[k], call2(DEVICE9_MULTIPLY_TRANSFORM, states[k], (DWORD)a), NULL, 0);
        d3d_fill(got, 16, 0xCCCCCCCCu);
        indexed("multiply.get", states[k], call2(DEVICE9_GET_TRANSFORM, states[k], (DWORD)got), got, 16);
        call2(DEVICE9_SET_TRANSFORM, states[k], (DWORD)a);
        indexed("multiply", states[k], call2(DEVICE9_MULTIPLY_TRANSFORM, states[k], (DWORD)b), NULL, 0);
        indexed("multiply.get", states[k], call2(DEVICE9_GET_TRANSFORM, states[k], (DWORD)got), got, 16);
    }
    /* 無限と非数。 */
    for (i = 0; i < 16; i++) {
        a[i] = small(i, 700);
        got[i] = i == 0 ? 0x7F800000u : (i == 5 ? 0x7FC12345u : (i == 10 ? 0x80000000u : (i == 15 ? 1u : *(DWORD *)&a[i])));
    }
    call2(DEVICE9_SET_TRANSFORM, 256, (DWORD)a);
    call2(DEVICE9_MULTIPLY_TRANSFORM, 256, (DWORD)got);
    d3d_words("multiply.special", call2(DEVICE9_GET_TRANSFORM, 256, (DWORD)got), got, 16);
}

static void frequencies(void) {
    static const DWORD values[] = {1, 0, 2, 0x40000001u, 0x40000000u, 0x40000010u, 0x80000001u, 0x80000000u, 0x80000005u, 0xC0000001u};
    DWORD stream, i, got;
    for (stream = 0; stream < 16; stream += 5) {
        got = 0xCCCCCCCCu;
        indexed("frequency.first", stream, call2(DEVICE9_GET_STREAM_SOURCE_FREQ, stream, (DWORD)&got), &got, 1);
        for (i = 0; i < 10; i++) {
            put("frequency.");
            put_hex(stream);
            indexed(".set", values[i], call2(DEVICE9_SET_STREAM_SOURCE_FREQ, stream, values[i]), NULL, 0);
            got = 0xCCCCCCCCu;
            indexed("frequency.get", stream, call2(DEVICE9_GET_STREAM_SOURCE_FREQ, stream, (DWORD)&got), &got, 1);
        }
        call2(DEVICE9_SET_STREAM_SOURCE_FREQ, stream, 1);
    }
}

/* 定数の一つの種類: 設定と読みの番号、上限の辺り、一つの語の数。 */
static void constants(const char *name, DWORD set, DWORD get, DWORD most, DWORD words) {
    static DWORD values[32];
    static DWORD got[32];
    static const DWORD ranges[][2] = {{0, 1}, {1, 2}, {0, 0}, {5, 3}};
    DWORD i;
    put(name);
    put("\r\n");
    d3d_fill(got, 32, 0xCCCCCCCCu);
    indexed("constant.first", 0, call3(get, 0, (DWORD)got, 2), got, 2 * words);
    for (i = 0; i < 4; i++) {
        random_words(values, 32, 800 + i);
        indexed("constant.set", ranges[i][0], call3(set, ranges[i][0], (DWORD)values, ranges[i][1]), &ranges[i][1], 1);
        d3d_fill(got, 32, 0xCCCCCCCCu);
        indexed("constant.get", ranges[i][0], call3(get, ranges[i][0], (DWORD)got, ranges[i][1]), got, 4 * words < 16 ? 4 * words : 16);
    }
    /* 上限の一つ手前・上限・上限をまたぐ範囲。 */
    for (i = 0; i < 4; i++) {
        DWORD first = most - 1 + (i & 1u);
        DWORD count = 1 + (i >> 1);
        random_words(values, 32, 810 + i);
        indexed("constant.edge.set", first, call3(set, first, (DWORD)values, count), &count, 1);
        d3d_fill(got, 32, 0xCCCCCCCCu);
        indexed("constant.edge.get", first, call3(get, first, (DWORD)got, count), got, 2 * words);
    }
    d3d_fill(got, 32, 0xCCCCCCCCu);
    indexed("constant.wrap.get", 0xFFFFFFFFu, call3(get, 0xFFFFFFFFu, (DWORD)got, 2), got, 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9param: start\r\n");
    open_device(64, 48);
    SetLastError(1234);
    material();
    lights();
    planes();
    clip_status();
    scissors();
    palettes();
    processing();
    transforms();
    frequencies();
    line("error", GetLastError());
    constants("vertex.float", DEVICE9_SET_VERTEX_SHADER_CONSTANT_F, DEVICE9_GET_VERTEX_SHADER_CONSTANT_F, 256, 4);
    constants("vertex.int", DEVICE9_SET_VERTEX_SHADER_CONSTANT_I, DEVICE9_GET_VERTEX_SHADER_CONSTANT_I, 16, 4);
    constants("vertex.bool", DEVICE9_SET_VERTEX_SHADER_CONSTANT_B, DEVICE9_GET_VERTEX_SHADER_CONSTANT_B, 16, 1);
    constants("pixel.float", DEVICE9_SET_PIXEL_SHADER_CONSTANT_F, DEVICE9_GET_PIXEL_SHADER_CONSTANT_F, 224, 4);
    constants("pixel.int", DEVICE9_SET_PIXEL_SHADER_CONSTANT_I, DEVICE9_GET_PIXEL_SHADER_CONSTANT_I, 16, 4);
    constants("pixel.bool", DEVICE9_SET_PIXEL_SHADER_CONSTANT_B, DEVICE9_GET_PIXEL_SHADER_CONSTANT_B, 16, 1);
    gamma();
    line("error", GetLastError());
    close_device();
    put("d3d9param: end\r\n");
    ExitProcess(42);
}
