/*
 * Direct3D 9 の StretchRect の大きさを変える写し (d3d9): 点と線形の取り方で、写した先の画素が元のどこから来るか。形式の違う面の間の
 * 写しも測る。
 */
#include "d3d9target.h"

static void *surface(DWORD w, DWORD h, DWORD format) {
    void *made = NULL;
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, w, h, format, 0, 0, 0, (DWORD)&made, 0);
    if (hr != 0) {
        line("surface.failed", hr);
        ExitProcess(5);
    }
    return made;
}

/* 描く先と同じ大きさの X8R8G8B8 の面 `from` に `ways` の画素を置く。0 は場所の番号、1 は乱数。 */
static void paint(void *from, void *staging, DWORD ways) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    SLOT(CALL3, staging, SURFACE9_LOCK_RECT)(staging, (DWORD)locked, 0, 0);
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = ways == 0 ? (x << 16 | y << 8 | 0x5Au) : noise(x + 300, y);
        }
    }
    SLOT(CALL0, staging, SURFACE9_UNLOCK_RECT)(staging);
    line("paint", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)staging, 0, (DWORD)from, 0));
}

static DWORD stretch(void *from, const RECT *source, void *to, const RECT *place, DWORD filter) {
    return SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)from, (DWORD)source, (DWORD)to, (DWORD)place, filter);
}

/* 写した先の矩形の、上の行と左の列と、全体の要約。 */
static void look(const RECT *place) {
    DWORD pitch, x, y;
    DWORD row[64];
    DWORD hash = 0x811C9DC5u;
    BYTE *bits = read_target(&pitch);
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            hash = (hash ^ (word_at(bits, pitch, x, y) & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    for (x = 0; x < (DWORD)(place->right - place->left); x++) {
        row[x] = word_at(bits, pitch, (DWORD)place->left + x, (DWORD)place->top) & 0xFFFFFFu;
    }
    d3d_words(" row", hash, row, (DWORD)(place->right - place->left));
    for (y = 0; y < (DWORD)(place->bottom - place->top); y++) {
        row[y] = word_at(bits, pitch, (DWORD)place->left, (DWORD)place->top + y) & 0xFFFFFFu;
    }
    d3d_words(" column", 0, row, (DWORD)(place->bottom - place->top));
    close_target();
}

void entry(void) {
    static const RECT plans[][2] = {
        {{0, 0, 64, 48}, {0, 0, 32, 24}}, {{0, 0, 64, 48}, {0, 0, 21, 16}}, {{0, 0, 64, 48}, {3, 5, 50, 40}}, {{0, 0, 16, 12}, {0, 0, 64, 48}},
        {{0, 0, 7, 5}, {0, 0, 16, 12}},   {{4, 3, 11, 8}, {5, 6, 21, 18}},  {{4, 3, 20, 15}, {10, 9, 17, 14}},  {{0, 0, 1, 1}, {0, 0, 8, 8}},
        {{9, 9, 40, 40}, {1, 1, 2, 2}},   {{2, 2, 5, 5}, {0, 0, 64, 3}},    {{10, 10, 50, 40}, {10, 10, 51, 41}}, {{10, 10, 50, 40}, {10, 10, 49, 39}},
        {{0, 0, 5, 40}, {20, 0, 40, 40}}, {{0, 0, 64, 1}, {0, 0, 37, 1}},   {{0, 0, 1, 48}, {0, 0, 1, 31}},
    };
    static const RECT square = {0, 0, 8, 8};
    static const RECT half = {0, 0, 4, 4};
    static const DWORD formats[] = {D3DFMT_X8R8G8B8, D3DFMT_A8R8G8B8};
    void *from;
    void *staging = NULL;
    DWORD ways, filter, i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9stretch: start\r\n");
    open_device(64, 48);
    SetLastError(1234);
    from = surface(64, 48, D3DFMT_X8R8G8B8);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 64, 48, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&staging, 0);
    for (ways = 0; ways < 2; ways++) {
        paint(from, staging, ways);
        for (filter = 1; filter < 3; filter++) {
            for (i = 0; i < sizeof(plans) / sizeof(plans[0]); i++) {
                clear_target(0xFF102030u);
                put("stretch.");
                put_hex(ways);
                put(".");
                put_hex(filter);
                put(".");
                put_hex(i);
                line("", stretch(from, &plans[i][0], target, &plans[i][1], filter));
                look(&plans[i][1]);
            }
        }
    }
    /* 形式の組: 写した画素を同じ形式の SYSTEMMEM の面で読む (4 バイト目も)。 */
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 2; k++) {
            void *one = surface(8, 8, formats[i]);
            void *other = surface(8, 8, formats[k]);
            void *read = NULL;
            DWORD locked[2] = {0, 0};
            DWORD words[2];
            SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, formats[k], SYSTEMMEM, (DWORD)&read, 0);
            put("format.");
            put_hex(i);
            put(".");
            put_hex(k);
            line("", SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)one, 0, 0x40302010u));
            for (ways = 0; ways < 2; ways++) {
                line(" stretch", stretch(one, ways == 0 ? &square : &half, other, &square, ways));
                line(" read", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)other, (DWORD)read));
                SLOT(CALL3, read, SURFACE9_LOCK_RECT)(read, (DWORD)locked, 0, 0x10);
                words[0] = *(const DWORD *)locked[1];
                words[1] = word_at((const BYTE *)locked[1], locked[0], 7, 7);
                SLOT(CALL0, read, SURFACE9_UNLOCK_RECT)(read);
                d3d_words(" words", 0, words, 2);
            }
            d3d_release(" release", one);
            d3d_release(" release", other);
            d3d_release(" release", read);
        }
    }
    d3d_release("from.release", from);
    d3d_release("staging.release", staging);
    close_device();
    put("d3d9stretch: end\r\n");
    ExitProcess(42);
}
