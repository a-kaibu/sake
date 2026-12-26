/* 頂点シェーダーの入力の形式、出力の変換、受けないコードを、ProcessVertices と CreateVertexShader で測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

#define VERTICES 16u
/* 入力の一頂点の語の数。 */
#define INPUT_WORDS 16u
/* 行き先の一頂点の語の数。XYZRHW の 4 語と、残りの 4 語。 */
#define OUTPUT_WORDS 8u
/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE4(0)。 */
#define COORDINATE_FVF 0x20104u
/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1。 */
#define COLOR_FVF 0x1C4u
/* 書かれなかった語。 */
#define UNTOUCHED 0xCCCCCCCCu

static void *source;
static void *wanted;

static DWORD *open_buffer(void *of) {
    DWORD *locked = NULL;
    SLOT(CALL4, of, VERTEXBUFFER8_LOCK)(of, 0, 0, (DWORD)&locked, 0);
    return locked;
}

/* 乱れた値。`pattern` が 0 なら 1/8 から 16 の大きさ、1 なら 0 から 1 の辺りと少し外、2 なら全ての桁が乱れた語。 */
static DWORD value(DWORD pattern) {
    DWORD low = word();
    if (pattern == 0) {
        return (low & 0x807FFFFFu) | ((124u + below(7)) << 23);
    }
    if (pattern == 1) {
        return bits(real(0.75f) + 0.5f);
    }
    return low;
}

static void fill_inputs(DWORD pattern) {
    DWORD *to = open_buffer(source);
    DWORD v, k;
    for (v = 0; v < VERTICES; v++) {
        for (k = 0; k < INPUT_WORDS; k++) {
            /* 位置 (v0) は形を見るときも普通の値にする。 */
            to[k] = value(pattern == 2 && k < 4 ? 0 : pattern);
        }
        d3d_words("input", v, to, INPUT_WORDS);
        to += INPUT_WORDS;
    }
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
}

/* 行き先を UNTOUCHED で埋めて変換し、全部の語を書く。`made` は行き先の頂点の形。 */
static void convert(const char *name, DWORD number, const DWORD *declaration, const DWORD *code, DWORD made, DWORD stride) {
    DWORD got[VERTICES * OUTPUT_WORDS];
    DWORD handle = 0;
    DWORD i, hr;
    DWORD *result;
    hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&handle, 0);
    d3d_words(name, hr, &number, 1);
    if (hr != 0) {
        return;
    }
    result = open_buffer(wanted);
    for (i = 0; i < VERTICES * OUTPUT_WORDS; i++) {
        result[i] = UNTOUCHED;
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    call1(DEVICE8_SET_VERTEX_SHADER, handle);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, stride);
    hr = SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, 0, 0, VERTICES, (DWORD)wanted, 0);
    result = open_buffer(wanted);
    for (i = 0; i < VERTICES * OUTPUT_WORDS; i++) {
        got[i] = result[i];
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    d3d_words(made == COLOR_FVF ? " colors" : " coordinates", hr, got, VERTICES * OUTPUT_WORDS);
    call1(DEVICE8_DELETE_VERTEX_SHADER, handle);
}

static void buffer(DWORD made) {
    if (wanted != NULL) {
        SLOT(CALL0, wanted, VERTEXBUFFER8_RELEASE)(wanted);
    }
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * OUTPUT_WORDS, 0, made, 2, (DWORD)&wanted);
}

#define VERSION 0xFFFE0101u
#define END 0xFFFFu
#define MOV 0x01u
#define TO_POSITION 0xC00F0000u
#define TO_COLOR 0xD00F0000u
#define TO_SPECULAR 0xD00F0001u
#define TO_COORDINATE 0xE00F0000u
#define V(n) (0x90E40000u | (n))
/* 位置を読み、座標の出力に v`n` を書く。 */
#define COPY(n) {VERSION, MOV, TO_POSITION, V(0), MOV, TO_COORDINATE, V(n), END}
#define STREAM 0x20000000u
#define REG(n, kind) (0x40000000u | ((kind) << 16) | (n))
#define CLOSE 0xFFFFFFFFu

static void formats(void) {
    /* FLOAT1, FLOAT2, FLOAT3。 */
    static const DWORD small[] = {STREAM, REG(0, 3), REG(1, 0), REG(2, 1), REG(3, 2), CLOSE};
    /* D3DCOLOR, UBYTE4, SHORT2, SHORT4。 */
    static const DWORD packed[] = {STREAM, REG(0, 3), REG(1, 4), REG(2, 5), REG(3, 6), REG(4, 7), CLOSE};
    /* 二語を飛ばした後の FLOAT4。 */
    static const DWORD skipped[] = {STREAM, REG(0, 3), 0x50020000u, REG(1, 3), CLOSE};
    static const DWORD one[] = COPY(1);
    static const DWORD two[] = COPY(2);
    static const DWORD three[] = COPY(3);
    static const DWORD four[] = COPY(4);
    fill_inputs(0);
    convert("float1", 1, small, one, COORDINATE_FVF, 4 * INPUT_WORDS);
    convert("float2", 2, small, two, COORDINATE_FVF, 4 * INPUT_WORDS);
    convert("float3", 3, small, three, COORDINATE_FVF, 4 * INPUT_WORDS);
    fill_inputs(2);
    convert("color", 4, packed, one, COORDINATE_FVF, 4 * INPUT_WORDS);
    convert("ubyte4", 5, packed, two, COORDINATE_FVF, 4 * INPUT_WORDS);
    convert("short2", 6, packed, three, COORDINATE_FVF, 4 * INPUT_WORDS);
    convert("short4", 7, packed, four, COORDINATE_FVF, 4 * INPUT_WORDS);
    fill_inputs(0);
    convert("skip", 8, skipped, one, COORDINATE_FVF, 4 * INPUT_WORDS);
}

/* 書くレジスターと行き先の形の組み合わせ。行き先の一頂点は OUTPUT_WORDS 語以下。 */
static void mixtures(const DWORD *declaration) {
    static const DWORD diffuse[] = {VERSION, MOV, TO_POSITION, V(0), MOV, TO_COLOR, V(1), END};
    static const DWORD specular[] = {VERSION, MOV, TO_POSITION, V(0), MOV, TO_SPECULAR, V(1), END};
    static const DWORD both[] = {VERSION, MOV, TO_POSITION, V(0), MOV, TO_COLOR, V(1), MOV, TO_SPECULAR, V(2), END};
    static const DWORD flat[] = {VERSION, MOV, TO_POSITION, V(0), MOV, 0xE0030000u, V(1), END};
    static const DWORD wide[] = {VERSION, MOV, TO_POSITION, V(0), MOV, TO_COORDINATE, V(1), END};
    static const DWORD narrow[] = {VERSION, MOV, TO_POSITION, V(0), MOV, 0xE0010000u, V(1), END};
    static const DWORD sized[] = {VERSION, MOV, TO_POSITION, V(0), MOV, 0xC00F0002u, 0x90000001u, END};
    static const DWORD fogged[] = {VERSION, MOV, TO_POSITION, V(0), MOV, 0xC00F0001u, 0x90000001u, END};
    static const DWORD *const codes[] = {diffuse, specular, both, flat, wide, narrow, sized, fogged};
    /* XYZRHW に、DIFFUSE、DIFFUSE|SPECULAR、TEX1 (float2)、PSIZE、DIFFUSE|TEX1。 */
    static const DWORD forms[] = {0x44u, 0xC4u, 0x104u, 0x24u, 0x144u, 0x1C4u};
    DWORD i, k;
    for (k = 0; k < sizeof forms / sizeof forms[0]; k++) {
        buffer(forms[k]);
        for (i = 0; i < sizeof codes / sizeof codes[0]; i++) {
            d3d_words("form", forms[k], &i, 1);
            convert("mix", i, declaration, codes[i], COLOR_FVF, 4 * INPUT_WORDS);
        }
    }
}

/* v1 の x か y を大きくして、変換されずに返る境目を見る。`axis` は 4 が x で 5 が y、指数は `low` から 16 個。 */
static void guard(const DWORD *declaration, const DWORD *code, DWORD axis, DWORD low, DWORD sign, DWORD number) {
    DWORD *to = open_buffer(source);
    DWORD v, k;
    for (v = 0; v < VERTICES; v++) {
        for (k = 0; k < INPUT_WORDS; k++) {
            to[v * INPUT_WORDS + k] = 0;
        }
        to[v * INPUT_WORDS + axis] = sign | ((127u + low + v) << 23) | (v % 2 == 0 ? 0u : 0x00400000u);
        to[v * INPUT_WORDS + 6] = 0x3F000000u;
        to[v * INPUT_WORDS + 7] = ONE;
    }
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
    convert("guard", number, declaration, code, COORDINATE_FVF, 4 * INPUT_WORDS);
}

static void guards(void) {
    static const DWORD declaration[] = {STREAM, REG(0, 3), REG(1, 3), CLOSE};
    static const DWORD code[] = {VERSION, MOV, TO_POSITION, V(1), MOV, TO_COORDINATE, V(0), END};
    DWORD i;
    buffer(COORDINATE_FVF);
    for (i = 0; i < 8; i++) {
        guard(declaration, code, i < 4 ? 4 : 5, i % 4 < 2 ? 0 : 16, i % 2 == 0 ? 0u : 0x80000000u, i);
    }
}

static void outputs(void) {
    static const DWORD declaration[] = {STREAM, REG(0, 3), REG(1, 3), REG(2, 3), REG(3, 3), CLOSE};
    static const DWORD position[] = {VERSION, MOV, TO_POSITION, V(1), MOV, TO_COORDINATE, V(2), END};
    static const DWORD colored[] = {VERSION, MOV, TO_POSITION, V(0), MOV, TO_COLOR, V(1), MOV, TO_SPECULAR, V(2), MOV, TO_COORDINATE, V(3), END};
    static const DWORD bare[] = {VERSION, MOV, TO_POSITION, V(0), END};
    static const DWORD partly[] = {VERSION, MOV, TO_POSITION, V(0), MOV, 0xD0030000u, V(1), MOV, 0xE0010000u, V(3), END};
    fill_inputs(0);
    buffer(COORDINATE_FVF);
    convert("position", 9, declaration, position, COORDINATE_FVF, 4 * INPUT_WORDS);
    fill_inputs(1);
    convert("position.near", 10, declaration, position, COORDINATE_FVF, 4 * INPUT_WORDS);
    buffer(COLOR_FVF);
    convert("colors", 11, declaration, colored, COLOR_FVF, 4 * INPUT_WORDS);
    convert("bare", 12, declaration, bare, COLOR_FVF, 4 * INPUT_WORDS);
    convert("partly", 13, declaration, partly, COLOR_FVF, 4 * INPUT_WORDS);
    buffer(COORDINATE_FVF);
    convert("bare.coordinates", 14, declaration, bare, COORDINATE_FVF, 4 * INPUT_WORDS);
    fill_inputs(1);
    mixtures(declaration);
}

/* 受けるかだけを見るコード。 */
static void accepts(void) {
    static const DWORD declaration[] = {STREAM, REG(0, 3), REG(1, 3), CLOSE};
#define CODE(...) {VERSION, MOV, TO_POSITION, V(0), __VA_ARGS__, END}
    static const DWORD two_constants[] = CODE(0x02, 0x800F0000u, 0xA0E40000u, 0xA0E40001u);
    static const DWORD same_constant[] = CODE(0x02, 0x800F0000u, 0xA0E40000u, 0xA0E40000u);
    static const DWORD unwritten[] = CODE(MOV, 0xD00F0000u, 0x80E40001u);
    static const DWORD partly_written[] = CODE(MOV, 0x80010000u, V(1), MOV, 0xD00F0000u, 0x80E40000u);
    static const DWORD define[] = CODE(0x51, 0xA00F0000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u);
    static const DWORD three_temps[] = CODE(MOV, 0x800F0000u, V(1), MOV, 0x800F0001u, V(1), MOV, 0x800F0002u, V(1), 0x04, 0x800F0003u, 0x80E40000u, 0x80E40001u, 0x80E40002u);
    static const DWORD same_matrix[] = CODE(0x14, 0x800F0000u, V(1), V(0));
    static const DWORD mask_dot[] = CODE(0x09, 0x80010000u, V(1), V(1));
    static const DWORD write_constant[] = CODE(MOV, 0xA00F0000u, V(1));
    static const DWORD read_position[] = CODE(MOV, 0x800F0000u, 0xC0E40000u);
    static const DWORD read_address[] = CODE(MOV, 0x800F0000u, 0xB0E40000u);
    static const DWORD relative_alone[] = CODE(MOV, 0x800F0000u, 0xA0E42000u);
    /* 一部の成分だけ書いた一時レジスターを読む形。 */
    static const DWORD masked_copy[] = CODE(MOV, 0x80010000u, V(1), MOV, 0xD0010000u, 0x80E40000u);
    static const DWORD three_dot[] = CODE(MOV, 0x80070000u, V(1), 0x08, 0x800F0001u, 0x80E40000u, 0x80E40000u);
    static const DWORD scalar_w[] = CODE(MOV, 0x80080000u, V(1), 0x06, 0x800F0001u, 0x80FF0000u);
    static const DWORD replicated[] = CODE(MOV, 0x80010000u, V(1), MOV, 0x800F0001u, 0x80000000u);
    static const DWORD masked_add[] = CODE(MOV, 0x80020000u, V(1), 0x02, 0xD0020000u, 0x80E40000u, 0x80E40000u);
    static const DWORD other_address[] = CODE(MOV, 0xB0010000u, 0x90000001u, MOV, 0x800F0000u, 0xA0E42000u);
    static const DWORD *const codes[] = {two_constants, same_constant, unwritten, partly_written, define, three_temps, same_matrix, mask_dot, write_constant, read_position, read_address, relative_alone, masked_copy, three_dot, scalar_w, replicated, masked_add, other_address};
    DWORD i;
    for (i = 0; i < sizeof codes / sizeof codes[0]; i++) {
        DWORD handle = 0;
        DWORD hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)codes[i], (DWORD)&handle, 0);
        d3d_words("create", hr, &i, 1);
        if (hr == 0) {
            call1(DEVICE8_DELETE_VERTEX_SHADER, handle);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeVsOut");
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * INPUT_WORDS, 0, 0, 2, (DWORD)&source);
    buffer(COORDINATE_FVF);
    accepts();
    formats();
    outputs();
    guards();
    put("d3d8vsout: end\r\n");
    ExitProcess(42);
}
