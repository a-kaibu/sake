/*
 * 整数の重みの標本を切り捨てる条件 (D3D8.TEX.SUMS) を画素シェーダーで測る Direct3D 8 のゲスト。
 * 定数は 1 なので、どの並びも段 0 の標本をそのまま出す。
 */
#define SCENE_DUMP
#include "d3d8scene.h"

#define SCENES 8u
/* 変換した位置、色、反射の色、四成分の座標の組六つ。 */
#define WORDS 30u
#define FORM (0x004u | 0x040u | 0x080u | 0x600u | 0x0AAA0000u)
static void corners(DWORD *into) {
    DWORD i, k;
    for (i = 0; i < 6; i++) {
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(0.5f) + 0.5f);
        *into++ = bits(rare(2) ? 1.0f : real(0.75f) + 1.0f);
        *into++ = word();
        *into++ = word();
        for (k = 0; k < 24; k++) {
            *into++ = bits(k % 4 == 0 || k % 4 == 1 ? real(1.5f) : real(0.75f) + 1.25f);
        }
    }
}

#define T0 0xB0E40000u
#define T1 0xB0E40001u
#define R0 0x80E40000u
#define R1 0x80E40001u
#define C0 0xA0E40000u

static const DWORD shaders[][20] = {
    /* 写すだけ。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 0x0000FFFF},
    /* 標本を演算で読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 5, 0x800F0000, T0, C0, 0x0000FFFF},
    /* 写した先を演算で読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 5, 0x800F0000, R0, C0, 0x0000FFFF},
    /* 他の標本は演算で読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 66, 0xB00F0001, 1, 0x80070000, T0, 2, 0x80080000, T1, C0, 0x0000FFFF},
    /* 標本を読まない演算がある。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 2, 0x800F0001, C0, C0, 0x0000FFFF},
    /* 同じ標本を写して、演算でも読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x80080000, T0, 5, 0x80070000, T0, C0, 0x0000FFFF},
    /* 1.4: 読まない演算がある。 */
    {0xFFFF0104, 66, 0x800F0000, 0xB0E40000, 1, 0x800F0000, R0, 5, 0x800F0001, C0, C0, 0x0000FFFF},
    /* 1.4: 写した先を演算で読む。 */
    {0xFFFF0104, 66, 0x800F0001, 0xB0E40000, 1, 0x800F0000, R1, 5, 0x800F0000, R0, C0, 0x0000FFFF},
    /* 標本を読む演算の答えは読まれない。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 2, 0x800F0001, T0, C0, 0x0000FFFF},
    /* 写した先のアルファだけを演算で読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 5, 0x80080000, R0, C0, 0x0000FFFF},
    /* 写した先の色だけを演算で読む。 */
    {0xFFFF0101, 66, 0xB00F0000, 1, 0x800F0000, T0, 5, 0x80070000, R0, C0, 0x0000FFFF},
};

#define KINDS 11

static void scene(DWORD number) {
    DWORD list[6 * WORDS];
    DWORD handle = 0;
    DWORD hr;
    DWORD i, k;
    DWORD one[4];
    hr = aim(21, NULL);
    hr |= clear(1, 0, ONE, 0);
    usual_states();
    for (i = 0; i < 4; i++) {
        one[i] = ONE;
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)one, 1);
    for (i = 0; i < 2; i++) {
        stage(i, 11, 0);
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 16, 2);
        stage(i, 17, 2);
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)textures[below(TEXTURES)]);
    }
    corners(list);
    for (i = 0; i < 6; i++) {
        list[i * WORDS + 4] = 0xFFFFFFFFu;
    }
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    for (k = 0; k < KINDS; k++) {
        hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)shaders[k], (DWORD)&handle);
        hr |= clear(1, 0, ONE, 0);
        call1(DEVICE8_SET_PIXEL_SHADER, handle);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(4, 2, list, WORDS);
        call0(DEVICE8_END_SCENE);
        call1(DEVICE8_SET_PIXEL_SHADER, 0);
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
        picture("kind", number * 16 + k, hr);
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8pssum");
    make_textures();
    for (i = 0; i < SCENES; i++) {
        scene(i);
    }
    put("d3d8pssum: end\r\n");
    ExitProcess(42);
}
