#define SCENE_DUMP
/*
 * Direct3D 8 の画素の規則のシナリオ (d3d8)。標本・二つのテクスチャを見る演算・段の重ね・混ぜ・霧・段の答えの切り詰め・頂点を分け合う番号・
 * 頂点に無い座標と反射の色の規則を一つずつ効かせた描画を乱数で作り、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

static void plain(void) {
    usual_states();
    render(22, 1);
    render(137, 0);
    render(24, 0);
    render(60, word());
    render(142, 1);
    render(143, 0);
    render(154, bits(real(4) + 5));
    render(157, 0);
}

static void still(DWORD index, DWORD flip) {
    DWORD k;
    stage(index, 11, 0);
    stage(index, 24, 0);
    stage(index, 13, 1 + below(5));
    stage(index, 14, 1 + below(5));
    stage(index, 15, word());
    stage(index, 16, 1 + below(flip));
    stage(index, 17, 1 + below(flip));
    stage(index, 21, 1 + below(4));
    for (k = 7; k <= 10; k++) {
        stage(index, k, bits(real(0.5f)));
    }
}

static void end_stage(DWORD index) {
    stage(index, 1, 1);
    stage(index, 4, 1);
}

static DWORD list[MOST * 11];

static DWORD shape(const VERTEX *form, int is_line, int is_flat) {
    static const DWORD kinds[] = {4, 5, 6};
    static const DWORD most[] = {2, 4, 4};
    DWORD pick = below(3);
    vertices(list, form, MOST, is_flat);
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    if (is_line) {
        return rare(2) ? draw_up(2, 3, list, form->words) : draw_up(3, 5, list, form->words);
    }
    if (rare(12)) {
        return draw_up(1, 6, list, form->words);
    }
    return draw_up(kinds[pick], most[pick], list, form->words);
}

/* 全ての画素が同じ値になる四角。 */
static DWORD even(const VERTEX *form) {
    DWORD i, k;
    vertices(list, form, MOST, 1);
    for (i = 0; i < 4; i++) {
        DWORD *at = list + i * form->words;
        for (k = 4; k < form->words; k++) {
            at[k] = list[k];
        }
        at[0] = bits((i & 1) != 0 ? 30.0f : -1.0f);
        at[1] = bits((i & 2) != 0 ? 30.0f : -1.0f);
        at[2] = bits(0.5f);
        at[3] = ONE;
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    return draw_up(5, 2, list, form->words);
}

static DWORD fetch(DWORD i) {
    int is_open = rare(3);
    DWORD made = is_open ? below(7) : 0;
    /* 法線から座標を作る段は、法線のある頂点だけに使う (無ければ Windows の答えは毎回違う)。 */
    const VERTEX *form = !is_open ? &placed[1 + below(4)] : made == 1 || made == 3 ? &open[4] : &open[1 + below(4)];
    plain();
    if (is_open) {
        matrices();
    }
    still(0, 3);
    stage(0, 24, rare(4) ? 2 : rare(6) ? 0x102 : 0);
    if (made < 4) {
        stage(0, 11, made << 16);
    }
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % TEXTURES]);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 4, 2);
    stage(0, 5, 2);
    end_stage(1);
    return shape(form, !is_open && rare(5), rare(2));
}

static DWORD share(DWORD i) {
    static const DWORD operations[] = {13, 15, 13, 15, 18, 19, 20, 21, 4, 26};
    plain();
    still(0, 3);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % TEXTURES]);
    stage(0, 1, operations[below(COUNT(operations))]);
    stage(0, 2, argument());
    stage(0, 3, argument());
    stage(0, 26, argument());
    stage(0, 4, operations[below(4)]);
    stage(0, 5, argument());
    stage(0, 6, argument());
    end_stage(1);
    return shape(&placed[1 + below(4)], rare(4), 1);
}

static DWORD combined(DWORD i) {
    static const VERTEX forms[] = {{0x144, 7}, {0x1C4, 8}, {0x2C4, 10}, {0x244, 9}, {0x44, 5}};
    const VERTEX *form = &forms[below(COUNT(forms))];
    DWORD used = 1 + below(i % 4 == 0 ? 1 : 3);
    DWORD k;
    plain();
    for (k = 0; k < used; k++) {
        combine(k, 1, 26);
        combine(k, 4, 27);
        still(k, 1);
        call2(DEVICE8_SET_TEXTURE, k, rare(4) || form->fvf < 0x100 ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    end_stage(used);
    render(29, rare(3));
    return even(form);
}

static DWORD mixed(DWORD i) {
    const VERTEX *form = &placed[2];
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, i % 3 == 0 ? 4 : 0);
    stage(0, 4, 2);
    stage(0, 5, i % 5 == 0 ? 4 : 0);
    end_stage(1);
    render(27, 1);
    render(19, 1 + below(13));
    render(20, 1 + below(11));
    render(171, rare(2) ? 1 : 1 + below(5));
    render(29, rare(4));
    render(9, 1 + below(2));
    if (rare(4)) {
        render(15, 1);
        render(24, 100 + below(56));
        render(25, 1 + below(8));
    }
    return shape(form, rare(5), rare(2));
}

static DWORD foggy(DWORD i) {
    int is_open = i % 3 == 0;
    const VERTEX *form = is_open ? &open[2] : &placed[2];
    plain();
    matrices();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    end_stage(1);
    render(28, !is_open);
    render(35, below(4));
    render(34, word());
    render(36, bits(real(0.5f)));
    render(37, bits(real(0.5f) + 0.75f));
    render(38, bits(real(1) + 1.25f));
    render(9, 1 + below(2));
    render(29, rare(2));
    return shape(form, rare(5) && !is_open, rare(2));
}

/* 切り詰めの表: 段 0 の色とアルファの演算の全ての組を、溢れた値がそのまま次の段の掛け算に見える形で描く。 */
static DWORD clamped(DWORD i) {
    static const DWORD operations[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 16, 24, 25, 26};
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % 3]);
    stage(0, 1, operations[i % 16]);
    stage(0, 4, operations[i * 5 / 16 % 16]);
    still(0, 1);
    stage(0, 2, argument() & 0x17);
    stage(0, 3, argument() & 0x17);
    stage(0, 26, argument() & 0x17);
    stage(0, 5, argument() & 0x17);
    stage(0, 6, argument() & 0x17);
    stage(0, 27, argument() & 0x17);
    stage(1, 1, 4);
    stage(1, 2, 1 | (rare(3) ? 0x20 : 0));
    stage(1, 3, 3);
    stage(1, 4, 4);
    stage(1, 5, 1);
    stage(1, 6, 3);
    still(1, 1);
    call2(DEVICE8_SET_TEXTURE, 1, 0);
    end_stage(2);
    return even(&placed[2]);
}

/* 直線の霧の始まりと終わりの順。 */
static DWORD reversed(DWORD i) {
    DWORD hr = foggy(3 * i + 1);
    static const float ends[][2] = {{0.5f, 0.5f}, {0.75f, 0.25f}, {0.25f, 0.75f}, {0, 0}, {1, 0}, {0.5f, 0.25f}};
    render(28, 1);
    render(35, 3);
    render(36, bits(ends[i % 6][0]));
    render(37, bits(ends[i % 6][1]));
    return hr | shape(&placed[2], 0, rare(2));
}

/* 頂点を分け合う番号の描画。 */
static DWORD shared(DWORD i) {
    static const VERTEX forms[] = {{0x44, 5}, {0x1C4, 8}, {0x142, 6}, {0x42, 4}};
    const VERTEX *form = &forms[below(4)];
    WORD order[12];
    static const DWORD kinds[] = {4, 4, 5, 6};
    static const DWORD most[] = {4, 4, 6, 6};
    DWORD kind = below(4);
    DWORD k;
    plain();
    matrices();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    end_stage(1);
    render(22, 1 + below(3));
    render(9, 1 + (i % 4 != 0));
    vertices(list, form, MOST, rare(2));
    for (k = 0; k < 12; k++) {
        do {
            order[k] = (WORD)below(MOST);
        } while ((k > 0 && order[k] == order[k - 1]) || (k > 1 && order[k] == order[k - 2]));
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kinds[kind], 0, MOST, most[kind], (DWORD)order, 101, (DWORD)list, 4 * form->words);
}

/* 前の段の溢れた値を、補数か、色の演算 12・15・17 から 21 の後で読む。 */
static DWORD spilled(DWORD i) {
    static const DWORD usual[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 16, 24, 25, 26};
    static const DWORD over[] = {6, 7, 8, 9, 10, 25};
    static const DWORD rest[] = {12, 15, 17, 18, 19, 20, 21};
    DWORD k = i * 319 / 119 / 2;
    DWORD wide = i & 1;
    DWORD first, second, read;
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % 3]);
    if (k < 96) {
        first = usual[k % 16];
        second = over[k / 16];
        read = 0x31;
    } else {
        k -= 96;
        first = rest[k % 7];
        second = usual[k / 7 % 16];
        read = wide ? 0x11 : 1;
    }
    stage(0, 1, first);
    stage(0, 4, second);
    still(0, 1);
    stage(0, 2, argument() & 0x17);
    stage(0, 3, argument() & 0x17);
    stage(0, 26, argument() & 0x17);
    stage(0, 5, argument() & 0x17);
    stage(0, 6, argument() & 0x17);
    stage(0, 27, argument() & 0x17);
    stage(1, 1, 4);
    stage(1, 2, read == 0x31 && wide ? 0x11 : read);
    stage(1, 3, 3);
    stage(1, 4, 4);
    stage(1, 5, read);
    stage(1, 6, 3);
    still(1, 1);
    call2(DEVICE8_SET_TEXTURE, 1, 0);
    end_stage(2);
    return even(&placed[2]);
}

/* 無い組を読む段。前の段の座標の作り方と、前の段がテクスチャを持つかを変える。 */
static DWORD strayed(DWORD i) {
    static const DWORD made[] = {0, 1, 0x20000, 0x20001, 0, 0x20000};
    static const VERTEX *forms[] = {&open[1], &open[2], &open[0]};
    const VERTEX *form = forms[i % 4 == 3 ? 2 : i & 1];
    DWORD last = 1 + below(2);
    DWORD k;
    plain();
    matrices();
    for (k = 0; k <= last; k++) {
        still(k, 3);
        stage(k, 11, k == last ? 1 : made[below(COUNT(made))]);
        stage(k, 24, k == last ? 0 : rare(2) ? 2 : 0);
        call2(DEVICE8_SET_TEXTURE, k, k == last || rare(2) ? (DWORD)textures[below(TEXTURES)] : 0);
        stage(k, 1, 2);
        stage(k, 2, k == last ? 2 : 0);
        stage(k, 4, 2);
        stage(k, 5, k == last ? 2 : 0);
    }
    end_stage(last + 1);
    return shape(form, 0, rare(2));
}

/* 反射の色の無い頂点の反射の色を、アルファも使う演算の一つ目の引数で読む。 */
static DWORD bared(DWORD i) {
    static const VERTEX forms[] = {{0x144, 7}, {0x104, 6}, {0x44, 5}, {0x244, 9}};
    static const DWORD reads[] = {4, 4, 4, 0x24, 0x14, 0x34};
    const VERTEX *form = &forms[below(4)];
    DWORD at = below(3);
    DWORD k;
    plain();
    for (k = 0; k <= at; k++) {
        combine(k, 1, 26);
        combine(k, 4, 27);
        still(k, 1);
        call2(DEVICE8_SET_TEXTURE, k, rare(2) || form->fvf < 0x100 ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    stage(at, 1, 18 + i % 4);
    stage(at, 2, reads[below(6)]);
    if (rare(3)) {
        stage(at, 3, 3);
    }
    end_stage(at + 1);
    render(29, rare(3));
    return even(form);
}

typedef DWORD (*FAMILY)(DWORD);

void entry(void) {
    static const FAMILY families[] = {fetch, share, combined, mixed, foggy, clamped, reversed, shared, spilled, strayed, bared};
    static const DWORD counts[] = {144, 40, 120, 64, 24, 64, 12, 80, 120, 120, 80};
    static const DWORD unsettled[] = {0x10020, 0x9001a};
    static const DWORD whole[6] = {0, 0, SIDE, SIDE, 0, ONE};
    DWORD f, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8rules");
    make_textures();
    for (f = 0; f < COUNT(families); f++) {
        for (i = 0; i < counts[f]; i++) {
            DWORD hr = aim(f == 3 ? target_formats[below(COUNT(target_formats))] : 21, NULL);
            call1(DEVICE8_SET_VIEWPORT, (DWORD)whole);
            hr |= clear(1, word(), ONE, 0);
            call0(DEVICE8_BEGIN_SCENE);
            hr |= families[f](i);
            call0(DEVICE8_END_SCENE);
            if (is_settled(unsettled, COUNT(unsettled), f << 16 | i)) {
                picture("draw", f << 16 | i, hr);
            }
            SLOT(CALL0, target, SURFACE8_RELEASE)(target);
        }
    }
    put("d3d8rules: end\r\n");
    ExitProcess(42);
}
