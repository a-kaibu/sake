/*
 * Direct3D 7 のソフトウェアの装置のテクスチャ: 面の形式・カラーキー・段の演算と引数・補間・端の扱い・段のある面。
 * 光の残り (鏡面の強さの表の端と、灯した頂点の透明さ) も測る。
 */
#include "d3d7soft.h"
#include "texels.h"

int _fltused = 0;

#define SIDE 16

/* 斜めに並んだ二つの三角形。四隅で色・透明さ・遠近が違う。 */
static struct corner quad[4] = {
    {0.0f, 0.0f, 0.5f, 1.0f, 0xffffffffu, 0xff0c0804u, 0.0f, 0.0f},
    {16.0f, 0.0f, 0.5f, 0.5f, 0x80ff8040u, 0xff0c0804u, 1.5f, 0.0f},
    {0.0f, 16.0f, 0.5f, 0.25f, 0x4080c0ffu, 0xff0c0804u, -0.5f, 2.0f},
    {16.0f, 16.0f, 0.5f, 1.0f, 0x00404040u, 0xff0c0804u, 1.5f, 2.0f},
};
/* 遠近の無い、白い 8 四方。 */
static struct corner plain[4] = {
    {0.0f, 0.0f, 0.5f, 1.0f, 0xffffffffu, 0xff000000u, 0.0f, 0.0f},
    {8.0f, 0.0f, 0.5f, 1.0f, 0x90ffffffu, 0xff000000u, 1.0f, 0.0f},
    {0.0f, 8.0f, 0.5f, 1.0f, 0x40ffffffu, 0xff000000u, 0.0f, 1.0f},
    {8.0f, 8.0f, 0.5f, 1.0f, 0x00ffffffu, 0xff000000u, 1.0f, 1.0f},
};
/* 色の違う 8 四方。 */
static struct corner tinted[4] = {
    {0.0f, 0.0f, 0.5f, 1.0f, 0xffffffffu, 0xff0c0804u, 0.0f, 0.0f},
    {8.0f, 0.0f, 0.5f, 1.0f, 0x80ff8040u, 0xff0c0804u, 1.0f, 0.0f},
    {0.0f, 8.0f, 0.5f, 1.0f, 0x4080c0ffu, 0xff0c0804u, 0.0f, 1.0f},
    {8.0f, 8.0f, 0.5f, 1.0f, 0x00404040u, 0xff0c0804u, 1.0f, 1.0f},
};

static HRESULT stage(DWORD index, DWORD value) {
    return ((STAGE)SLOT(soft_device, 37))(soft_device, 0, index, value);
}

static void shown(const char *name, DWORD value, const struct corner *corners) {
    HRESULT hr = soft_draw(5, corners, 4);
    put(name);
    word("value", value);
    if (hr != 0) {
        word("draw", (DWORD)hr);
    }
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

/* 描かれる色が、画素の透明さそのものになるようにする。 */
static void clear_seen(DWORD on) {
    set(27, on);
    set(19, on != 0 ? 5 : 2);
    set(20, 1);
    stage(1, on != 0 ? 3 : 4);
}

static void sweep(const char *name, DWORD index, DWORD from, DWORD to, DWORD back, const struct corner *corners) {
    DWORD value;
    for (value = from; value <= to; value++) {
        HRESULT hr = stage(index, value);
        if (hr != 0) {
            word("stage", (DWORD)hr);
        }
        shown(name, value, corners);
    }
    stage(index, back);
}

static void formats(void) {
    DWORD form;
    for (form = 0; form < 7; form++) {
        put(TEXTURES[form].name);
        open_image(0, form);
        word("use", (DWORD)((CALL3)SLOT(soft_device, 35))(soft_device, 0, image));
        put("\r\n");
        shown("modulate", form, quad);
        stage(1, 2);
        shown("texel", form, quad);
        stage(16, 2);
        shown("linear", form, quad);
        key_image(form, 5);
        set(41, 1);
        shown("keyed", form, plain);
        stage(16, 1);
        shown("keyed", form, plain);
        set(41, 0);
        clear_seen(1);
        shown("clear", form, plain);
        stage(16, 2);
        shown("clear", form, plain);
        set(41, 1);
        shown("clear", form, plain);
        set(41, 0);
        stage(16, 1);
        clear_seen(0);
        ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
        close_image();
    }
}

static void arguments(const char *name, DWORD index, const struct corner *corners) {
    static const DWORD ARGUMENTS[] = {0, 1, 2, 3, 4, 0x10, 0x12, 0x13, 0x20, 0x22, 0x23, 0x30, 0x32};
    DWORD i;
    for (i = 0; i < sizeof ARGUMENTS / sizeof ARGUMENTS[0]; i++) {
        HRESULT hr = stage(index, ARGUMENTS[i]);
        if (hr != 0) {
            word("stage", (DWORD)hr);
        }
        shown(name, ARGUMENTS[i], corners);
    }
}

static void operations(void) {
    put("operations");
    open_image(0, 1);
    put("\r\n");
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, image);
    set(60, 0x60a0c040u);
    sweep("colorop", 1, 1, 16, 4, tinted);
    stage(1, 2);
    arguments("colorarg1", 2, tinted);
    stage(2, 2);
    stage(1, 3);
    arguments("colorarg2", 3, tinted);
    stage(3, 1);
    clear_seen(1);
    sweep("alphaop", 4, 1, 16, 2, plain);
    arguments("alphaarg1", 5, plain);
    stage(5, 2);
    stage(4, 3);
    arguments("alphaarg2", 6, plain);
    stage(6, 1);
    stage(4, 2);
    clear_seen(0);
    /* 鏡面の色を足す。 */
    set(29, 1);
    shown("glossy", 1, tinted);
    set(29, 0);
    stage(1, 2);
    sweep("large", 16, 1, 5, 1, plain);
    sweep("small", 17, 1, 3, 1, plain);
    sweep("level", 18, 1, 3, 1, plain);
    stage(15, 0xff123abcu);
    sweep("address", 12, 1, 4, 1, quad);
    stage(16, 2);
    sweep("address", 12, 1, 4, 1, quad);
    stage(16, 1);
    sweep("across", 13, 1, 4, 1, quad);
    sweep("down", 14, 1, 4, 1, quad);
    for (DWORD i = 0; i < 4; i++) {
        set(128, i);
        shown("wrap", i, quad);
    }
    set(128, 0);
    set(4, 0);
    shown("flat", 0, quad);
    set(4, 1);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    stage(1, 4);
    close_image();
}

/* 8・4・2・1 の四段の面を、違う大きさで描く。 */
static void levels(void) {
    static const DWORD NEXT[4] = {TEXTURE | MIPMAP, 0, 0, 0};
    static const float TIMES[5] = {0.5f, 1.0f, 1.5f, 2.0f, 5.0f};
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT | HAS_LEVELS, 8, 8, 4, {TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0, 0}, {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}};
    void *chain[4];
    DWORD i;
    DWORD small;
    DWORD level;
    word("levels", (DWORD)make(0, &wanted, &chain[0]));
    put("\r\n");
    for (i = 0; i < 4; i++) {
        paint(chain[i], 0, 8u >> i, i * 3);
        if (i < 3) {
            ((CALL3)SLOT(chain[i], 12))(chain[i], NEXT, (void *)&chain[i + 1]);
        }
    }
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, chain[0]);
    stage(1, 2);
    for (i = 0; i < 5; i++) {
        plain[1].u = plain[3].u = TIMES[i];
        plain[2].v = plain[3].v = TIMES[i];
        for (small = 1; small <= 2; small++) {
            stage(17, small);
            for (level = 1; level <= 3; level++) {
                stage(18, level);
                shown(small == 1 ? "point" : "linear", i << 4 | level, plain);
            }
        }
    }
    plain[1].u = plain[3].u = plain[2].v = plain[3].v = 1.0f;
    stage(17, 1);
    stage(18, 1);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    for (i = 4; i-- > 0;) {
        word("end", release(chain[i]));
    }
    put("\r\n");
}

struct bare {
    float at[3];
    float normal[3];
    DWORD diffuse;
    DWORD specular;
};

static DWORD bits_of(float value) {
    return *(DWORD *)(void *)&value;
}

static void lit(const struct bare *vertex) {
    static const float CLIPPED[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    const BYTE *pixels;
    ((HRESULT(WINAPI *)(void *, DWORD, const float *))SLOT(soft_device, 11))(soft_device, 3, CLIPPED);
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
    ((DRAW)SLOT(soft_device, 25))(soft_device, 1, 0xd2, vertex, 1, 0);
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    pixels = open_pixels(soft_target);
    put(" ");
    put_hex(load(pixels + SIDE / 2 * got[4] + SIDE / 2 * 4, 4));
    close_pixels(soft_target);
}

static void lights(void) {
    static const float POWERS[4] = {0.5f, 1.75f, 2.0f, 20.0f};
    DWORD lamp[26];
    DWORD given[17];
    struct bare bare = {{0.0f, 0.0f, 0.5f}, {0.0f, 0.0f, 0.0f}, 0xc0ffffffu, 0x40ffffffu};
    DWORD i;
    DWORD k;
    for (i = 0; i < 26; i++) {
        lamp[i] = 0;
    }
    lamp[0] = 3;
    lamp[1] = lamp[2] = lamp[3] = lamp[5] = lamp[6] = lamp[7] = lamp[18] = bits_of(1.0f);
    lamp[19] = bits_of(100.0f);
    ((HRESULT(WINAPI *)(void *, DWORD, const void *))SLOT(soft_device, 18))(soft_device, 0, lamp);
    ((SET)SLOT(soft_device, 44))(soft_device, 0, 1);
    for (i = 0; i < 17; i++) {
        given[i] = 0;
    }
    given[1] = given[8] = bits_of(1.0f);
    set(145, 0);
    set(146, 0);
    set(29, 1);
    for (k = 0; k < 4; k++) {
        put("power");
        given[16] = bits_of(POWERS[k]);
        ((CALL2)SLOT(soft_device, 16))(soft_device, given);
        for (i = 1000; i <= 1024; i++) {
            bare.normal[2] = -(float)(LONG)i / 1024.0f;
            lit(&bare);
        }
        put("\r\n");
    }
    /* 透明さの源。材料・拡散・鏡面で違う値にする。 */
    set(29, 0);
    set(27, 1);
    set(19, 5);
    set(20, 1);
    for (i = 0; i < 16; i++) {
        given[i] = bits_of(1.0f);
    }
    given[3] = bits_of(0.25f);
    given[7] = bits_of(0.125f);
    given[11] = bits_of(0.625f);
    given[15] = bits_of(0.0625f);
    ((CALL2)SLOT(soft_device, 16))(soft_device, given);
    bare.normal[2] = -1.0f;
    for (k = 0; k < 2; k++) {
        set(141, k);
        put("source");
        for (i = 0; i < 3; i++) {
            set(145, i);
            lit(&bare);
        }
        put("\r\n");
    }
    set(27, 0);
}

/* 装置の能力に無いことが多い演算。 */
static void others(void) {
    put("others");
    open_image(0, 1);
    put("\r\n");
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, image);
    set(137, 0);
    set(27, 0);
    sweep("colorop", 1, 17, 24, 4, tinted);
    clear_seen(1);
    sweep("alphaop", 4, 17, 24, 2, plain);
    clear_seen(0);
    ((CALL3)SLOT(soft_device, 35))(soft_device, 0, NULL);
    close_image();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7text: start\r\n");
    soft_begin();
    soft_open(SIDE, 0);
    formats();
    operations();
    levels();
    lights();
    others();
    soft_close();
    soft_end();
    put("d3d7text: exit\r\n");
    ExitProcess(42);
}
