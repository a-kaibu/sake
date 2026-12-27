#define SCENE_DUMP
/*
 * Direct3D 8 の点と線で塗る三角形のシナリオ (d3d8)。D3DRS_FILLMODE が POINT か WIREFRAME の描画を、形・裏表の消し方・遠近・切り取り・
 * 塗り方・重なりの足し算を乱数で選んで作り、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define PICTURES 240u

static DWORD filled(DWORD i) {
    static const DWORD kinds[] = {4, 5, 6};
    static const DWORD most[] = {2, 4, 4};
    static DWORD list[MOST * 11];
    int is_open = i % 3 == 2;
    const VERTEX *form = is_open ? &open[i & 1] : &placed[i & 1 ? 0 : 5];
    DWORD pick = below(3);
    usual_states();
    render(137, 0);
    render(24, 0);
    render(154, bits(rare(3) ? real(3) + 4 : 1.0f));
    render(8, 1 + (i >> 1 & 1));
    render(22, 1 + below(3));
    render(9, 1 + below(2));
    render(7, 0);
    if (rare(2)) {
        render(27, 1);
        render(19, 2);
        render(20, 2);
    }
    if (is_open) {
        matrices();
    }
    stage(0, 1, 2);
    stage(0, 2, (i & 1) != 0 ? 0 : 2);
    stage(0, 4, 2);
    stage(0, 5, (i & 1) != 0 ? 0 : 2);
    stage(0, 11, 0);
    stage(0, 24, 0);
    stage(0, 16, 1);
    stage(0, 17, 1);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % TEXTURES]);
    vertices(list, form, MOST, rare(2));
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    return draw_up(kinds[pick], 1 + below(most[pick]), list, form->words);
}

void entry(void) {
    static const DWORD unsettled[] = {15};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8fill");
    make_textures();
    for (i = 0; i < PICTURES; i++) {
        DWORD hr = aim(21, NULL);
        hr |= clear(1, word(), ONE, 0);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= filled(i);
        call0(DEVICE8_END_SCENE);
        if (is_settled(unsettled, COUNT(unsettled), i)) {
            picture("fill", i, hr);
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    put("d3d8fill: end\r\n");
    ExitProcess(42);
}
