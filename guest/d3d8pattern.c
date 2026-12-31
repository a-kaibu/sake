/*
 * D3DRS_LINEPATTERN を据えた描画を測る Direct3D 8 のゲスト。模様を替えて線と三角形と点を描き、場面ごとに画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 96u
/* 変換した位置と色。 */
#define WORDS 5u

static void scene(DWORD number) {
    static const DWORD patterns[] = {0, 0x00000001, 0xFFFF0001, 0x55550001, 0xF0F00001, 0xF0F00003, 0x00010002, 0x80000004, 0x00FF0000, 0x0000FFFF, 0x33330007, 0xAAAA0001};
    static const DWORD kinds[] = {2, 3, 4, 1};
    static const DWORD most[] = {4, 6, 2, 6};
    DWORD list[8 * WORDS];
    DWORD pattern = patterns[number % COUNT(patterns)];
    DWORD pick = number / COUNT(patterns) % COUNT(kinds);
    DWORD antialias = number / 48;
    DWORD hr, i;
    for (i = 0; i < 8; i++) {
        list[i * WORDS] = bits((float)(int)below(SIDE * 4) * 0.25f);
        list[i * WORDS + 1] = bits((float)(int)below(SIDE * 4) * 0.25f);
        list[i * WORDS + 2] = bits(0.5f);
        list[i * WORDS + 3] = bits(1.0f);
        list[i * WORDS + 4] = word() | 0xFF000000u;
    }
    hr = aim(21, NULL);
    hr |= clear(1, 0, ONE, 0);
    usual_states();
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    render(7, 0);
    render(22, 1);
    render(137, 0);
    render(10, pattern);
    render(40, antialias);
    call1(DEVICE8_SET_VERTEX_SHADER, 0x44);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(kinds[pick], most[pick], list, WORDS);
    call0(DEVICE8_END_SCENE);
    render(10, 0);
    render(40, 0);
    picture("pattern", number, hr);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8pattern");
    for (i = 0; i < SCENES; i++) {
        scene(i);
    }
    put("d3d8pattern: end\r\n");
    ExitProcess(42);
}
