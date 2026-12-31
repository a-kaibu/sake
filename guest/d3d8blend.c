/*
 * 混ぜる重みが四つ以上の頂点の形 (XYZB4・XYZB5 と D3DFVF_LASTBETA_UBYTE4) の描画を測る Direct3D 8 のゲスト。頂点の形と
 * D3DRS_VERTEXBLEND と D3DRS_INDEXEDVERTEXBLENDENABLE を替えて、呼び出しの結果と画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 96u
/* 後ろの組: 番号の広い並びと D3DVBF_0WEIGHTS。 */
#define WIDE 96u
/* 位置、重み五つまで、色。 */
#define LONGEST 9u

static void matrices_at(DWORD number) {
    DWORD matrix[16];
    DWORD k;
    for (k = 0; k < 16; k++) {
        matrix[k] = bits((k % 5 == 0 ? 1.0f : 0.0f) + (k % 4 == 3 ? 0.0f : real(0.25f)));
    }
    call2(DEVICE8_SET_TRANSFORM, 256 + number, (DWORD)matrix);
}

static const DWORD numbered[] = {0, 1, 2, 3, 10, 100, 200, 255};

static void scene(DWORD number) {
    static const DWORD narrow[] = {0x004Cu, 0x004Eu, 0x104Cu, 0x104Eu, 0x1008u, 0x0048u};
    static const DWORD wide[] = {0x104Cu, 0x104Eu, 0x1008u, 0x1006u, 0x0048u, 0x0046u};
    int is_wide = number >= SCENES;
    const DWORD *forms = is_wide ? wide : narrow;
    DWORD form = forms[number % COUNT(narrow)];
    DWORD betas = ((form & 0xEu) - 4u) / 2u;
    DWORD words = 3 + betas + 1;
    DWORD blend = number / COUNT(narrow) % 4;
    DWORD indexed = number / (COUNT(narrow) * 4) % 2;
    DWORD list[6 * LONGEST];
    DWORD hr, i, k;
    if (is_wide) {
        static const DWORD blends[] = {1, 2, 3, 256};
        blend = blends[blend];
        indexed = number / (COUNT(narrow) * 4) % 4 != 3;
    }
    for (i = 0; i < 6; i++) {
        DWORD *at = list + i * words;
        at[0] = bits(real(1.0f));
        at[1] = bits(real(1.0f));
        at[2] = bits(real(0.25f) + 0.5f);
        for (k = 0; k < betas; k++) {
            at[3 + k] = bits(real(0.25f) + 0.25f);
        }
        if (form & 0x1000u) {
            /* 四つの番号は 0 から 3。 */
            at[3 + betas - 1] = below(4) | below(4) << 8 | below(4) << 16 | below(4) << 24;
            if (is_wide) {
                DWORD packed = 0;
                for (k = 0; k < 4; k++) {
                    /* 据えていない番号の行列も引く。 */
                    packed |= (rare(8) ? below(256) : numbered[below(COUNT(numbered))]) << (8 * k);
                }
                at[3 + betas - 1] = packed;
            }
        }
        at[3 + betas] = word() | 0xFF000000u;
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
    for (k = 0; k < (is_wide ? COUNT(numbered) : 4u); k++) {
        matrices_at(is_wide ? numbered[k] : k);
    }
    /* 番号の混ぜと、番号の語を重みとして読む混ぜは、実機と違う画素が残るので描かない (docs/measured/d3d8.md)。 */
    if (blend != 0 && (indexed || ((form & 0x1000u) != 0 && blend != 256 && blend >= betas))) {
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
        return;
    }
    render(151, blend);
    render(167, indexed);
    hr |= call1(DEVICE8_SET_VERTEX_SHADER, form);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, 2, list, words);
    call0(DEVICE8_END_SCENE);
    render(151, 0);
    render(167, 0);
    picture("blend", number, hr);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

/* ProcessVertices の行き先の語を書く。 */
static void processed(DWORD number) {
    static const DWORD forms[] = {0x104Cu, 0x004Eu, 0x1008u, 0x0048u};
    DWORD form = forms[number % COUNT(forms)];
    DWORD betas = ((form & 0xEu) - 4u) / 2u;
    DWORD words = 3 + betas + 1;
    DWORD blend = 1 + number / COUNT(forms) % 3;
    DWORD indexed = number / (COUNT(forms) * 3) % 2;
    void *source = 0;
    void *wanted = 0;
    DWORD *memory = 0;
    DWORD hr, i, k;
    DWORD got[4 * 5];
    hr = SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 4 * 4 * words, 0, form, 2, (DWORD)&source);
    hr |= SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 4 * 4 * 5, 0, 0x44, 2, (DWORD)&wanted);
    hr |= SLOT(CALL4, source, VERTEXBUFFER8_LOCK)(source, 0, 0, (DWORD)&memory, 0);
    for (i = 0; i < 4; i++) {
        DWORD *at = memory + i * words;
        at[0] = bits(real(1.0f));
        at[1] = bits(real(1.0f));
        at[2] = bits(real(0.25f) + 0.5f);
        for (k = 0; k < betas; k++) {
            at[3 + k] = bits(real(0.25f) + 0.25f);
        }
        at[3 + (blend < betas ? blend : betas - 1)] = below(4) | below(4) << 8 | below(4) << 16 | below(4) << 24;
        at[3 + betas] = word() | 0xFF000000u;
    }
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
    usual_states();
    render(137, 0);
    for (k = 0; k < 4; k++) {
        matrices_at(k);
    }
    /* 描画と同じく、止める混ぜは変換しない。 */
    if (indexed || ((form & 0x1000u) != 0 && blend >= betas)) {
        SLOT(CALL0, source, VERTEXBUFFER8_RELEASE)(source);
        SLOT(CALL0, wanted, VERTEXBUFFER8_RELEASE)(wanted);
        return;
    }
    render(151, blend);
    render(167, indexed);
    call1(DEVICE8_SET_VERTEX_SHADER, form);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * words);
    hr |= SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, 0, 0, 4, (DWORD)wanted, 0);
    render(151, 0);
    render(167, 0);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, 0, 0);
    memory = 0;
    SLOT(CALL4, wanted, VERTEXBUFFER8_LOCK)(wanted, 0, 0, (DWORD)&memory, 0);
    for (i = 0; i < 4 * 5; i++) {
        got[i] = memory[i];
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    d3d_words("made", hr, &number, 1);
    d3d_words(" out", number, got, 4 * 5);
    SLOT(CALL0, source, VERTEXBUFFER8_RELEASE)(source);
    SLOT(CALL0, wanted, VERTEXBUFFER8_RELEASE)(wanted);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8blend");
    for (i = 0; i < SCENES + WIDE; i++) {
        scene(i);
    }
    for (i = 0; i < 24; i++) {
        processed(i);
    }
    put("d3d8blend: end\r\n");
    ExitProcess(42);
}
