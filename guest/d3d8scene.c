/*
 * Direct3D 8 の画素のシナリオ (d3d8)。乱数で選んだ状態・テクスチャ・頂点の場面を描き、描く先の画素の FNV-1a を書く。規則ごとの画素は
 * kikizake の d3d8draw が測り、ここは装置の状態と頂点と面から同じ画素になることを確かめる。
 */
#include "d3d8scene.h"

#define DRAWS 3u
#define SCENES 240u
#define BEYOND 60u

static void render_states(int is_open) {
    DWORD i;
    for (i = 0; i < COUNT(choices); i++) {
        const CHOICE *choice = &choices[i];
        render(choice->state, rare(2) ? choice->least + below(choice->count) : choice->usual);
    }
    render(24, below(256));
    render(28, !is_open && rare(3));
    render(34, word());
    render(36, bits(real(0.5f)));
    render(37, bits(real(0.5f) + 0.75f));
    render(38, bits(real(1) + 1.25f));
    render(57, below(256));
    render(58, rare(3) ? below(256) : 0xFFFFFFFFu);
    render(59, rare(3) ? below(256) : 0xFFFFFFFFu);
    render(60, word());
    render(137, 0);
    render(142, below(2));
    render(143, below(2));
    render(154, bits(real(4) + 5));
    render(157, is_open && rare(2));
    render(158, bits(real(0.5f) + 0.75f));
    render(159, bits(real(0.25f) + 0.25f));
    render(160, bits(real(0.25f) + 0.25f));
}

static void texture_stages(const VERTEX *form, int is_open) {
    DWORD used = 1 + below(3);
    DWORD i, k;
    for (i = 0; i < used; i++) {
        DWORD kind = 0;
        combine(i, 1, 26);
        combine(i, 4, 27);
        if (is_open && rare(3)) {
            /* 法線から座標を作る段は、法線のある頂点だけに使う (無ければ Windows の答えは毎回違う)。 */
            kind = ((form->fvf & 0x10) != 0 ? 1 + below(3) : 2) << 16;
        }
        stage(i, 11, kind | below(2));
        stage(i, 13, 1 + below(5));
        stage(i, 14, 1 + below(5));
        stage(i, 15, word());
        stage(i, 16, 1 + below(3));
        stage(i, 17, 1 + below(3));
        stage(i, 21, 1 + below(4));
        stage(i, 24, rare(4) ? 2 : 0);
        for (k = 7; k <= 10; k++) {
            stage(i, k, bits(real(0.5f)));
        }
        stage(i, 22, bits(real(0.5f) + 0.5f));
        stage(i, 23, bits(real(0.25f)));
        call2(DEVICE8_SET_TEXTURE, i, rare(6) || form->fvf < 0x100 ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    stage(used, 1, 1);
    stage(used, 4, 1);
}

static void viewport(void) {
    DWORD part[6] = {0, 0, SIDE, SIDE, 0, ONE};
    if (rare(3)) {
        part[0] = below(12);
        part[1] = below(12);
        part[2] = 1 + below(SIDE - part[0]);
        part[3] = 1 + below(SIDE - part[1]);
        part[4] = bits(real(0.25f) + 0.25f);
        part[5] = bits(real(0.125f) + 0.875f);
    }
    call1(DEVICE8_SET_VIEWPORT, (DWORD)part);
}

/* 一回の描画: 三角形を多く、時々点と線を描く。 */
static DWORD draw(void) {
    static DWORD list[MOST * 11];
    static const DWORD kinds[] = {4, 5, 6, 4, 5, 6, 1, 2, 3};
    static const DWORD most[] = {2, 4, 4, 2, 4, 4, 6, 3, 5};
    static const WORD order[MOST] = {5, 3, 1, 0, 2, 4};
    DWORD pick = below(COUNT(kinds));
    int is_line = kinds[pick] == 2 || kinds[pick] == 3;
    int is_open = !is_line && rare(3);
    const VERTEX *form = is_open ? &open[below(COUNT(open))] : &placed[below(COUNT(placed))];
    DWORD count = 1 + below(most[pick]);
    vertices(list, form, MOST, is_line);
    render_states(is_open);
    texture_stages(form, is_open);
    viewport();
    if (is_open) {
        matrices();
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    if (rare(2)) {
        return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kinds[pick], 0, MOST, count, (DWORD)order, 101, (DWORD)list, 4 * form->words);
    }
    return draw_up(kinds[pick], count, list, form->words);
}

static void scenes(void) {
    static const DWORD unsettled[] = {0x28, 0x3E, 0x49, 0x71, 0x76, 0xA6, 0xBF, 0xC5, 0xE4, 0xE5, 0xE9};
    void *depth = NULL;
    DWORD i, k;
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&depth));
    for (i = 0; i < SCENES; i++) {
        DWORD hr = aim(target_formats[below(COUNT(target_formats))], depth);
        hr |= clear(7, word(), bits(real(0.5f) + 0.5f), below(256));
        call0(DEVICE8_BEGIN_SCENE);
        for (k = 0; k < DRAWS; k++) {
            hr |= draw();
#ifdef SCENE_DUMP
            picture(" draw", k, hr);
#endif
        }
        call0(DEVICE8_END_SCENE);
        if (is_settled(unsettled, COUNT(unsettled), i)) {
            picture("scene", i, hr);
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    SLOT(CALL0, depth, SURFACE8_RELEASE)(depth);
}

/* 画素を変えないはずの描画の状態を一つずつ変えた、同じ場面。 */
static void quiet(void) {
    static const DWORD states[][3] = {
        {16, 0, 1}, {26, 1, 0}, {40, 1, 0}, {48, 1, 0}, {136, 0, 1}, {139, 0xFF804020u, 0}, {140, 1, 0}, {141, 0, 1}, {145, 0, 1}, {146, 0, 2},
        {147, 1, 0}, {148, 1, 0}, {153, 1, 0}, {156, 1, 0}, {161, 0, 1}, {162, 0, 0xFFFFFFFFu}, {163, 1, 0}, {164, ONE + 0x800000u, ONE}, {165, 1, 0}, {167, 1, 0}, {170, 1, 0}, {172, 1, 3}, {173, 2, 1},
    };
    static const DWORD forms[] = {21, 23};
    DWORD f, i, k, v;
    for (f = 0; f < COUNT(forms); f++) {
        aim(forms[f], NULL);
        for (i = 0; i <= COUNT(states); i++) {
            static const DWORD kinds[] = {4, 3, 1};
            DWORD number = i == COUNT(states) ? 0 : states[i][0];
            DWORD hr = 0;
            if (number != 0) {
                render(number, states[i][1]);
            }
            seed = 0x9E3779B9u;
            clear(1, 0xFF102030u, ONE, 0);
            call0(DEVICE8_BEGIN_SCENE);
            for (k = 0; k < COUNT(kinds); k++) {
                DWORD list[MOST * 11];
                vertices(list, &placed[1], MOST, 1);
                call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[0]);
                call1(DEVICE8_SET_VERTEX_SHADER, placed[1].fvf);
                render(154, bits(6));
                render(22, 1);
                hr |= draw_up(kinds[k], 2, list, placed[1].words);
                if (kinds[k] == 3) {
                    continue;
                }
                vertices(list, &open[1], MOST, 1);
                for (v = 0; v < MOST; v++) {
                    list[v * open[1].words + 2] = bits(0.5f);
                }
                render(137, 0);
                call1(DEVICE8_SET_VERTEX_SHADER, open[1].fvf);
                hr |= draw_up(kinds[k], 2, list, open[1].words);
            }
            call0(DEVICE8_END_SCENE);
            picture("quiet", number, hr);
            if (number != 0) {
                render(number, states[i][2]);
            }
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
}

/* 手前と奥の面をまたぐ三角形と、遠近のある線。状態は初めのまま、一枚ずつ。 */
static void beyond(void) {
    static const DWORD kinds[] = {4, 2, 4, 2, 2};
    DWORD i, k;
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    for (i = 0; i < BEYOND; i++) {
        DWORD list[3 * 5];
        DWORD kind = kinds[i % COUNT(kinds)];
        int is_open = i % COUNT(kinds) != 4;
        const VERTEX *form = is_open ? &open[0] : &placed[0];
        DWORD hr = aim(21, NULL);
        clear(1, 0, ONE, 0);
        for (k = 0; k < 4; k++) {
            stage(k, 1, k == 0 ? 2 : 1);
            stage(k, 4, k == 0 ? 2 : 1);
            stage(k, 2, 0);
            stage(k, 5, 0);
        }
        usual_states();
        for (k = 2; k <= 256; k = k == 2 ? 3 : k == 3 ? 256 : 257) {
            DWORD matrix[16];
            DWORD at;
            for (at = 0; at < 16; at++) {
                matrix[at] = at % 5 == 0 ? ONE : 0;
            }
            if (k == 3 && i % 3 != 0) {
                matrix[11] = bits(real(0.5f));
            }
            call2(DEVICE8_SET_TRANSFORM, k, (DWORD)matrix);
        }
        vertices(list, form, 3, 0);
        for (k = 0; is_open && k < 3; k++) {
            list[k * form->words + 2] = bits(real(1) + 0.5f);
        }
        call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(kind, 1, list, form->words);
        call0(DEVICE8_END_SCENE);
        picture("beyond", i, hr);
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
}

/* 形式ごとの、置き場所と使い道の組で平らなテクスチャを作る答え (0 なら作れた) と、Lock の行の幅。 */
static void pools(void) {
    static const DWORD formats[] = {
        20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 40, 41, 50, 51, 52, 60, 61, 62, 63, 64, 65, 67, 70, 71, 75, 77, 79, 80,
        81, 82, 83, 110, 111, 112, 113, 114, 115, 116, 0x31545844, 0x32545844, 0x33545844, 0x34545844, 0x35545844, 0x59565955, 0x32595559,
    };
    static const DWORD places[][2] = {{0, 0}, {0, 1}, {0, 2}, {0, 3}, {1, 0}, {0x200, 0}, {0x200, 2}};
    DWORD i, k;
    for (i = 0; i < COUNT(formats); i++) {
        DWORD got[COUNT(places) + 1];
        got[COUNT(places)] = 0;
        for (k = 0; k < COUNT(places); k++) {
            void *made = NULL;
            got[k] = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, places[k][0], formats[i], places[k][1], (DWORD)&made);
            if (made != NULL) {
                if (k == 3) {
                    DWORD locked[2] = {0, 0};
                    SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, 0, (DWORD)locked, 0, 0);
                    SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, 0);
                    got[COUNT(places)] = locked[0];
                }
                SLOT(CALL0, made, TEXTURE8_RELEASE)(made);
            }
        }
        d3d_words("pool", formats[i], got, COUNT(got));
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8scene");
    make_textures();
    quiet();
    scenes();
    beyond();
    pools();
    for (i = 0; i < TEXTURES; i++) {
        SLOT(CALL0, textures[i], TEXTURE8_RELEASE)(textures[i]);
    }
    put("d3d8scene: end\r\n");
    ExitProcess(42);
}
