#define SCENE_DUMP
/*
 * 画素シェーダー (ps_1_1 から ps_1_4) を測る Direct3D 8 のゲスト。命令・修飾子・定数・テクスチャ・頂点を乱数で選んだ場面を一つずつ描き、
 * 作る呼び出しの結果と、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

/* 版ごとの、mov 一つと演算の場面の数。 */
#define SCENES 96u
/* 場面の頂点の形: 変換済みの位置、色、反射の色、座標の組二つ。 */
#define WORDS 10u
/* 一つのシェーダーの語の数の上限。 */
#define CODE 64u

#define ENDING 0x0000FFFFu

/* 書く先のレジスター。 */
#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define ALL 0x000F0000u
#define RGB 0x00070000u
#define ALPHA 0x00080000u

/* 読むレジスター。 */
#define READ_TEMP(n) (0x80000000u | (n))
#define READ_INPUT(n) (0x90000000u | (n))
#define READ_CONSTANT(n) (0xA0000000u | (n))
#define READ_ADDRESS(n) (0xB0000000u | (n))

static DWORD code[CODE];
static DWORD emitted;

static void put_word(DWORD value) {
    code[emitted++] = value;
}

/* 読む引数: 選んだレジスターに、要素の繰り返しと修飾子を付ける。`temps` は読める一時の数。 */
static DWORD source(DWORD minor, DWORD temps) {
    static const DWORD swizzles[] = {0xE4, 0xE4, 0xE4, 0xFF, 0xAA};
    static const DWORD modifiers[] = {0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8};
    DWORD pick = below(6);
    DWORD from = pick == 0   ? READ_INPUT(below(2))
                 : pick == 1 ? READ_CONSTANT(below(4))
                 : pick == 2 ? (minor == 4 ? READ_TEMP(below(2)) : READ_ADDRESS(below(2)))
                             : (temps == 0 ? READ_INPUT(below(2)) : READ_TEMP(below(temps)));
    DWORD swizzle = swizzles[below(minor == 4 ? COUNT(swizzles) : COUNT(swizzles) - 1)];
    DWORD modifier = modifiers[below(minor == 4 ? COUNT(modifiers) : COUNT(modifiers) - 2)];
    return from | (swizzle << 16) | (modifier << 24);
}

/* 演算の命令を一つ置く。書く先は r0 か r1。 */
static void arithmetic(DWORD minor, DWORD to, DWORD temps) {
    static const DWORD operations[][2] = {{1, 1}, {2, 2}, {3, 2}, {4, 3}, {5, 2}, {8, 2}, {18, 3}, {80, 3}, {88, 3}, {9, 2}};
    static const DWORD shifts[] = {0, 0, 0, 1, 2, 0xF};
    DWORD count = minor == 1 ? COUNT(operations) - 2 : COUNT(operations);
    DWORD pick = below(count);
    DWORD mask = rare(4) ? RGB : ALL;
    DWORD modifier = (rare(4) ? 1u << 20 : 0) | (shifts[below(COUNT(shifts))] << 24);
    DWORD i;
    put_word(operations[pick][0]);
    put_word(to | mask | modifier);
    for (i = 0; i < operations[pick][1]; i++) {
        DWORD from = source(minor, temps);
        /* cnd の一つ目は r0.a だけが通る。 */
        if (operations[pick][0] == 80 && i == 0 && minor != 4) {
            from = READ_TEMP(0) | (0xFFu << 16);
        }
        put_word(from);
    }
}

/* 版 1.`minor` のシェーダーを作る。`steps` は演算の数。 */
static void build(DWORD minor, DWORD steps) {
    DWORD i, k;
    emitted = 0;
    put_word(0xFFFF0100u | minor);
    if (rare(3)) {
        put_word(81);
        put_word(0xA00F0000u | below(4));
        for (k = 0; k < 4; k++) {
            put_word(bits(real(2.5f)));
        }
    }
    for (i = 0; i < 2; i++) {
        if (minor == 4) {
            /* texld rN, tN */
            put_word(66);
            put_word(TEMP(i) | ALL);
            put_word(0xB0E40000u | i);
        } else {
            put_word(66);
            put_word(ADDRESS(i) | ALL);
        }
    }
    for (i = 0; i < steps; i++) {
        DWORD to = i + 1 == steps ? TEMP(0) : TEMP(below(2));
        arithmetic(minor, to, minor == 4 ? 2 : (i == 0 ? 0 : 1));
    }
    put_word(ENDING);
}

static void constants(void) {
    DWORD values[16];
    DWORD i;
    for (i = 0; i < 16; i++) {
        values[i] = bits(real(2.5f));
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)values, 4);
}

static void scene(DWORD number, DWORD minor) {
    /* 実機と違う画素の残る場面 (docs/measured/d3d8.md)。 */
    static const DWORD unsettled[] = {87};
    DWORD list[MOST * WORDS];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    VERTEX form;
    form.fvf = 0x2C4;
    form.words = WORDS;
    build(minor, 1 + below(4));
    d3d_words("code", number, code, emitted);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr != 0) {
        d3d_words("refused", hr, &number, 1);
        return;
    }
    hr = aim(target_formats[below(COUNT(target_formats))], NULL);
    hr |= clear(1, word(), ONE, 0);
    usual_states();
    constants();
    for (i = 0; i < 2; i++) {
        stage(i, 11, i);
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 16, 1 + below(2));
        stage(i, 17, 1 + below(2));
        stage(i, 24, 0);
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)textures[below(TEXTURES)]);
    }
    /* 霧と反射の色の足し込みが、シェーダーの後にも掛かるか。 */
    render(29, rare(4));
    render(28, rare(4));
    render(34, word());
    vertices(list, &form, 6, rare(2));
    call1(DEVICE8_SET_VERTEX_SHADER, form.fvf);
    call1(DEVICE8_SET_PIXEL_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    if (is_settled(unsettled, COUNT(unsettled), number)) {
        picture("ps", number, hr);
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8ps");
    make_textures();
    for (i = 0; i < 4 * SCENES; i++) {
        scene(i, 1 + i / SCENES);
    }
    for (i = 0; i < TEXTURES; i++) {
        SLOT(CALL0, textures[i], TEXTURE8_RELEASE)(textures[i]);
    }
    put("d3d8ps: end\r\n");
    ExitProcess(42);
}
