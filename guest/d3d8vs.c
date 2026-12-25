/* 頂点シェーダー (vs_1_1) の命令の答えを、ProcessVertices で測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

#define VERTICES 16u
/* 位置と三つの入力の、四要素の頂点の語の数。 */
#define INPUT_WORDS 16u
/* 位置と四要素の座標の、行き先の頂点の語の数。 */
#define OUTPUT_WORDS 8u
/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE4(0)。 */
#define OUTPUT_FVF 0x20104u

static void *source;
static void *wanted;

/* 端の値と乱数。 */
static DWORD value(void) {
    static const DWORD pool[] = {0x00000000u, 0x80000000u, 0x3F800000u, 0xBF800000u, 0x3F000000u, 0x40000000u, 0x3EAAAAABu, 0xC0200000u,
                                 0x1E3CE508u, 0x60AD78ECu, 0x43000000u, 0xC3010000u, 0x3F7FFFFFu, 0x40490FDBu, 0x42C80000u, 0x000116C2u};
    return rare(3) ? pool[below(16)] : bits(real(8));
}

static DWORD *open_buffer(void *of) {
    DWORD *locked = NULL;
    SLOT(CALL4, of, VERTEXBUFFER8_LOCK)(of, 0, 0, (DWORD)&locked, 0);
    return locked;
}

static void fill_inputs(void) {
    DWORD *to = open_buffer(source);
    DWORD v, k;
    for (v = 0; v < VERTICES; v++) {
        to[0] = bits(0.0f);
        to[1] = bits(0.0f);
        to[2] = bits(0.5f);
        to[3] = ONE;
        for (k = 4; k < INPUT_WORDS; k++) {
            to[k] = value();
        }
        d3d_words("input", v, to + 4, INPUT_WORDS - 4);
        to += INPUT_WORDS;
    }
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
}

/* 命令の列 `body` (`count` 語) を、`mov oPos, v0` と `mov oT0, r0` の間に置いて走らせ、座標の出力を書く。 */
static void run(const char *name, DWORD number, const DWORD *body, DWORD count) {
    static const DWORD declaration[] = {0x20000000u, 0x40030000u, 0x40030001u, 0x40030002u, 0x40030003u, 0xFFFFFFFFu};
    DWORD code[32];
    DWORD got[VERTICES * 4];
    DWORD handle = 0;
    DWORD length = 0;
    DWORD i, k, hr;
    const DWORD *result;
    code[length++] = 0xFFFE0101u;
    code[length++] = 0x01;
    code[length++] = 0xC00F0000u;
    code[length++] = 0x90E40000u;
    /* 書かない要素が分かるように、r0 に c8 を置いておく。 */
    code[length++] = 0x01;
    code[length++] = 0x800F0000u;
    code[length++] = 0xA0E40008u;
    for (i = 0; i < count; i++) {
        code[length++] = body[i];
    }
    code[length++] = 0x01;
    code[length++] = 0xE00F0000u;
    code[length++] = 0x80E40000u;
    code[length++] = 0xFFFFu;
    hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&handle, 0);
    if (hr != 0) {
        d3d_words(name, hr, &number, 1);
        return;
    }
    call1(DEVICE8_SET_VERTEX_SHADER, handle);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * INPUT_WORDS);
    hr = SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, 0, 0, VERTICES, (DWORD)wanted, 0);
    result = open_buffer(wanted);
    for (i = 0; i < VERTICES; i++) {
        for (k = 0; k < 4; k++) {
            got[i * 4 + k] = result[i * OUTPUT_WORDS + 4 + k];
        }
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    put(name);
    d3d_words(" op", number, &hr, 1);
    d3d_words(" got", number, got, VERTICES * 4);
    call1(DEVICE8_DELETE_VERTEX_SHADER, handle);
}

#define R0 0x800F0000u
#define V1 0x90E40001u
#define V2 0x90E40002u
#define V3 0x90E40003u

void entry(void) {
    /* 引数の数が二つと三つと四つの命令。 */
    static const DWORD unary[] = {1, 6, 7, 14, 15, 16, 19, 78, 79};
    static const DWORD binary[] = {2, 3, 5, 8, 9, 10, 11, 12, 13, 17};
    static const DWORD matrices[] = {20, 21, 22, 23, 24};
    static const DWORD masks[] = {0x80010000u, 0x80020000u, 0x80040000u, 0x80080000u, 0x800A0000u};
    static const DWORD swizzles[] = {0x90000001u, 0x90550001u, 0x90AA0001u, 0x90FF0001u, 0x901B0001u, 0x91E40001u, 0x911B0001u};
    DWORD constants[32];
    DWORD body[16];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeVs");
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * INPUT_WORDS, 0, 0, 2, (DWORD)&source);
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * OUTPUT_WORDS, 0, OUTPUT_FVF, 2, (DWORD)&wanted);
    for (i = 0; i < 32; i++) {
        constants[i] = i < 16 ? bits(real(2)) : 0;
    }
    for (i = 16; i < 32; i++) {
        constants[i] = bits((float)(i - 15));
    }
    d3d_words("constants", 0, constants, 32);
    call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 0, (DWORD)constants, 8);
    call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 8, (DWORD)(constants + 16), 1);
    fill_inputs();
    for (i = 0; i < sizeof unary / sizeof unary[0]; i++) {
        body[0] = unary[i];
        body[1] = R0;
        body[2] = V1;
        run("unary", unary[i], body, 3);
        body[2] = 0x90000001u;
        run("unary.x", unary[i], body, 3);
    }
    for (i = 0; i < sizeof binary / sizeof binary[0]; i++) {
        body[0] = binary[i];
        body[1] = R0;
        body[2] = V1;
        body[3] = V2;
        run("binary", binary[i], body, 4);
    }
    body[0] = 4;
    body[1] = R0;
    body[2] = V1;
    body[3] = V2;
    body[4] = V3;
    run("mad", 4, body, 5);
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        body[0] = matrices[i];
        body[1] = i == 0 || i == 2 ? R0 : i == 4 ? 0x80030000u : 0x80070000u;
        body[2] = V1;
        body[3] = 0xA0E40000u;
        run("matrix", matrices[i], body, 4);
    }
    for (i = 0; i < sizeof masks / sizeof masks[0]; i++) {
        body[0] = 2;
        body[1] = masks[i];
        body[2] = V1;
        body[3] = V2;
        run("mask", i, body, 4);
    }
    for (i = 0; i < sizeof swizzles / sizeof swizzles[0]; i++) {
        body[0] = 1;
        body[1] = R0;
        body[2] = swizzles[i];
        run("swizzle", i, body, 3);
    }
    /* mov a0.x, v1.x の後で c[a0.x + 4] を読む。 */
    body[0] = 1;
    body[1] = 0xB0010000u;
    body[2] = 0x90000001u;
    body[3] = 1;
    body[4] = R0;
    body[5] = 0xA0E42004u;
    run("address", 0, body, 6);
    put("d3d8vs: end\r\n");
    ExitProcess(42);
}
