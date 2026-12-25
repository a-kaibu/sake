/*
 * Direct3D 8 の頂点の変換のシナリオ (d3d8)。ProcessVertices の答えと、行き先のバッファの行ごとの全ての語の FNV-1a を、元と行き先の頂点の形・変換・
 * 光・材質・霧・点の大きさ・書き写しの旗を変えて書く。
 */
#include "d3d8dev.h"

#define UNTOUCHED 0xCCCCCCCCu
#define ROWS 6u

static DWORD width(DWORD fvf) {
    static const DWORD places[8] = {0, 3, 4, 4, 5, 6, 7, 8};
    DWORD words = places[(fvf >> 1) & 7];
    DWORD i;
    words += ((fvf >> 4) & 1) * 3 + ((fvf >> 5) & 1) + ((fvf >> 6) & 1) + ((fvf >> 7) & 1);
    for (i = 0; i < ((fvf >> 8) & 15); i++) {
        static const DWORD counts[4] = {2, 3, 4, 1};
        words += counts[(fvf >> (16 + 2 * i)) & 3];
    }
    return words;
}

static void *buffer(DWORD fvf, DWORD size) {
    void *made = NULL;
    if (SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, size, 0, fvf, 2, (DWORD)&made) != 0) {
        put("no buffer\r\n");
        ExitProcess(2);
    }
    return made;
}

static DWORD *open_buffer(void *of) {
    DWORD *bits = NULL;
    SLOT(CALL4, of, VERTEXBUFFER8_LOCK)(of, 0, 0, (DWORD)&bits, 0);
    return bits;
}

/* 乱数の頂点。位置は画面の辺りの値、法線は長さが 1 の辺り、座標は -2 から 2。 */
static void fill(DWORD *to, DWORD fvf) {
    DWORD v, k;
    for (v = 0; v < ROWS; v++) {
        to[0] = bits(real(1.5f));
        to[1] = bits(real(1.5f));
        to[2] = bits(real(1) + 0.5f);
        to += 3;
        /* 同次の座標の逆数か、行列を混ぜる重み。 */
        for (k = width(fvf & 0xE); k > 3; k--) {
            *to++ = bits((real(1) + 1) / 2);
        }
        if ((fvf & 0x10) != 0) {
            for (k = 0; k < 3; k++) {
                *to++ = bits(real(1));
            }
        }
        if ((fvf & 0x20) != 0) {
            *to++ = bits(real(4) + 5);
        }
        if ((fvf & 0x40) != 0) {
            *to++ = word();
        }
        if ((fvf & 0x80) != 0) {
            *to++ = word();
        }
        for (k = width(fvf & 0xFFFFFF00u); k > 0; k--) {
            *to++ = bits(real(2));
        }
    }
}

/* 元 `from` の頂点を行き先 `into` の形に変換し、行き先の行ごとの FNV-1a を書く。 */
static void turn(const char *name, DWORD from, DWORD into, const DWORD *at, DWORD flags) {
    void *source = buffer(from, ROWS * 4 * width(from));
    void *wanted = buffer(into, ROWS * 4 * width(into));
    DWORD *bits_of = open_buffer(source);
    DWORD i, hr;
    fill(bits_of, from);
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
    bits_of = open_buffer(wanted);
    for (i = 0; i < ROWS * width(into); i++) {
        bits_of[i] = UNTOUCHED;
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    call1(DEVICE8_SET_VERTEX_SHADER, from);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * width(from));
    hr = SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, at[0], at[1], at[2], (DWORD)wanted, flags);
    d3d_words(name, hr, &from, 1);
    bits_of = open_buffer(wanted);
    for (i = 0; i < ROWS; i++) {
#ifdef SCENE_DUMP
        d3d_words(" to", into, bits_of + i * width(into), width(into));
#endif
        line(" row", digest(FNV_BASIS, bits_of + i * width(into), width(into)));
    }
    SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, 0, 0);
    SLOT(CALL0, source, VERTEXBUFFER8_RELEASE)(source);
    SLOT(CALL0, wanted, VERTEXBUFFER8_RELEASE)(wanted);
}

static void matrix(DWORD which, float scale, float push, float near) {
    DWORD m[16];
    DWORD i;
    for (i = 0; i < 16; i++) {
        m[i] = bits(real(0.25f) + (i % 5 == 0 ? scale : 0) + (i == 14 ? push : 0) + (i == 11 ? near : 0));
    }
    call2(DEVICE8_SET_TRANSFORM, which, (DWORD)m);
}

static void light(DWORD index, DWORD kind) {
    DWORD l[26];
    DWORD k;
    l[0] = kind;
    for (k = 1; k < 13; k++) {
        l[k] = bits((real(1) + 1) / 2);
    }
    l[13] = bits(real(2));
    l[14] = bits(real(2));
    l[15] = bits(-1 + real(1));
    l[16] = bits(real(1));
    l[17] = bits(real(1));
    l[18] = bits(1);
    l[19] = bits(8);
    l[20] = bits(1.5f);
    l[21] = bits(0.5f);
    l[22] = bits(0.25f);
    l[23] = bits(0.125f);
    l[24] = bits(0.6f);
    l[25] = bits(1.8f);
    call2(DEVICE8_SET_LIGHT, index, (DWORD)l);
    call2(DEVICE8_LIGHT_ENABLE, index, 1);
}

static void material(void) {
    DWORD m[17];
    DWORD k;
    for (k = 0; k < 16; k++) {
        m[k] = bits((real(1) + 1) / 2);
    }
    m[16] = bits(real(4) + 6);
    call1(DEVICE8_SET_MATERIAL, (DWORD)m);
}

static const DWORD all[3] = {0, 0, ROWS};

static void shapes(void) {
    static const DWORD from[] = {0x02, 0x42, 0x52, 0x142, 0x1C2, 0x152, 0x1F2, 0x242, 0x10142};
    static const DWORD into[] = {0x04, 0x44, 0xC4, 0x144, 0x1C4, 0x244, 0x20144, 0x1E4, 0x42, 0x142};
    DWORD i, k;
    for (i = 0; i < COUNT(from); i++) {
        for (k = 0; k < COUNT(into); k++) {
            turn("shape", from[i], into[k], all, 0);
            turn("shape.kept", from[i], into[k], all, 1);
        }
    }
}

static void starts(void) {
    static const DWORD at[][3] = {{1, 0, 3}, {0, 2, 3}, {2, 3, 2}, {0, 0, 0}, {5, 5, 1}};
    DWORD i;
    for (i = 0; i < COUNT(at); i++) {
        turn("start", 0x142, 0x144, at[i], 0);
        d3d_words("at", 0, at[i], 3);
    }
}

static void views(void) {
    DWORD i;
    for (i = 0; i < 8; i++) {
        DWORD v[6];
        v[0] = below(8);
        v[1] = below(8);
        v[2] = 1 + below(16);
        v[3] = 1 + below(16);
        v[4] = bits((real(0.5f) + 0.5f) / 2);
        v[5] = bits(1 - (real(0.25f) + 0.25f) / 2);
        call1(DEVICE8_SET_VIEWPORT, (DWORD)v);
        matrix(256, 1, 0, 0);
        matrix(2, 1, 0.5f, 0);
        matrix(3, 1, 0.5f, 0.75f);
        render(136, i & 1);
        turn("view", 0x142, 0x144, all, 0);
    }
    render(136, 1);
}

static void lights(void) {
    DWORD i;
    render(137, 1);
    render(139, 0x00203040u);
    for (i = 0; i < 24; i++) {
        DWORD k;
        material();
        for (k = 0; k < 3; k++) {
            call2(DEVICE8_LIGHT_ENABLE, k, 0);
        }
        light(0, 1 + i % 3);
        if (i % 4 == 3) {
            light(1, 1 + below(3));
        }
        render(29, i >> 1 & 1);
        render(142, i >> 2 & 1);
        render(143, i >> 3 & 1);
        render(141, i % 5 != 0);
        render(145, below(3));
        render(146, below(3));
        render(147, below(3));
        render(148, below(3));
        turn("light", 0x1D2, 0x1C4, all, 0);
    }
    render(137, 0);
    render(29, 0);
}

static void fogs(void) {
    DWORD i;
    render(28, 1);
    render(36, bits(0.25f));
    render(37, bits(1.5f));
    render(38, bits(0.75f));
    for (i = 0; i < 8; i++) {
        render(140, i & 3);
        render(48, i >> 2);
        turn("fog", 0x1C2, 0x1C4, all, 0);
    }
    render(28, 0);
    render(140, 0);
}

/* 行き先の組が元の組より小さいか。Windows は断らず、行き先の頂点の後ろまで書く。 */
static int is_short(DWORD from, DWORD into) {
    static const DWORD counts[4] = {2, 3, 4, 1};
    DWORD i;
    for (i = 0; i < 2; i++) {
        if (counts[(into >> (16 + 2 * i)) & 3] < counts[(from >> (16 + 2 * i)) & 3]) {
            return 1;
        }
    }
    return 0;
}

/* 座標の組の大きさ: 一つ目の組が 1 から 4 語の元と行き先の対と、二つの組の対。 */
static void sets(void) {
    static const DWORD forms[] = {0x30142, 0x142, 0x10142, 0x20142, 0x242, 0x40242, 0x10242, 0xC0242, 0x342};
    DWORD i, k;
    for (i = 0; i < COUNT(forms); i++) {
        for (k = 0; k < COUNT(forms); k++) {
            if (!is_short(forms[i], forms[k])) {
                turn("set", forms[i], forms[k] + 2, all, 0);
            }
        }
    }
}

/* 画面の遠くまで外れた頂点と、w が 0 以下の頂点。 */
static void beyond(void) {
    DWORD i;
    for (i = 0; i < 24; i++) {
        matrix(256, i % 4 < 2 ? 1.0f : 40.0f, 0, 0);
        matrix(2, i % 3 == 0 ? 1.0f : 20.0f, 0.5f, 0);
        matrix(3, 1, 0.5f, i % 2 == 0 ? 0.75f : -0.75f);
        render(136, i % 8 != 7);
        turn("beyond", 0x42, 0x44, all, 0);
    }
    render(136, 1);
}

static void refusals(void) {
    turn("placed", 0x44, 0x44, all, 0);
    turn("flags", 0x42, 0x44, all, 2);
}

/* 元の組より小さい行き先の組。書く先がバッファから出ないよう、頂点の半分だけを変換する。 */
static void overruns(void) {
    static const DWORD forms[] = {0x30142, 0x142, 0x10142, 0x20142, 0x242, 0x40242, 0x10242, 0xC0242};
    static const DWORD half[3] = {0, 0, ROWS / 2};
    DWORD i, k;
    for (i = 0; i < COUNT(forms); i++) {
        for (k = 0; k < COUNT(forms); k++) {
            if (is_short(forms[i], forms[k])) {
                turn("overrun", forms[i], forms[k] + 2, half, 0);
            }
        }
    }
}

/* 段の座標の変換と作り方。 */
static void generators(void) {
    static const DWORD indices[] = {0, 1, 0x10000, 0x20000, 0x30000};
    static const DWORD flags[] = {0, 2, 0x103};
    DWORD i, k;
    matrix(16, 1, 0.5f, 0.25f);
    for (i = 0; i < COUNT(indices); i++) {
        for (k = 0; k < COUNT(flags); k++) {
            stage(0, 11, indices[i]);
            stage(0, 24, flags[k]);
            turn("generator", 0x252, 0x244, all, 0);
            turn("generator.bare", 0x52, 0x144, all, 0);
        }
    }
    stage(0, 11, 0);
    stage(0, 24, 0);
}

/* 段ごとの座標の作り方と変換の乱数の組。行き先が小さくても書く先がバッファから出ないよう、頂点の半分だけを変換する。 */
static void coordinates(void) {
    static const DWORD sizes[] = {0, 1, 2, 3, 3, 0, 1};
    static const DWORD flags[] = {0, 0, 1, 2, 2, 3, 4, 0x102, 0x103, 0x104};
    static const DWORD half[3] = {0, 0, ROWS / 2};
    DWORD i, k;
    for (k = 0; k < 4; k++) {
        matrix(16 + k, 1, 0.5f, 0.25f);
    }
    for (i = 0; i < 400; i++) {
        DWORD many = 1 + below(3);
        DWORD from = 0x52 | below(4) << 8;
        DWORD into = 0x44 | (1 + below(4)) << 8;
        DWORD kinds[12];
        for (k = 0; k < 4; k++) {
            from |= sizes[below(COUNT(sizes))] << (16 + 2 * k);
            into |= (i % 4 == 0 ? 2 : sizes[below(COUNT(sizes))]) << (16 + 2 * k);
        }
        for (k = 0; k < 4; k++) {
            kinds[3 * k] = k < many ? 4 : 1;
            kinds[3 * k + 1] = below(3) == 0 ? below(4) << 16 | below(4) : (i & 1) != 0 ? k : below(4);
            kinds[3 * k + 2] = flags[below(COUNT(flags))];
            stage(k, 1, kinds[3 * k]);
            stage(k, 11, kinds[3 * k + 1]);
            stage(k, 24, kinds[3 * k + 2]);
        }
        turn("coordinates", from, into, half, 0);
    }
    for (k = 0; k < 4; k++) {
        stage(k, 1, k == 0 ? 4 : 1);
        stage(k, 11, k);
        stage(k, 24, 0);
    }
}

/* 一つの頂点だけを、どの大きさの組も受ける行き先へ変換する。書いた語が次の頂点の所まで続けて見える。 */
static void streams(void) {
    static const DWORD sizes[] = {0, 0, 1, 2, 3};
    static const DWORD counts[4] = {2, 3, 4, 1};
    static const DWORD first[3] = {0, 0, 1};
    DWORD i, k;
    for (i = 0; i < 900; i++) {
        DWORD many = 1 + below(4);
        DWORD sets = below(4);
        DWORD from = 0x52 | sets << 8;
        DWORD into = 0xFFFF0044u | 4 << 8;
        DWORD kinds[12];
        DWORD got[2];
        DWORD hr;
        void *source;
        void *wanted;
        DWORD *bits_of;
        for (k = 0; k < sets; k++) {
            from |= sizes[below(COUNT(sizes))] << (16 + 2 * k);
        }
        for (k = 0; k < 4; k++) {
            DWORD set = below(3) == 0 ? below(4) : (i % 3 != 0 ? k : 0);
            DWORD size = set < sets && below(3) != 0 ? counts[from >> (16 + 2 * set) & 3] : 1 + below(4);
            kinds[3 * k] = k < many ? 4 : 1;
            kinds[3 * k + 1] = set | (i % 2 == 0 && below(3) == 0 ? (1 + below(3)) << 16 : 0);
            kinds[3 * k + 2] = below(2) == 0 ? 0 : size | (below(3) == 0 ? 0x100 : 0);
            stage(k, 1, kinds[3 * k]);
            stage(k, 11, kinds[3 * k + 1]);
            stage(k, 24, kinds[3 * k + 2]);
        }
        source = buffer(from, ROWS * 4 * width(from));
        wanted = buffer(into, ROWS * 4 * width(into));
        bits_of = open_buffer(source);
        fill(bits_of, from);
        SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
        bits_of = open_buffer(wanted);
        for (k = 0; k < ROWS * width(into); k++) {
            bits_of[k] = UNTOUCHED;
        }
        SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
        call1(DEVICE8_SET_VERTEX_SHADER, from);
        call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * width(from));
        hr = SLOT(CALL5, dev, DEVICE8_PROCESS_VERTICES)(dev, first[0], first[1], first[2], (DWORD)wanted, 0);
        bits_of = open_buffer(wanted);
        got[0] = from;
        got[1] = digest(FNV_BASIS, bits_of, 28);
        d3d_words("stream", hr, got, 2);
        SLOT(CALL0, wanted, VERTEXBUFFER8_UNLOCK)(wanted);
        call3(DEVICE8_SET_STREAM_SOURCE, 0, 0, 0);
        SLOT(CALL0, source, VERTEXBUFFER8_RELEASE)(source);
        SLOT(CALL0, wanted, VERTEXBUFFER8_RELEASE)(wanted);
    }
    for (k = 0; k < 4; k++) {
        stage(k, 1, k == 0 ? 4 : 1);
        stage(k, 11, k);
        stage(k, 24, 0);
    }
}

/* 割合が 0 でも 1 でもない霧を、反射の色を持つ形と持たない形へ書く。 */
static void hazes(void) {
    static const DWORD forms[] = {0x42, 0xC2, 0x142, 0x44, 0xC4, 0x1C4, 0x52};
    static const DWORD into[] = {0x04, 0x44, 0xC4, 0x144, 0x1C4};
    DWORD i, k, m;
    matrix(256, 1, 0, 0);
    matrix(2, 1, 0.5f, 0);
    matrix(3, 1, 0.5f, 0.75f);
    render(28, 1);
    render(36, bits(-0.5f));
    render(37, bits(2.5f));
    for (m = 0; m < 6; m++) {
        render(140, m & 1 ? 3 : 0);
        render(137, m >> 1 != 0);
        render(29, m >> 2);
        for (i = 0; i < COUNT(forms); i++) {
            for (k = 0; k < COUNT(into); k++) {
                static const DWORD half[3] = {0, 0, ROWS / 2};
                turn("haze", forms[i], into[k], half, 0);
            }
        }
    }
    render(28, 0);
    render(29, 0);
    render(137, 0);
    render(140, 0);
}

/* 切り取りの面の境の辺り。 */
static void planes(void) {
    DWORD i, k;
    for (i = 0; i < 12; i++) {
        for (k = 0; k < 2; k++) {
            DWORD plane[4];
            plane[0] = bits(real(1));
            plane[1] = bits(real(1));
            plane[2] = bits(real(1));
            plane[3] = bits(real(0.5f));
            call2(DEVICE8_SET_CLIP_PLANE, k, (DWORD)plane);
        }
        render(152, i % 4);
        render(136, i < 10);
        turn("plane", i % 3 == 0 ? 0x44 : 0x42, 0x44, all, i & 1);
    }
    render(152, 0);
    render(136, 1);
}

/* 行列の混ぜ。重みの足りない頂点も変換する。 */
static void blends(void) {
    static const DWORD from[] = {0x146, 0x148, 0x14A, 0x142, 0x1D6, 0x1D8};
    DWORD i, k;
    matrix(257, 1, 0.25f, 0);
    matrix(258, 1, 0, 0);
    matrix(259, 1, -0.25f, 0);
    for (i = 0; i < 4; i++) {
        render(151, i);
        for (k = 0; k < COUNT(from); k++) {
            render(137, from[k] >> 4 & 1);
            turn("blend", from[k], 0x1C4, all, 0);
        }
    }
    render(137, 0);
    render(151, 0);
}

/* 切り取りの面、法線や色の無い頂点の光と霧。反射の色を持たない行き先の霧は、頂点の後ろへも書くので半分だけを変換する。 */
static void leftovers(void) {
    static const DWORD half[3] = {0, 0, ROWS / 2};
    static const DWORD forms[] = {0x02, 0x42, 0x82, 0x12, 0x52, 0x92, 0x44, 0xC4};
    static const DWORD facet[4] = {0x3F800000u, 0x3F000000u, 0, 0x3E000000u};
    DWORD i, k;
    call2(DEVICE8_SET_CLIP_PLANE, 0, (DWORD)facet);
    render(152, 1);
    turn("plane", 0x42, 0x44, all, 0);
    render(152, 0);
    for (k = 0; k < 4; k++) {
        render(137, k & 1);
        render(28, k >> 1);
        render(140, 3);
        render(145, 1);
        render(146, 2);
        render(147, 2);
        render(148, 0);
        for (i = 0; i < COUNT(forms); i++) {
            turn("bare", forms[i], 0xC4, all, 0);
            turn("bare.dark", forms[i], 0x44, half, 0);
        }
    }
    render(137, 0);
    render(28, 0);
    render(140, 0);
}

void entry(void) {
    static const DWORD whole[6] = {0, 0, SIDE, SIDE, 0, ONE};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8process");
    aim(21, NULL);
    call1(DEVICE8_SET_VIEWPORT, (DWORD)whole);
    render(137, 0);
    shapes();
    starts();
    lights();
    fogs();
    views();
    refusals();
    sets();
    beyond();
    overruns();
    generators();
    blends();
    leftovers();
    coordinates();
    hazes();
    planes();
    streams();
    put("d3d8process: end\r\n");
    ExitProcess(42);
}
