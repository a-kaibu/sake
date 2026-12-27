/* 段の答えを TEMP に置く設定 (D3DTSS_RESULTARG) を測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1。 */
#define COLORED 0x1C4u

/* 演算 (D3DTEXTUREOP)。 */
#define OFF 1u
#define PICK 2u
#define TIMES 4u
#define PLUS 7u
#define MINUS 10u
#define BY_DIFFUSE 12u
#define BY_CURRENT 16u
#define DOT 24u
#define MAD 25u
#define LERPED 26u

/* 引数 (D3DTA)。 */
#define D 0u
#define C 1u
#define F 3u
#define S 4u
#define T 5u
#define INVERTED 0x10u
#define SPREAD 0x20u

/* 書く先。 */
#define CUR 1u
#define TMP 5u

#define DIFFUSE_COLOR 0x4080A0C0u
#define FACTOR_COLOR 0x20304010u

static DWORD diffuse = DIFFUSE_COLOR;
static void *texture;
static DWORD specular = 0;

/* 段 `at`: 色の演算と引数、アルファの演算と引数、書く先。 */
static void set(DWORD at, DWORD color, DWORD a1, DWORD a2, DWORD alpha, DWORD b1, DWORD b2, DWORD to) {
    stage(at, 1, color);
    stage(at, 2, a1);
    stage(at, 3, a2);
    stage(at, 4, alpha);
    stage(at, 5, b1);
    stage(at, 6, b2);
    stage(at, 28, to);
}

/* 段 `at` の色もアルファも `from` を写して `to` に置く。 */
static void copy(DWORD at, DWORD from, DWORD to) {
    set(at, PICK, from, from, PICK, from, from, to);
}

/* 色がテクセルごとに違う 8x8 のテクスチャを段 0 に据える。 */
static void textured(void) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    line("create", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, 0, 21, 1, (DWORD)&texture));
    SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, 0, (DWORD)locked, 0, 0);
    for (y = 0; y < 8; y++) {
        DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
        for (x = 0; x < 8; x++) {
            row[x] = word();
        }
    }
    SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture);
    stage(0, 16, 2);
    stage(0, 17, 2);
}

/* 段 `stages` 個で四角を描き、隅と中の画素を書く。終えたら段を戻す。 */
static void shown(DWORD number, DWORD stages) {
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 8];
    DWORD locked[2] = {0, 0};
    DWORD got[3];
    DWORD i, hr;
    for (i = 0; i < 4; i++) {
        list[8 * i] = bits((i & 1) ? high : low);
        list[8 * i + 1] = bits((i & 2) ? high : low);
        list[8 * i + 2] = bits(0.5f);
        list[8 * i + 3] = bits(1.0f);
        list[8 * i + 4] = diffuse;
        list[8 * i + 5] = specular;
        list[8 * i + 6] = bits((i & 1) ? 0.83f : 0.07f);
        list[8 * i + 7] = bits((i & 2) ? 0.71f : 0.11f);
    }
    stage(stages, 1, OFF);
    clear(1, 0x11223344u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    hr = draw_up(5, 2, list, 8);
    call0(DEVICE8_END_SCENE);
    if (SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10) != 0) {
        line("unread", number);
        return;
    }
    got[0] = number;
    got[1] = *(const DWORD *)locked[1];
    got[2] = *(const DWORD *)(locked[1] + 11 * locked[0] + 4 * 13);
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words("scene", hr, got, 3);
    if (number >= 100) {
        picture("whole", number, hr);
    }
    for (i = 0; i < 8; i++) {
        set(i, i == 0 ? TIMES : OFF, 2, C, i == 0 ? PICK : OFF, 2, C, CUR);
    }
}

void entry(void) {
    DWORD caps[53];
    DWORD number = 0;
    DWORD passes = 0;
    DWORD op;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeTemp");
    render(7, 0);
    render(22, 1);
    line("aim", aim(21, NULL));
    call1(DEVICE8_SET_VERTEX_SHADER, COLORED);
    render(137, 0);
    render(60, FACTOR_COLOR);
    d3d_fill(caps, 53, 0);
    call1(DEVICE8_GET_DEVICE_CAPS, (DWORD)caps);
    line("misc", caps[7] & 0x400u);

    /* 0: 書かずに読む。 */
    copy(0, T, CUR);
    shown(number++, 1);
    /* 1: TEMP に書いても CURRENT はそのまま。 */
    copy(0, F, TMP);
    copy(1, C, CUR);
    shown(number++, 2);
    /* 2: 次の段が TEMP を読む。 */
    copy(0, F, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    /* 3: 一つだけの段が TEMP に書く。 */
    copy(0, F, TMP);
    shown(number++, 1);
    /* 4: 最後の段が TEMP に書く。 */
    copy(0, F, CUR);
    copy(1, D, TMP);
    shown(number++, 2);
    /* 5: TEMP の引数の印。 */
    copy(0, F, TMP);
    set(1, TIMES, D, T | INVERTED, PICK, T | INVERTED, C, CUR);
    shown(number++, 2);
    copy(0, F, TMP);
    set(1, TIMES, D, T | SPREAD, PICK, T, C, CUR);
    shown(number++, 2);
    /* 7: 書いていない TEMP のアルファは、アルファの演算が DISABLE の段でどうなるか。 */
    set(0, PICK, F, F, OFF, F, F, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    set(0, PICK, D, D, OFF, D, D, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    /* 9: CURRENT を変えた後。 */
    copy(0, F, CUR);
    set(1, PICK, D, D, OFF, D, D, TMP);
    copy(2, T, CUR);
    shown(number++, 3);
    /* 10: TEMP に書いた後で、アルファの演算が DISABLE の段。 */
    copy(0, F, TMP);
    set(1, PICK, D, D, OFF, D, D, TMP);
    copy(2, T, CUR);
    shown(number++, 3);
    /* 11: TEMP に書く段の後の CURRENT のアルファ。 */
    set(0, PICK, F, F, OFF, F, F, TMP);
    copy(1, C, CUR);
    shown(number++, 2);
    set(0, PICK, D, D, OFF, D, D, TMP);
    copy(1, C, CUR);
    shown(number++, 2);
    /* 13: 初めの段が TEMP だけを読み、アルファの演算が DISABLE。 */
    set(0, PICK, T, T, OFF, T, T, CUR);
    shown(number++, 1);
    set(0, PICK, F, F, OFF, F, F, CUR);
    shown(number++, 1);
    /* 15: 内積。 */
    set(0, DOT, D, F | INVERTED, PICK, F, F, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    set(0, DOT, D, F | INVERTED, PICK, F, F, TMP);
    copy(1, C, CUR);
    shown(number++, 2);
    /* 17: あふれた答えを置いてから引く。 */
    set(0, PLUS, D, D, PLUS, D, D, TMP);
    set(1, MINUS, T, F, MINUS, T, F, CUR);
    shown(number++, 2);
    set(0, MINUS, F, D, MINUS, F, D, TMP);
    set(1, PLUS, T, F, PLUS, T, F, CUR);
    shown(number++, 2);
    /* 19: 反射の色を足す頂点。 */
    specular = 0x00101010u;
    render(29, 1);
    set(0, PLUS, D, D, PLUS, D, D, TMP);
    set(1, MINUS, T, F, MINUS, T, F, CUR);
    shown(number++, 2);
    set(0, PLUS, D, D, PLUS, D, D, CUR);
    set(1, MINUS, C, F, MINUS, C, F, CUR);
    shown(number++, 2);
    set(0, PICK, F, F, PICK, F, F, TMP);
    shown(number++, 1);
    render(29, 0);
    specular = 0;
    /* 22: 零番目の引数が TEMP。 */
    for (op = MAD; op <= LERPED; op++) {
        copy(0, F, TMP);
        set(1, op, D, C, op, D, C, CUR);
        stage(1, 26, T);
        stage(1, 27, T);
        shown(number++, 2);
        stage(1, 26, C);
        stage(1, 27, C);
    }
    /* 24: 割合を CURRENT と頂点の色から取る混ぜ。 */
    copy(0, F, CUR);
    set(1, BY_CURRENT, D, F, BY_DIFFUSE, D, F, TMP);
    copy(2, T, CUR);
    shown(number++, 3);
    /* 25: 画素は前の画素や前の描画の TEMP を引き継ぐか。 */
    copy(0, T, CUR);
    copy(1, D, TMP);
    shown(number++, 2);
    copy(0, T, CUR);
    shown(number++, 1);
    /* 27: D3DTA_TEMP を書く先が CURRENT の後の段で二度読む。 */
    copy(0, F, TMP);
    set(1, PLUS, T, D, PICK, T, D, TMP);
    set(2, PLUS, T, T, PLUS, T, T, CUR);
    shown(number++, 3);
    /* 100 から: 線形に標本したテクスチャの、和の端数の扱い。 */
    textured();
    number = 100;
    /* 100: CURRENT へ写すだけ。101: TEMP を通して写す。 */
    copy(0, 2, CUR);
    shown(number++, 1);
    copy(0, 2, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    /* 102: CURRENT へ掛ける。103: TEMP に掛けて置き、写す。 */
    set(0, TIMES, 2, D, TIMES, 2, D, CUR);
    shown(number++, 1);
    set(0, TIMES, 2, D, TIMES, 2, D, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    /* 104: 写した後で、誰も読まない TEMP に掛ける。 */
    copy(0, 2, CUR);
    set(1, TIMES, C, D, TIMES, C, D, TMP);
    copy(2, C, CUR);
    shown(number++, 3);
    /* 105: TEMP に写し、掛けて読む。 */
    copy(0, 2, TMP);
    set(1, TIMES, T, D, TIMES, T, D, CUR);
    shown(number++, 2);
    /* 106: TEMP を通した後で、掛けた値を捨てる。 */
    set(0, TIMES, 2, D, TIMES, 2, D, TMP);
    copy(1, 2, CUR);
    shown(number++, 2);
    /* 107: アルファの演算が DISABLE の段で TEMP に置く。 */
    set(0, PICK, 2, 2, OFF, 2, 2, TMP);
    copy(1, T, CUR);
    shown(number++, 2);
    /* 108: 同じく CURRENT に置く。 */
    set(0, PICK, 2, 2, OFF, 2, 2, CUR);
    shown(number++, 1);
    /* ValidateDevice の答え。 */
    copy(0, F, TMP);
    line("valid", SLOT(CALL1, dev, DEVICE8_VALIDATE_DEVICE)(dev, (DWORD)&passes));
    line("passes", passes);
    ExitProcess(42);
}
