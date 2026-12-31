/*
 * 画素シェーダーが体積のテクスチャを読む描画を測る Direct3D 8 のゲスト。組ごとに乱数の場面を描き、作る呼び出しの結果と画素の
 * FNV-1a を書く。初めの組は小さい段を持つ体積も読む。
 */
#include "d3d8scene.h"

#define SCENES 24u
#define RECIPES 5u
#define VOLUMES 4u
/* 変換した位置、色、反射の色、三成分の座標の組四つ。 */
#define WORDS 18u
#define FORM (0x004u | 0x040u | 0x080u | 0x400u | 0x550000u)
#define ENDING 0x0000FFFFu

#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define CONSTANT(n) (0xA0000000u | (n))
#define COLOR(n) (0x90000000u | (n))
#define ALL 0x000F0000u
#define PLAIN 0x00E40000u
#define SIGNED (PLAIN | 4u << 24)

static DWORD code[32];
static DWORD emitted;
static void *volumes[VOLUMES];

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

/* 組 `recipe` のシェーダー: tex、法線の正規化の内積、texm3x3tex、texm3x3spec、texm3x3vspec。 */
static void build(DWORD recipe) {
    DWORD from = ADDRESS(0) | PLAIN | (rare(2) ? 4u << 24 : 0);
    emitted = 0;
    put_word(0xFFFF0101u);
    fetch(66, 0, 0);
    if (recipe == 1) {
        /* dp3 r0, t0_bx2, v0_bx2 */
        put_word(8);
        put_word(TEMP(0) | ALL);
        put_word(ADDRESS(0) | SIGNED);
        put_word(COLOR(0) | SIGNED);
        put_word(ENDING);
        return;
    }
    if (recipe >= 2) {
        fetch(73, 1, from);
        fetch(73, 2, from);
        if (recipe == 2) {
            fetch(74, 3, from);
        } else if (recipe == 3) {
            put_word(76);
            put_word(ADDRESS(3) | ALL);
            put_word(from);
            put_word(CONSTANT(0) | PLAIN);
        } else {
            fetch(77, 3, from);
        }
    }
    put_word(1);
    put_word(TEMP(0) | ALL);
    put_word(ADDRESS(recipe >= 2 ? 3 : 0) | PLAIN);
    put_word(ENDING);
}

static void make_volumes(void) {
    DWORD i, level, x, y, z;
    for (i = 0; i < VOLUMES; i++) {
        DWORD width = 2u << below(3);
        DWORD height = 2u << below(3);
        DWORD depth = 2u << below(3);
        DWORD form = rare(2) ? 21 : 23;
        DWORD bytes = form == 21 ? 4 : 2;
        DWORD levels = i < 2 ? 1 : 3;
        line("volume", SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, width * 2, height * 2, depth * 2, levels, 0, form, 1, (DWORD)&volumes[i]));
        for (level = 0; level < levels; level++) {
            DWORD locked[3] = {0, 0, 0};
            SLOT(CALL4, volumes[i], VOLUMETEXTURE8_LOCK_BOX)(volumes[i], level, (DWORD)locked, 0, 0);
            for (z = 0; z < (depth * 2) >> level; z++) {
                for (y = 0; y < (height * 2) >> level; y++) {
                    for (x = 0; x < ((width * 2) >> level) * bytes; x++) {
                        ((BYTE *)(locked[2] + z * locked[1] + y * locked[0]))[x] = (BYTE)(word() >> 11);
                    }
                }
            }
            SLOT(CALL1, volumes[i], VOLUMETEXTURE8_UNLOCK_BOX)(volumes[i], level);
        }
    }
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

static void scene(DWORD number, DWORD recipe) {
    DWORD list[6 * WORDS];
    DWORD values[4];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    build(recipe);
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
        /* 小さい段は、座標で読む初めの組だけで使う。 */
        stage(i, 18, recipe == 0 ? below(3) : 0);
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 25, 1 + below(3));
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)volumes[below(VOLUMES)]);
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
    start("d3d8psvolume");
    make_volumes();
    for (i = 0; i < RECIPES * SCENES; i++) {
        scene(i, i / SCENES);
    }
    put("d3d8psvolume: end\r\n");
    ExitProcess(42);
}
