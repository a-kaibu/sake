/*
 * Direct3D 8 の描画の関数のシナリオ (d3d8)。DrawPrimitive・DrawIndexedPrimitive とそれぞれの UP の答え (描いている間か、種類と数、
 * 頂点の形・流れ・番号のバッファの有無)、UP の後に外れる流れと番号のバッファ、番号の足し数、面の一枚の描き方、曲面、ProcessVertices、
 * 走査線、表の写し、マウスの印を呼ぶ。画素の一つずつの規則は kikizake の d3d8draw が測る。
 *
 * バッファの外を読ませる数は渡さない。
 */
#include "out.h"
#include "d3d8.h"

/* clang が浮動小数点を使う翻訳単位に付ける印。 */
int _fltused = 0;

#define UNTOUCHED 0xCCCCCCCCu
#define ONE 0x3F800000u
#define SIDE 16u
#define FVF 0x44u
#define FVF_OPEN 0x42u
#define INDEX16 101u
#define INDEX32 102u

typedef struct {
    float x, y, z, rhw;
    DWORD color;
} CORNER;

typedef struct {
    float x, y, z;
    DWORD color;
} OPEN;

static void *d3d;
static void *dev;
static HWND window;
static void *target;

static DWORD call0(DWORD slot) {
    return SLOT(CALL0, dev, slot)(dev);
}

static DWORD call1(DWORD slot, DWORD a) {
    return SLOT(CALL1, dev, slot)(dev, a);
}

static DWORD call2(DWORD slot, DWORD a, DWORD b) {
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

static DWORD call4(DWORD slot, DWORD a, DWORD b, DWORD c, DWORD d) {
    return SLOT(CALL4, dev, slot)(dev, a, b, c, d);
}

static DWORD call5(DWORD slot, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e) {
    return SLOT(CALL5, dev, slot)(dev, a, b, c, d, e);
}

static DWORD draw_up(DWORD kind, DWORD count, const void *vertices, DWORD stride) {
    return call4(DEVICE8_DRAW_PRIMITIVE_UP, kind, count, (DWORD)vertices, stride);
}

static DWORD draw_indexed_up(DWORD kind, DWORD least, DWORD vertices, DWORD count, const void *indices, DWORD format, const void *from, DWORD stride) {
    return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kind, least, vertices, count, (DWORD)indices, format, (DWORD)from, stride);
}

static void clear(void) {
    SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, 1, 0, ONE, 0);
}

/* 描く先の、行ごとの 0 でない画素のビットと、中身の FNV-1a。 */
static void picture(const char *name) {
    DWORD locked[2] = {0, 0};
    DWORD rows[SIDE + 1];
    DWORD hash = 0x811C9DC5u;
    DWORD x, y;
    DWORD hr = SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    if (hr != 0) {
        line("unread", hr);
        return;
    }
    for (y = 0; y < SIDE; y++) {
        rows[y] = 0;
        for (x = 0; x < SIDE; x++) {
            DWORD value = *(const DWORD *)(locked[1] + y * locked[0] + 4 * x);
            hash = (hash ^ value) * 0x01000193u;
            if ((value & 0xFFFFFFu) != 0) {
                rows[y] |= 1u << x;
            }
        }
    }
    rows[SIDE] = hash;
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words(name, 0, rows, SIDE + 1);
}

static CORNER corner(float x, float y, DWORD color) {
    CORNER made;
    made.x = x;
    made.y = y;
    made.z = 0;
    made.rhw = 1;
    made.color = color;
    return made;
}

/* 3 画素の三角形を横に並べた 12 個の頂点 (三つずつ一枚)。 */
static void four(CORNER *list) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        float x = (float)(4 * i);
        list[3 * i] = corner(x, 1, 0xFF0000FFu);
        list[3 * i + 1] = corner(x + 4, 1, 0xFF00FF00u);
        list[3 * i + 2] = corner(x, 5, 0xFFFF0000u);
    }
}

/* 描いている間の外と中、種類と数ごとの答え。 */
static void returns(void) {
    static const DWORD kinds[] = {0, 1, 2, 3, 4, 5, 6};
    static const DWORD counts[] = {0, 1, 2, 4};
    CORNER list[12];
    static const WORD order[12] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11};
    DWORD i, j, got[4];
    four(list);
    line("shader", call1(DEVICE8_SET_VERTEX_SHADER, FVF));
    clear();
    line("outside.up", draw_up(4, 1, list, sizeof(CORNER)));
    picture("outside.up");
    line("outside.indexed.up", draw_indexed_up(4, 3, 3, 1, order + 3, INDEX16, list, sizeof(CORNER)));
    picture("outside.indexed.up");
    call0(DEVICE8_BEGIN_SCENE);
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        for (j = 0; j < 4; j++) {
            got[j] = draw_up(kinds[i], counts[j], list, sizeof(CORNER));
        }
        d3d_words("kind.up", kinds[i], got, 4);
        for (j = 0; j < 4; j++) {
            got[j] = draw_indexed_up(kinds[i], 0, 12, counts[j], order, INDEX16, list, sizeof(CORNER));
        }
        d3d_words("kind.indexed.up", kinds[i], got, 4);
    }
    call0(DEVICE8_END_SCENE);
}

static void *buffer(DWORD slot, DWORD size, DWORD fourth, const void *from) {
    void *made = NULL;
    BYTE *bits = NULL;
    DWORD i;
    DWORD hr = call5(slot, size, 8, fourth, 0, (DWORD)&made);
    if (hr != 0) {
        line("buffer.failed", hr);
        ExitProcess(2);
    }
    SLOT(CALL4, made, VERTEXBUFFER8_LOCK)(made, 0, 0, (DWORD)&bits, 0);
    for (i = 0; i < size; i++) {
        bits[i] = ((const BYTE *)from)[i];
    }
    SLOT(CALL0, made, VERTEXBUFFER8_UNLOCK)(made);
    return made;
}

/* 据えた流れ 0 の幅と有無、番号のバッファの足し数と有無。 */
static void bound(const char *name) {
    void *object = NULL;
    DWORD got[4] = {0, UNTOUCHED, 0, UNTOUCHED};
    DWORD hr = call3(DEVICE8_GET_STREAM_SOURCE, 0, (DWORD)&object, (DWORD)&got[1]);
    got[0] = object != NULL;
    if (object != NULL) {
        SLOT(CALL0, object, VERTEXBUFFER8_RELEASE)(object);
        object = NULL;
    }
    call2(DEVICE8_GET_INDICES, (DWORD)&object, (DWORD)&got[3]);
    got[2] = object != NULL;
    if (object != NULL) {
        SLOT(CALL0, object, INDEXBUFFER8_RELEASE)(object);
    }
    d3d_words(name, hr, got, 4);
}

/* 頂点と番号のバッファから描き、UP の後の流れを見る。 */
static void buffers(void) {
    static const WORD order[12] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 11, 10, 9};
    static const DWORD wide[6] = {3, 4, 5, 6, 7, 8};
    CORNER list[12];
    void *vb;
    void *ib;
    void *ib32;
    four(list);
    vb = buffer(DEVICE8_CREATE_VERTEX_BUFFER, sizeof list, FVF, list);
    ib = buffer(DEVICE8_CREATE_INDEX_BUFFER, sizeof order, INDEX16, order);
    ib32 = buffer(DEVICE8_CREATE_INDEX_BUFFER, sizeof wide, INDEX32, wide);
    call0(DEVICE8_BEGIN_SCENE);
    line("stream", call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, sizeof(CORNER)));
    line("indices", call2(DEVICE8_SET_INDICES, (DWORD)ib, 0));
    clear();
    line("draw.count0", call3(DEVICE8_DRAW_PRIMITIVE, 4, 0, 0));
    line("draw.kind0", call3(DEVICE8_DRAW_PRIMITIVE, 0, 0, 1));
    picture("draw.none");
    line("draw.1", call3(DEVICE8_DRAW_PRIMITIVE, 4, 3, 1));
    picture("draw.start3");
    clear();
    line("draw.fan", call3(DEVICE8_DRAW_PRIMITIVE, 6, 0, 3));
    picture("draw.fan");
    clear();
    line("draw.strip", call3(DEVICE8_DRAW_PRIMITIVE, 5, 0, 4));
    picture("draw.strip");
    clear();
    line("draw.lines", call3(DEVICE8_DRAW_PRIMITIVE, 3, 0, 5));
    picture("draw.lines");
    clear();
    line("draw.points", call3(DEVICE8_DRAW_PRIMITIVE, 1, 0, 6));
    picture("draw.points");
    clear();
    line("indexed.count0", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 0, 3, 0, 0));
    line("indexed.vertices0", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 0, 0, 0, 1));
    picture("indexed.none");
    clear();
    line("indexed", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 6, 3, 6, 1));
    picture("indexed.6");
    clear();
    /* 裏向きの三枚目は CCW の既定で消える。 */
    line("indexed.back", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 9, 3, 9, 1));
    picture("indexed.back");
    clear();
    line("base", call2(DEVICE8_SET_INDICES, (DWORD)ib, 3));
    line("base.draw", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 0, 6, 0, 2));
    picture("base.3");
    bound("base.kept");
    clear();
    line("wide", call2(DEVICE8_SET_INDICES, (DWORD)ib32, 0));
    line("wide.draw", call5(DEVICE8_DRAW_INDEXED_PRIMITIVE, 4, 3, 6, 0, 2));
    picture("wide");
    bound("before.up");
    clear();
    line("up", draw_up(4, 2, list, sizeof(CORNER)));
    picture("up");
    bound("after.up");
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, sizeof(CORNER));
    call2(DEVICE8_SET_INDICES, (DWORD)ib, 2);
    line("up.count0", draw_up(4, 0, list, sizeof(CORNER)));
    bound("after.up.count0");
    line("up.refused", draw_up(0, 1, list, sizeof(CORNER)));
    bound("after.up.refused");
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, sizeof(CORNER));
    clear();
    line("indexed.up", draw_indexed_up(4, 3, 3, 1, order + 3, INDEX16, list, sizeof(CORNER)));
    picture("indexed.up");
    bound("after.indexed.up");
    clear();
    line("indexed.up.wide", draw_indexed_up(4, 3, 6, 2, wide, INDEX32, list, sizeof(CORNER)));
    picture("indexed.up.wide");
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)vb, 0);
    clear();
    line("stride0", call3(DEVICE8_DRAW_PRIMITIVE, 4, 0, 1));
    picture("stride0");
    call0(DEVICE8_END_SCENE);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, 0, 0);
    call2(DEVICE8_SET_INDICES, 0, 0);
    d3d_release("vb.release", vb);
    d3d_release("ib.release", ib);
    d3d_release("ib32.release", ib32);
}

/* 変換する頂点を、変換・ビューポート・陰の付け方で描く。 */
static void transformed(void) {
    static const DWORD half[16] = {0x3F000000u, 0, 0, 0, 0, 0x3F000000u, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE};
    static const DWORD shift[16] = {ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0x3E800000u, 0x3E800000u, 0, ONE};
    static const DWORD part[6] = {4, 4, 8, 8, 0, ONE};
    static const DWORD whole[6] = {0, 0, SIDE, SIDE, 0, ONE};
    static const OPEN list[4] = {{-1, 1, 0.5f, 0xFF102030u}, {1, 1, 0.5f, 0xFF405060u}, {-1, -1, 0.5f, 0xFF708090u}, {1, -1, 0.5f, 0xFFA0B0C0u}};
    DWORD mode;
    line("open.shader", call1(DEVICE8_SET_VERTEX_SHADER, FVF_OPEN));
    call0(DEVICE8_BEGIN_SCENE);
    call2(DEVICE8_SET_RENDER_STATE, 137, 0);
    clear();
    line("open", draw_up(5, 2, list, sizeof(OPEN)));
    picture("open");
    call2(DEVICE8_SET_TRANSFORM, 256, (DWORD)half);
    clear();
    draw_up(5, 2, list, sizeof(OPEN));
    picture("open.world");
    call2(DEVICE8_SET_TRANSFORM, 2, (DWORD)shift);
    clear();
    draw_up(5, 2, list, sizeof(OPEN));
    picture("open.view");
    call1(DEVICE8_SET_VIEWPORT, (DWORD)part);
    clear();
    draw_up(5, 2, list, sizeof(OPEN));
    call1(DEVICE8_SET_VIEWPORT, (DWORD)whole);
    picture("open.viewport");
    for (mode = 0; mode < 5; mode++) {
        call2(DEVICE8_SET_RENDER_STATE, 9, mode);
        clear();
        d3d_words("shade", draw_up(5, 2, list, sizeof(OPEN)), &mode, 1);
        picture("shade");
    }
    call2(DEVICE8_SET_RENDER_STATE, 9, 2);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_VERTEX_SHADER, FVF);
}

/* 描けない曲面と、走査線の位置 (帰線の間かと、番号の大きさと、書かない三つ目の語)。 */
static void rest(void) {
    static const DWORD segments[4] = {ONE, ONE, ONE, ONE};
    DWORD status[3] = {UNTOUCHED, UNTOUCHED, UNTOUCHED};
    DWORD hr;
    line("rect.outside", call3(DEVICE8_DRAW_RECT_PATCH, 0, (DWORD)segments, 0));
    line("tri.outside", call3(DEVICE8_DRAW_TRI_PATCH, 0, (DWORD)segments, 0));
    call0(DEVICE8_BEGIN_SCENE);
    line("rect", call3(DEVICE8_DRAW_RECT_PATCH, 0, (DWORD)segments, 0));
    line("tri", call3(DEVICE8_DRAW_TRI_PATCH, 0, (DWORD)segments, 0));
    line("rect.1", call3(DEVICE8_DRAW_RECT_PATCH, 1, 0, 0));
    line("tri.1", call3(DEVICE8_DRAW_TRI_PATCH, 1, 0, 0));
    call0(DEVICE8_END_SCENE);
    hr = call1(DEVICE8_GET_RASTER_STATUS, (DWORD)status);
    status[1] = status[1] < 0x10000u;
    status[0] = status[0] < 2;
    d3d_words("raster", hr, status, 3);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d8draw"};
    static const DWORD behaviors[2] = {0x20, 0x40};
    DWORD words[PRESENT8_WORDS];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d8draw", "d3d8draw", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    for (i = 0; i < 2; i++) {
        d3d_fill(words, PRESENT8_WORDS, 0);
        words[0] = 320;
        words[1] = 240;
        words[2] = D3DFMT_X8R8G8B8;
        words[3] = 1;
        words[5] = 1;
        words[6] = (DWORD)window;
        words[7] = 1;
        if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, behaviors[i], (DWORD)words, (DWORD)&dev) != 0) {
            ExitProcess(3);
        }
        line("behavior", behaviors[i]);
        line("target", SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, SIDE, SIDE, D3DFMT_A8R8G8B8, 0, 1, (DWORD)&target));
        line("target.set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, 0));
        returns();
        buffers();
        transformed();
        rest();
        d3d_release("target.release", target);
        d3d_release("dev.release", dev);
    }
    d3d_release("d3d.release", d3d);
    put("d3d8draw: end\r\n");
    ExitProcess(42);
}
