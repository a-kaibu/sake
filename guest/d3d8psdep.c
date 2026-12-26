/*
 * 画素シェーダーの、三成分の座標を読むテクスチャの命令と、先に読んだテクスチャの値で次を読む命令 (texbem・texreg2*・texm3x*・texdp3*) を測る
 * Direct3D 8 のゲスト。版と命令の組ごとに乱数の場面を描き、作る呼び出しの結果と画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 10u
#define RECIPES 14u
/* 変換した位置、色、反射の色、三成分の座標の組四つ。 */
#define WORDS 18u
#define FORM (0x004u | 0x040u | 0x080u | 0x400u | 0x550000u)
#define CODE 64u
#define ENDING 0x0000FFFFu

#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define CONSTANT(n) (0xA0000000u | (n))
#define ALL 0x000F0000u
#define PLAIN 0x00E40000u

static DWORD code[CODE];
static DWORD emitted;

static void put_word(DWORD value) {
    code[emitted++] = value;
}

/* 命令 `op` の書く t`to` と、読む引数 `from`。 */
static void fetch(DWORD op, DWORD to, DWORD from) {
    put_word(op);
    put_word(ADDRESS(to) | ALL);
    if (from != 0) {
        put_word(from);
    }
}

/* 版 1.`minor` の組 `recipe` のシェーダー。`signed_` は前に読んだ値を _bx2 で読むか。 */
static void build(DWORD minor, DWORD recipe, DWORD signed_) {
    static const DWORD single[] = {67, 68, 69, 70, 82, 83, 85};
    DWORD from = ADDRESS(0) | PLAIN | (signed_ ? 4u << 24 : 0);
    DWORD last = 0, i, k;
    emitted = 0;
    put_word(0xFFFF0100u | minor);
    if (recipe == 0) {
        for (i = 0; i < 4; i++) {
            fetch(rare(3) ? 65 : 64, i, 0);
        }
        last = 4;
    } else if (recipe == 1) {
        fetch(66, 0, 0);
        fetch(64, 1, 0);
        fetch(65, 2, 0);
        fetch(66, 3, 0);
        last = 3;
    } else {
        fetch(66, 0, 0);
        if (recipe < 9) {
            fetch(single[recipe - 2], 1, from);
            last = 1;
        } else if (recipe == 9) {
            fetch(71, 1, from);
            fetch(72, 2, from);
            last = 2;
        } else {
            fetch(73, 1, from);
            fetch(73, 2, from);
            if (recipe == 10) {
                fetch(74, 3, from);
            } else if (recipe == 11) {
                fetch(86, 3, from);
            } else if (recipe == 12) {
                put_word(76);
                put_word(ADDRESS(3) | ALL);
                put_word(from);
                put_word(CONSTANT(0) | PLAIN);
            } else {
                fetch(77, 3, from);
            }
            last = 3;
        }
    }
    put_word(1);
    put_word(TEMP(0) | ALL);
    if (recipe == 0) {
        /* 捨てない番号を一つ出す。 */
        for (k = 0; k < 4 && code[1 + 2 * k] != 64; k++) {
        }
        put_word(k < 4 ? ADDRESS(k) | PLAIN : 0x90E40000u);
    } else {
        put_word(ADDRESS(last) | PLAIN);
    }
    put_word(ENDING);
}

static void corners(DWORD *into) {
    DWORD i, k;
    for (i = 0; i < 6; i++) {
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(0.5f) + 0.5f);
        *into++ = bits(rare(2) ? 1.0f : real(0.75f) + 1.0f);
        *into++ = word();
        *into++ = word();
        for (k = 0; k < 12; k++) {
            *into++ = bits(real(1.5f));
        }
    }
}

static void constants(void) {
    DWORD values[16];
    DWORD i;
    for (i = 0; i < 16; i++) {
        values[i] = bits(real(2.5f));
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)values, 4);
}

static void scene(DWORD number, DWORD minor, DWORD recipe) {
    DWORD list[6 * WORDS];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    build(minor, recipe, rare(2));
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
    for (i = 0; i < 4; i++) {
        DWORD state;
        stage(i, 11, i);
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 16, 1 + below(2));
        stage(i, 17, 1 + below(2));
        stage(i, 24, 0);
        /* 凹凸の行列と、明るさの倍率とずれ。 */
        for (state = 7; state <= 10; state++) {
            stage(i, state, bits(real(1)));
        }
        stage(i, 22, bits(real(2)));
        stage(i, 23, bits(real(1)));
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)textures[below(TEXTURES)]);
    }
    corners(list);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    call1(DEVICE8_SET_PIXEL_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    picture("ps", number, hr);
    if (number == 30 || number == 170 || number == 310) {
        /* 同じ状態を texbem で描く。 */
        for (i = 1; i < emitted; i++) {
            if (code[i] == 68) {
                code[i] = 67;
            }
        }
        call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
        hr = clear(1, 0, ONE, 0);
        call1(DEVICE8_SET_PIXEL_SHADER, handle);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(4, 2, list, WORDS);
        call0(DEVICE8_END_SCENE);
        call1(DEVICE8_SET_PIXEL_SHADER, 0);
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
        picture("ps", number + 1000, hr);
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8psdep");
    make_textures();
    for (i = 0; i < 3 * RECIPES * SCENES; i++) {
        scene(i, 1 + i / (RECIPES * SCENES), i / SCENES % RECIPES);
    }
    put("d3d8psdep: end\r\n");
    ExitProcess(42);
}
