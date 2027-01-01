/*
 * MANAGED と DEFAULT の頂点バッファと番号のバッファで、Lock した範囲の外や Lock していない時の書き込みが、描画に出るかを測る
 * Direct3D 8 のゲスト。四つの点を描いて、その画素を書く。
 */
#include "d3d8dev.h"

#define RED 0xFFFF0000u
#define GREEN 0xFF00FF00u
#define BLUE 0xFF0000FFu
#define WHITE 0xFFFFFFFFu
/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE と、その一頂点の語の数。 */
#define FORM 0x44u
#define WORDS 5u
#define STRIDE 20u
#define DEFAULT_POOL 0u
#define MANAGED_POOL 1u
#define READONLY 0x10u

/* 8 個の頂点。前の 4 個は (1,1),(3,1),(1,3),(3,3) の点、後の 4 個は同じ点。 */
static void fill(DWORD *into, DWORD color, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        into[i * WORDS] = bits(i & 1 ? 3.0f : 1.0f);
        into[i * WORDS + 1] = bits(i & 2 ? 3.0f : 1.0f);
        into[i * WORDS + 2] = bits(0.5f);
        into[i * WORDS + 3] = ONE;
        into[i * WORDS + 4] = color;
    }
}

static DWORD *lock_vertices(void *buffer, DWORD offset, DWORD size, DWORD flags) {
    DWORD *at = NULL;
    DWORD hr = SLOT(CALL4, buffer, VERTEXBUFFER8_LOCK)(buffer, offset, size, (DWORD)&at, flags);
    if (hr != 0) {
        line("unlocked", hr);
        ExitProcess(4);
    }
    return at;
}

static void unlock_vertices(void *buffer) {
    SLOT(CALL0, buffer, VERTEXBUFFER8_UNLOCK)(buffer);
}

/* Lock した先頭が `offset` バイト目の所の、8 個全ての頂点の色を `color` にする。 */
static void recolor(DWORD *locked, DWORD offset, DWORD color) {
    DWORD *first = locked - offset / 4;
    DWORD i;
    for (i = 0; i < 8; i++) {
        first[i * WORDS + 4] = color;
    }
}

static void read_back(const char *name, DWORD hr) {
    DWORD locked[2] = {0, 0};
    DWORD seen[4];
    DWORD i;
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 4; i++) {
        seen[i] = ((const DWORD *)(locked[1] + (i & 2 ? 3 : 1) * locked[0]))[i & 1 ? 3 : 1];
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    d3d_words(name, hr, seen, 4);
}

/* `buffer` の初めの 4 個の点を描く。 */
static void show(const char *name, void *buffer) {
    DWORD hr = clear(1, 0, ONE, 0);
    hr |= call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)buffer, STRIDE);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= call3(DEVICE8_DRAW_PRIMITIVE, 1, 0, 4);
    call0(DEVICE8_END_SCENE);
    read_back(name, hr);
}

static void *vertices(DWORD pool) {
    void *made = NULL;
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, 8 * STRIDE, 0, FORM, pool, (DWORD)&made);
    return made;
}

/* 赤い 8 個の頂点を持つバッファ。`drawn` なら一度描く。 */
static void *red(DWORD pool, int drawn) {
    void *made = vertices(pool);
    DWORD *at = lock_vertices(made, 0, 0, 0);
    fill(at, RED, 8);
    unlock_vertices(made);
    if (drawn) {
        show(" first", made);
    }
    return made;
}

static void ranges(DWORD pool, int drawn) {
    static const DWORD spans[5][2] = {{0, STRIDE}, {STRIDE, STRIDE}, {2 * STRIDE, 0}, {STRIDE + 4, 4}, {4 * STRIDE, 4 * STRIDE}};
    DWORD i;
    for (i = 0; i < 5; i++) {
        void *buffer = red(pool, drawn);
        DWORD *at = lock_vertices(buffer, spans[i][0], spans[i][1], 0);
        line("span", spans[i][0] << 16 | spans[i][1]);
        recolor(at, spans[i][0], GREEN);
        unlock_vertices(buffer);
        show(" range", buffer);
        SLOT(CALL0, buffer, 2)(buffer);
    }
}

static void stale(DWORD pool) {
    void *buffer = red(pool, 1);
    DWORD *at = lock_vertices(buffer, 0, 0, READONLY);
    recolor(at, 0, GREEN);
    unlock_vertices(buffer);
    show(" readonly", buffer);
    recolor(at, 0, BLUE);
    show(" unlocked", buffer);
    at = lock_vertices(buffer, 0, STRIDE, 0);
    unlock_vertices(buffer);
    show(" first_only", buffer);
    line(" discard", call1(DEVICE8_RESOURCE_MANAGER_DISCARD_BYTES, 0));
    show(" discarded", buffer);
    at = lock_vertices(buffer, 0, 0, 0);
    recolor(at, 0, WHITE);
    show(" held", buffer);
    unlock_vertices(buffer);
    show(" released", buffer);
    /* 二つの離れた範囲。 */
    at = lock_vertices(buffer, 0, STRIDE, 0);
    recolor(at, 0, GREEN);
    unlock_vertices(buffer);
    at = lock_vertices(buffer, 3 * STRIDE, STRIDE, 0);
    unlock_vertices(buffer);
    show(" apart", buffer);
    SLOT(CALL0, buffer, 2)(buffer);
}

/* 番号のバッファの範囲の外の書き込み。8 個の頂点のうち後の 4 個は緑。 */
static void indices(DWORD pool) {
    void *buffer = red(pool, 0);
    void *made = NULL;
    WORD *at = NULL;
    DWORD i;
    DWORD hr;
    DWORD *four = lock_vertices(buffer, 0, 0, 0);
    for (i = 4; i < 8; i++) {
        four[i * WORDS + 4] = GREEN;
    }
    unlock_vertices(buffer);
    SLOT(CALL5, dev, DEVICE8_CREATE_INDEX_BUFFER)(dev, 16, 0, 101, pool, (DWORD)&made);
    SLOT(CALL4, made, INDEXBUFFER8_LOCK)(made, 0, 0, (DWORD)&at, 0);
    for (i = 0; i < 4; i++) {
        at[i] = (WORD)i;
    }
    SLOT(CALL0, made, INDEXBUFFER8_UNLOCK)(made);
    for (i = 0; i < 3; i++) {
        hr = clear(1, 0, ONE, 0);
        hr |= call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)buffer, STRIDE);
        hr |= call2(DEVICE8_SET_INDICES, (DWORD)made, 0);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= SLOT(CALL5, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE)(dev, 1, 0, 8, 0, 4);
        call0(DEVICE8_END_SCENE);
        read_back(" indexed", hr);
        SLOT(CALL4, made, INDEXBUFFER8_LOCK)(made, 0, 2, (DWORD)&at, i == 1 ? READONLY : 0);
        at[1] = (WORD)(i == 0 ? 5 : 6);
        at[2] = (WORD)(i == 0 ? 6 : 7);
        SLOT(CALL0, made, INDEXBUFFER8_UNLOCK)(made);
    }
    call2(DEVICE8_SET_INDICES, 0, 0);
}

void entry(void) {
    DWORD pool;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8mbuf");
    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    render(137, 0);
    render(22, 1);
    for (pool = DEFAULT_POOL; pool <= MANAGED_POOL; pool++) {
        line("pool", pool);
        ranges(pool, 1);
        ranges(pool, 0);
        stale(pool);
        indices(pool);
    }
    put("d3d8mbuf: end\r\n");
    ExitProcess(42);
}
