/*
 * 頂点シェーダー (vs_1_1) と、宣言だけのシェーダーでの描画を測る Direct3D 8 のゲスト。シェーダーの書く出力の組と、状態・テクスチャ・頂点を
 * 乱数で選んだ場面を一つずつ描き、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define PLAIN 64u
#define SCENES 224u
#define FIXED_SCENES 32u
/* 頂点の語の数: 位置 3、色 4、反射の色 4、座標 4 と 4、霧と点の大きさ 2。 */
#define SHADER_WORDS 21u
/* 宣言だけのシェーダーの頂点の語の数: 位置 3、色、座標 2。 */
#define DECLARED_WORDS 6u

/* 書く出力の印。 */
#define DIFFUSE 1u
#define SPECULAR 2u
#define FIRST 4u
#define SECOND 8u
#define FOG 16u
#define SIZE 32u
#define VARIANTS 64u

static DWORD shaders[VARIANTS];
static void *buffer;

static DWORD make_shader(DWORD written) {
    static const DWORD declaration[] = {0x20000000u, 0x40020000u, 0x40030001u, 0x40030002u, 0x40030003u, 0x40030004u, 0x40010005u, 0xFFFFFFFFu};
    static const DWORD outputs[][3] = {
        {DIFFUSE, 0xD00F0000u, 0x90E40001u}, {SPECULAR, 0xD00F0001u, 0x90E40002u}, {FIRST, 0xE00F0000u, 0x90E40003u},
        {SECOND, 0xE00F0001u, 0x90E40004u}, {FOG, 0xC0010001u, 0x90000005u}, {SIZE, 0xC0010002u, 0x90550005u},
    };
    DWORD code[32];
    DWORD length = 0;
    DWORD i;
    code[length++] = 0xFFFE0101u;
    code[length++] = 0x14;
    code[length++] = 0xC00F0000u;
    code[length++] = 0x90E40000u;
    code[length++] = 0xA0E40000u;
    for (i = 0; i < COUNT(outputs); i++) {
        if ((written & outputs[i][0]) != 0) {
            code[length++] = 0x01;
            code[length++] = outputs[i][1];
            code[length++] = outputs[i][2];
        }
    }
    code[length++] = 0xFFFFu;
    if (shaders[written] == 0) {
        DWORD hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&shaders[written], 0);
        if (hr != 0) {
            d3d_words("shader", hr, &written, 1);
            /* 失敗した呼び出しは番号の場所を書き換えるので、作れていない印に戻す。 */
            shaders[written] = 0;
        }
    }
    return shaders[written];
}

/* 位置を画面の中ほどに置く定数。w は 0.5 から 1.5 で、時々手前や左右の面をまたぐ。 */
static void constants(void) {
    DWORD matrix[16];
    DWORD k;
    for (k = 0; k < 16; k++) {
        matrix[k] = bits(k % 5 == 0 ? 1.0f : 0.0f);
    }
    matrix[0] = bits(real(0.125f) + 0.75f);
    matrix[5] = bits(real(0.125f) + 0.75f);
    matrix[1] = bits(real(0.25f));
    matrix[4] = bits(real(0.25f));
    /* 四行目が w を作る (m4x4 の行は定数のレジスター一つずつ)。 */
    matrix[12] = bits(real(0.03125f));
    matrix[13] = bits(real(0.03125f));
    call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 0, (DWORD)matrix, 4);
}

static void shader_vertices(DWORD *into, DWORD count) {
    DWORD i, k;
    for (i = 0; i < count; i++) {
        *into++ = bits(real(1.5f));
        *into++ = bits(real(1.5f));
        *into++ = bits(real(0.625f) + 0.5f);
        /* 色は 0 から 1 の外も。 */
        for (k = 0; k < 8; k++) {
            *into++ = bits(real(0.75f) + 0.5f);
        }
        for (k = 0; k < 2; k++) {
            *into++ = bits(real(2));
            *into++ = bits(real(2));
            *into++ = bits(real(1) + 1.25f);
            *into++ = bits(real(1) + 1.25f);
        }
        *into++ = bits(real(0.75f) + 0.5f);
        *into++ = bits(real(4) + 5);
    }
}

static void stages(void) {
    static const DWORD transforms[] = {0, 0, 0, 2, 0x102, 0x103, 0x104, 3};
    DWORD used = 1 + below(2);
    DWORD i;
    for (i = 0; i < used; i++) {
        combine(i, 1, 26);
        combine(i, 4, 27);
        stage(i, 11, below(3));
        stage(i, 13, 1 + below(5));
        stage(i, 14, 1 + below(5));
        stage(i, 16, 1 + below(2));
        stage(i, 17, 1 + below(2));
        stage(i, 24, transforms[below(COUNT(transforms))]);
        call2(DEVICE8_SET_TEXTURE, i, rare(6) ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    stage(used, 1, 1);
    stage(used, 4, 1);
}

/* 初めの段は、色があればテクスチャと掛ける。 */
static void plain_stages(void) {
    stage(0, 1, 4);
    stage(0, 2, 2);
    stage(0, 3, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    stage(0, 11, 0);
    stage(0, 13, 1);
    stage(0, 14, 1);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(0, 24, 0);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, rare(2) ? 0 : (DWORD)textures[below(TEXTURES)]);
}

static void states(int is_plain) {
    DWORD i;
    usual_states();
    render(24, 0x80);
    render(29, is_plain && rare(3));
    render(34, word());
    render(35, 0);
    render(36, bits(0.25f));
    render(37, bits(0.875f));
    render(38, bits(1));
    render(60, word());
    render(128, 0);
    render(129, 0);
    render(137, 1);
    render(140, 0);
    render(154, bits(3));
    render(156, 0);
    render(157, 0);
    if (is_plain) {
        return;
    }
    for (i = 0; i < COUNT(choices); i++) {
        const CHOICE *choice = &choices[i];
        if (rare(3)) {
            render(choice->state, choice->least + below(choice->count));
        }
    }
    render(24, below(256));
    render(28, rare(3));
    render(35, below(4));
    render(36, bits(real(0.5f)));
    render(37, bits(real(0.5f) + 0.75f));
    render(38, bits(real(1) + 1.25f));
    render(57, below(256));
    render(128, rare(6) ? below(4) : 0);
    render(137, below(2));
    render(140, below(4));
    render(154, bits(real(4) + 5));
    render(156, below(2));
    render(157, rare(4));
    render(158, bits(real(0.5f) + 0.75f));
    render(159, bits(real(0.25f) + 0.25f));
    render(160, bits(real(0.25f) + 0.25f));
}

static DWORD draw(DWORD words) {
    static DWORD list[MOST * SHADER_WORDS];
    static const DWORD kinds[] = {4, 5, 6, 4, 5, 6, 4, 1, 2, 3};
    static const DWORD most[] = {2, 4, 4, 2, 4, 4, 2, 6, 3, 5};
    static const WORD order[MOST] = {5, 3, 1, 0, 2, 4};
    DWORD pick = below(COUNT(kinds));
    DWORD count = 1 + below(most[pick]);
    DWORD way = below(4);
    DWORD i, k;
    if (words == SHADER_WORDS) {
        shader_vertices(list, MOST);
    } else {
        for (i = 0; i < MOST; i++) {
            DWORD *to = list + i * words;
            for (k = 0; k < 3; k++) {
                to[k] = bits(real(1) + (k == 2 ? 0.5f : 0.0f));
            }
            to[2] = bits(real(0.375f) + 0.5f);
            to[3] = word();
            to[4] = bits(real(2));
            to[5] = bits(real(2));
        }
    }
    /* 番号付きの扇は、実機のシェーダーの描画が落ちることがある。番号付きは三角形の並びだけにする。 */
    if (way == 0 && kinds[pick] != 4) {
        way = 2;
    }
    {
        DWORD chosen[2];
        chosen[0] = kinds[pick];
        chosen[1] = count;
        d3d_words("draw", way, chosen, 2);
        if (probing) {
            d3d_words("list", 0, list, MOST * words);
        }
    }
    if (way == 0) {
        return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kinds[pick], 0, MOST, count, (DWORD)order, 101, (DWORD)list, 4 * words);
    }
    if (way == 1) {
        DWORD *locked = NULL;
        SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, 0, 0, (DWORD)&locked, 0);
        for (i = 0; i < MOST * words; i++) {
            locked[i] = list[i];
        }
        SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
        call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)buffer, 4 * words);
        return call3(DEVICE8_DRAW_PRIMITIVE, kinds[pick], 0, count);
    }
    return draw_up(kinds[pick], count, list, words);
}

static int probing;

static void states_dump(void) {
    static const DWORD renders[] = {7, 9, 14, 15, 19, 20, 22, 23, 24, 25, 27, 28, 29, 34, 35, 36, 37, 38, 52, 60, 128, 137, 140, 154, 156, 157, 168, 171};
    static const DWORD staged[] = {1, 2, 3, 4, 5, 6, 11, 13, 14, 16, 17, 24, 26, 27};
    DWORD got[COUNT(renders)];
    DWORD i, k;
    for (i = 0; i < COUNT(renders); i++) {
        call2(DEVICE8_GET_RENDER_STATE, renders[i], (DWORD)&got[i]);
    }
    d3d_words("render", 0, got, COUNT(renders));
    for (k = 0; k < 2; k++) {
        for (i = 0; i < COUNT(staged); i++) {
            call3(DEVICE8_GET_TEXTURE_STAGE_STATE, k, staged[i], (DWORD)&got[i]);
        }
        d3d_words("stage", k, got, COUNT(staged));
    }
}

static void pixels_dump(void) {
    DWORD locked[2] = {0, 0};
    DWORD form[8];
    DWORD y, bytes;
    SLOT(CALL1, target, SURFACE8_GET_DESC)(target, (DWORD)form);
    bytes = form[0] == 21 || form[0] == 22 ? 4 : 2;
    d3d_words("format", form[0], form, 1);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (y = 0; y < SIDE; y++) {
        d3d_words("row", y, (const DWORD *)(locked[1] + y * locked[0]), SIDE * bytes / 4);
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
}

static void scene(const char *name, DWORD number, void *depth, DWORD words) {
    probing = words == SHADER_WORDS && (number == 27 || number == 65 || number == 85 || number == 89 || number == 157 || number == 162);
    DWORD hr = aim(target_formats[below(COUNT(target_formats))], depth);
    hr |= clear(7, word(), bits(real(0.5f) + 0.5f), below(256));
    call0(DEVICE8_BEGIN_SCENE);
    if (probing) {
        states_dump();
    }
    hr |= draw(words);
    call0(DEVICE8_END_SCENE);
    if (probing) {
        pixels_dump();
    }
    picture(name, number, hr);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

/* 出力の組の版ごとの CreateVertexShader は `make_shader` が書く。作れない版の場面は描かない (番号 0 を据えて描くと実機は落ちる)。 */
static void shaded(void *depth) {
    DWORD i;
    for (i = 0; i < SCENES; i++) {
        int is_plain = i < PLAIN;
        DWORD written = is_plain ? (i % 2 == 0 ? DIFFUSE | FIRST : below(VARIANTS)) : below(VARIANTS) | (rare(2) ? DIFFUSE | FIRST : 0);
        states(is_plain);
        if (is_plain) {
            plain_stages();
        } else {
            stages();
        }
        constants();
        DWORD handle = make_shader(written);
        if (handle == 0) {
            continue;
        }
        call1(DEVICE8_SET_VERTEX_SHADER, handle);
        d3d_words("variant", i, &written, 1);
        scene("shaded", i, depth, SHADER_WORDS);
    }
}

/* 宣言だけのシェーダー: 固定の計算が、宣言の場所から頂点を読む。 */
static void declared(void *depth) {
    static const DWORD declaration[] = {0x20000000u, 0x40020000u, 0x40040005u, 0x40010007u, 0xFFFFFFFFu};
    DWORD handle = 0;
    DWORD i;
    line("declared", SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, 0, (DWORD)&handle, 0));
    for (i = 0; i < FIXED_SCENES; i++) {
        states(i < FIXED_SCENES / 2);
        plain_stages();
        matrices();
        render(137, 0);
        call1(DEVICE8_SET_VERTEX_SHADER, handle);
        scene("fixed", i, depth, DECLARED_WORDS);
    }
}

void entry(void) {
    void *depth = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8vsdraw");
    make_textures();
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&depth));
    line("buffer", SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 4 * MOST * SHADER_WORDS, 0, 0, 1, (DWORD)&buffer));
    shaded(depth);
    declared(depth);
    for (i = 0; i < VARIANTS; i++) {
        if (shaders[i] != 0) {
            call1(DEVICE8_DELETE_VERTEX_SHADER, shaders[i]);
        }
    }
    SLOT(CALL0, buffer, VERTEXBUFFER8_RELEASE)(buffer);
    SLOT(CALL0, depth, SURFACE8_RELEASE)(depth);
    for (i = 0; i < TEXTURES; i++) {
        SLOT(CALL0, textures[i], TEXTURE8_RELEASE)(textures[i]);
    }
    put("d3d8vsdraw: end\r\n");
    ExitProcess(42);
}
