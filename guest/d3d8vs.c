/* 頂点シェーダー (vs_1_1) の命令の答えを、ProcessVertices で測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

#define VERTICES 48u
/* 端の値を順に並べる先頭の頂点の数。 */
#define EDGES 20u
/* 出力の試験の行き先の頂点の語の数。XYZRHW | PSIZE | DIFFUSE | SPECULAR | TEX2。 */
#define ALL_WORDS 11u
#define ALL_FVF 0x2E4u
/* 位置と三つの入力の、四要素の頂点の語の数。 */
#define INPUT_WORDS 16u
/* 位置と四要素の座標の、行き先の頂点の語の数。 */
#define OUTPUT_WORDS 8u
/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE4(0)。 */
#define OUTPUT_FVF 0x20104u

static void *source;
static void *wanted;

/* 端の値。 */
static const DWORD edges[EDGES] = {0x00000000u, 0x80000000u, 0x3F800000u, 0xBF800000u, 0x3F000000u, 0x40000000u, 0x3EAAAAABu, 0xC0200000u,
                                   0x1E3CE508u, 0x60AD78ECu, 0x43000000u, 0xC3010000u, 0x3F7FFFFFu, 0x40490FDBu, 0x42C80000u, 0x000116C2u,
                                   0x7F800000u, 0xFF800000u, 0x7FC00000u, 0x80000001u};

/* 仮数部の全部の桁が乱れた、大きさが 1/8 から 16 の値。 */
static DWORD full(void) {
    DWORD low = word();
    return (low & 0x007FFFFFu) | (low & 0x80000000u) | ((124u + below(7)) << 23);
}

static DWORD *open_buffer(void *of) {
    DWORD *locked = NULL;
    SLOT(CALL4, of, VERTEXBUFFER8_LOCK)(of, 0, 0, (DWORD)&locked, 0);
    return locked;
}

/* 先頭の `edged` 個は端の値、残りは乱数の入力を書く。 */
static void fill_inputs(DWORD edged) {
    DWORD *to = open_buffer(source);
    DWORD v, k;
    for (v = 0; v < VERTICES; v++) {
        to[0] = bits(0.0f);
        to[1] = bits(0.0f);
        to[2] = bits(0.5f);
        to[3] = ONE;
        for (k = 4; k < INPUT_WORDS; k++) {
            to[k] = v < edged ? edges[(v * (k / 4 * 2 - 1) + k) % EDGES] : v % 2 == 0 ? bits(real(8)) : full();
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
#define TO_POSITION 0xC00F0000u
#define R1 0x80E40001u
#define R2 0x80E40002u
#define TO_R1 0x800F0001u
#define TO_R2 0x800F0002u

static void *all;

/* 全部の出力レジスターを書くシェーダー。`position` は oPos の元。行き先の頂点の語をそのまま書く。 */
static void outputs(DWORD number, DWORD position) {
    static const DWORD declaration[] = {0x20000000u, 0x40030000u, 0x40030001u, 0x40030002u, 0x40030003u, 0xFFFFFFFFu};
    DWORD code[24];
    DWORD got[VERTICES * ALL_WORDS];
    DWORD handle = 0;
    DWORD i, hr;
    const DWORD *result;
    DWORD length = 0;
    static const DWORD body[] = {
        0x01, 0xD00F0000u, 0x90E40001u, /* oD0 = v1 */
        0x01, 0xD00F0001u, 0x90E40002u, /* oD1 = v2 */
        0x01, 0xC00F0002u, 0x90000001u, /* oPts = v1.x */
        0x01, 0xE0030000u, 0x90E40002u, /* oT0.xy = v2 */
        0x01, 0xE00F0001u, 0x90E40003u, /* oT1 = v3 */
    };
    code[length++] = 0xFFFE0101u;
    code[length++] = 0x01;
    code[length++] = TO_POSITION;
    code[length++] = 0x90E40000u | position;
    for (i = 0; i < sizeof body / sizeof body[0]; i++) {
        code[length++] = body[i];
    }
    code[length++] = 0xFFFFu;
    hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&handle, 0);
    d3d_words("outputs", hr, &number, 1);
    if (hr != 0) {
        return;
    }
    call1(DEVICE8_SET_VERTEX_SHADER, handle);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * INPUT_WORDS);
    hr = SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, 0, 0, VERTICES, (DWORD)all, 0);
    result = open_buffer(all);
    for (i = 0; i < VERTICES * ALL_WORDS; i++) {
        got[i] = result[i];
    }
    SLOT(CALL0, all, VERTEXBUFFER8_UNLOCK)(all);
    d3d_words(" got", hr, got, VERTICES * ALL_WORDS);
    call1(DEVICE8_DELETE_VERTEX_SHADER, handle);
}

void entry(void) {
    /* 引数の数が一つと二つの命令。 */
    static const DWORD unary[] = {1, 6, 7, 14, 15, 16, 78, 79};
    static const DWORD binary[] = {2, 3, 5, 8, 9, 10, 11, 12, 13, 17};
    static const DWORD matrices[] = {20, 21, 22, 23, 24};
    static const DWORD masks[] = {0x80010000u, 0x80020000u, 0x80040000u, 0x80080000u, 0x800A0000u};
    static const DWORD swizzles[] = {0x90000001u, 0x90550001u, 0x90AA0001u, 0x90FF0001u, 0x901B0001u, 0x91E40001u, 0x911B0001u};
    static DWORD constants[96 * 4];
    DWORD body[16];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeVs");
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * INPUT_WORDS, 0, 0, 2, (DWORD)&source);
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * OUTPUT_WORDS, 0, OUTPUT_FVF, 2, (DWORD)&wanted);
    /* c0-c7 は乱数、c8 は 1, 2, 3, 4、その先は番号が読めるように番号を置く。 */
    for (i = 0; i < 96 * 4; i++) {
        constants[i] = i < 32 ? bits(real(2)) : i < 36 ? bits((float)(i - 31)) : bits((float)(i / 4) + (float)(i % 4) / 8);
    }
    /* c20 と c21 は lit の指数の限りを見る値。 */
    constants[80] = bits(1.0f);
    constants[81] = 0x3F800347u;
    constants[82] = 0;
    constants[83] = bits(200.0f);
    constants[84] = bits(1.0f);
    constants[85] = 0x3F7FFCB9u;
    constants[86] = 0;
    constants[87] = bits(-200.0f);
    d3d_words("constants", 0, constants, 36);
    call3(DEVICE8_SET_VERTEX_SHADER_CONSTANT, 0, (DWORD)constants, 96);
    fill_inputs(EDGES);
    for (i = 0; i < sizeof unary / sizeof unary[0]; i++) {
        body[0] = unary[i];
        body[1] = R0;
        body[2] = V1;
        run("unary", unary[i], body, 3);
        body[2] = 0x90000001u;
        run("unary.x", unary[i], body, 3);
    }
    for (i = 0; i < 2; i++) {
        body[0] = 16;
        body[1] = R0;
        body[2] = 0xA0E40014u + i;
        run("litpower", i, body, 3);
    }
    /* frc は y か xy だけに書ける。 */
    for (i = 0; i < 2; i++) {
        body[0] = 19;
        body[1] = i == 0 ? 0x80020000u : 0x80030000u;
        body[2] = V1;
        run("frc", i, body, 3);
    }
    /* 入力のレジスターは一つの命令で一つまでなので、他の入力は一時レジスターへ移す。 */
    /* 二つとも一時レジスターから引く形の sub。 */
    body[0] = 1;
    body[1] = TO_R1;
    body[2] = V2;
    body[3] = 1;
    body[4] = TO_R2;
    body[5] = V1;
    body[6] = 3;
    body[7] = R0;
    body[8] = R2;
    body[9] = R1;
    run("sub", 3, body, 10);
    for (i = 0; i < sizeof binary / sizeof binary[0]; i++) {
        body[3] = binary[i];
        body[4] = R0;
        body[5] = V1;
        body[6] = R1;
        run("binary", binary[i], body, 7);
    }
    for (i = 0; i < sizeof masks / sizeof masks[0]; i++) {
        body[3] = 2;
        body[4] = masks[i];
        body[5] = V1;
        body[6] = R1;
        run("mask", i, body, 7);
    }
    body[3] = 1;
    body[4] = TO_R2;
    body[5] = V3;
    body[6] = 4;
    body[7] = R0;
    body[8] = V1;
    body[9] = R1;
    body[10] = R2;
    run("mad", 4, body, 11);
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        body[0] = matrices[i];
        body[1] = i == 0 || i == 2 ? R0 : i == 4 ? 0x80030000u : 0x80070000u;
        body[2] = V1;
        body[3] = 0xA0E40000u;
        run("matrix", matrices[i], body, 4);
    }
    for (i = 0; i < sizeof swizzles / sizeof swizzles[0]; i++) {
        body[0] = 1;
        body[1] = R0;
        body[2] = swizzles[i];
        run("swizzle", i, body, 3);
    }
    /* mov a0.x, v1.x の後で c[a0.x + 40] を読む。端の値は定数の外を指すので乱数の入力に書き直す。 */
    fill_inputs(0);
    body[0] = 1;
    body[1] = 0xB0010000u;
    body[2] = 0x90000001u;
    body[3] = 1;
    body[4] = R0;
    body[5] = 0xA0E42028u;
    run("address", 0, body, 6);
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * ALL_WORDS, 0, ALL_FVF, 2, (DWORD)&all);
    fill_inputs(EDGES);
    outputs(0, 0);
    outputs(1, 1);
    fill_inputs(0);
    outputs(2, 1);
    put("d3d8vs: end\r\n");
    ExitProcess(42);
}
