/*
 * 画素シェーダーが小さい段を持つ立方体のテクスチャを tex で読む描画を測る Direct3D 8 のゲスト。段の間を点で選び、座標の広がりと
 * 段の偏りを替えた場面ごとに、画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 96u
#define CUBES 4u
/* 変換した位置、色、反射の色、三成分の座標の組四つ。 */
#define WORDS 18u
#define FORM (0x004u | 0x040u | 0x080u | 0x400u | 0x550000u)
#define ENDING 0x0000FFFFu

#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define ALL 0x000F0000u
#define PLAIN 0x00E40000u

static DWORD code[32];
static DWORD emitted;
static void *cubes[CUBES];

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

/* t0 を tex で読んで返すシェーダー。 */
static void build(void) {
    emitted = 0;
    put_word(0xFFFF0101u);
    fetch(66, 0, 0);
    put_word(1);
    put_word(TEMP(0) | ALL);
    put_word(ADDRESS(0) | PLAIN);
    put_word(ENDING);
}

static void make_cubes(void) {
    DWORD i, face, x, y;
    for (i = 0; i < CUBES; i++) {
        DWORD edge = 8u << below(3);
        DWORD level;
        DWORD form = rare(2) ? 21 : 23;
        DWORD bytes = form == 21 ? 4 : 2;
        line("cube", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, edge, 0, 0, form, 1, (DWORD)&cubes[i]));
        for (face = 0; face < 6; face++) {
            for (level = 0; edge >> level; level++) {
                DWORD locked[2] = {0, 0};
                SLOT(CALL5, cubes[i], CUBETEXTURE8_LOCK_RECT)(cubes[i], face, level, (DWORD)locked, 0, 0);
                for (y = 0; y < edge >> level; y++) {
                    for (x = 0; x < (edge >> level) * bytes; x++) {
                        ((BYTE *)(locked[1] + y * locked[0]))[x] = (BYTE)(word() >> 11);
                    }
                }
                SLOT(CALL2, cubes[i], CUBETEXTURE8_UNLOCK_RECT)(cubes[i], face, level);
            }
        }
    }
}

static void corners(DWORD *into) {
    DWORD i, k, t;
    float base[4][3];
    float spread = 0.05f + (float)(int)below(64) * 0.02f;
    for (t = 0; t < 4; t++) {
        for (k = 0; k < 3; k++) {
            base[t][k] = real(1.5f);
        }
    }
    for (i = 0; i < 6; i++) {
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(0.5f) + 0.5f);
        *into++ = bits(rare(2) ? 1.0f : real(0.75f) + 1.0f);
        *into++ = word();
        *into++ = word();
        for (t = 0; t < 4; t++) {
            for (k = 0; k < 3; k++) {
                *into++ = bits(base[t][k] + real(spread));
            }
        }
    }
}

static void scene(DWORD number) {
    DWORD list[6 * WORDS];
    DWORD values[4];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    build();
    d3d_words("code", number, code, emitted);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr != 0) {
        d3d_words("refused", hr, &number, 1);
        return;
    }
    hr = aim(target_formats[below(COUNT(target_formats))], NULL);
    hr |= clear(1, word(), ONE, 0);
    usual_states();
    for (i = 0; i < 4; i++) {
        values[i] = bits(real(1.5f));
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)values, 1);
    for (i = 0; i < 4; i++) {
        DWORD filter = 1 + below(2);
        stage(i, 11, i);
        stage(i, 16, filter);
        stage(i, 17, filter);
        stage(i, 18, 1);
        stage(i, 19, bits(number % 3 == 0 ? real(2.0f) : 0.0f));
        stage(i, 24, 0);
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)cubes[below(CUBES)]);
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
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8pscubemip");
    make_cubes();
    for (i = 0; i < SCENES; i++) {
        scene(i);
    }
    put("d3d8pscubemip: end\r\n");
    ExitProcess(42);
}
