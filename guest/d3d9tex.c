/*
 * Direct3D 9 の面の DC とテクスチャの更新の規則 (d3d9)。体験版 47d8 の手順: SYSTEMMEM の X8R8G8B8 のテクスチャの段の面から
 * GetDC で DC を取り FillRect して返し、Lock で書いて AddDirtyRect と UpdateTexture で DEFAULT のテクスチャへ写す。
 *
 * 写った中身は DEFAULT のテクスチャを点の標本で等倍に描いて読む。ハンドルの値は書かず、有るかだけを書く。
 */
#include "d3d9target.h"

#define SIZE 64u

/* テクスチャを等倍に描いた面を Lock したもの。読み終えたら close_target。 */
static BYTE *read_texture(void *texture, DWORD *pitch) {
    static const float place[4] = {-0.5f, -0.5f, SIZE - 0.5f, SIZE - 0.5f};
    static const float whole[4] = {0, 0, 1, 1};
    clear_target(0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    draw_quad(place, whole, 0xFFFFFFFFu);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    return read_target(pitch);
}

/* テクスチャの左上の SIZE 四方の 8 画素。 */
static void show(const char *name, void *texture) {
    static const DWORD at[8][2] = {{0, 0}, {4, 4}, {5, 5}, {9, 9}, {10, 10}, {20, 20}, {30, 40}, {63, 63}};
    DWORD i, pitch;
    DWORD got[8];
    const BYTE *bits = read_texture(texture, &pitch);
    for (i = 0; i < 8; i++) {
        got[i] = word_at(bits, pitch, at[i][0], at[i][1]) & 0xFFFFFFu;
    }
    close_target();
    d3d_words(name, 0, got, 8);
}

static DWORD update(void *from, void *to) {
    return SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to);
}

static void fill(void *texture, DWORD value, DWORD flags) {
    DWORD pitch, x, y;
    BYTE *bits = lock_level(texture, flags, &pitch);
    for (y = 0; y < SIZE; y++) {
        for (x = 0; x < SIZE; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = value;
        }
    }
    unlock_level(texture);
}

static DWORD dirty(void *texture, int left, int top, int right, int bottom) {
    RECT rect = {left, top, right, bottom};
    return SLOT(CALL1, texture, TEXTURE9_ADD_DIRTY_RECT)(texture, (DWORD)&rect);
}

/* 面の GetDC の答え。 */
static void ask_dc(const char *name, void *surface) {
    HDC dc = (HDC)0xCCCCCCCCu;
    DWORD hr;
    SetLastError(1234);
    hr = SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc);
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(dc == NULL ? 0u : (dc == (HDC)0xCCCCCCCCu ? 2u : 1u));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (hr == 0) {
        line(" release", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc));
    }
}

static void texture_dc(const char *name, DWORD usage, DWORD format, DWORD pool) {
    void *texture = texture_of(16, 16, usage, format, pool);
    void *surface = NULL;
    SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&surface);
    ask_dc(name, surface);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
}

static void surface_dc(void) {
    static const RECT part = {2, 3, 10, 12};
    static const RECT all = {0, 0, 100, 100};
    void *texture = texture_of(SIZE, SIZE, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *other = texture_of(SIZE, SIZE, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *surface = NULL;
    HDC dc = NULL;
    HDC again = (HDC)0xCCCCCCCCu;
    HBRUSH brush = CreateSolidBrush(0x00332211u);
    DWORD locked[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD pitch;
    DWORD got[6];
    BYTE *bits;
    fill(texture, 0xAB445566u, 0);
    line("level", SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&surface));
    SetLastError(1234);
    line("dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    line("dc.some", dc != NULL);
    line("dc.error", GetLastError());
    line("dc.pixel", GetPixel(dc, 5, 5));
    line("dc.outside", GetPixel(dc, 64, 5));
    line("dc.again", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&again));
    line("dc.again.out", again == dc ? 1u : (again == (HDC)0xCCCCCCCCu ? 2u : 0u));
    line("dc.lock", SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0));
    line("dc.texlock", SLOT(CALL4, texture, TEXTURE9_LOCK_RECT)(texture, 0, (DWORD)locked, 0, 0));
    line("dc.unlock", SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface));
    line("surface.refs", count_of(surface));
    line("texture.refs", count_of(texture));
    line("fill", (DWORD)FillRect(dc, &part, brush));
    line("set", SetPixel(dc, 20, 20, 0x00010203u));
    SetLastError(1234);
    line("release.other", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, 0x12345u));
    line("release.null", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, 0));
    line("release", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc));
    line("release.error", GetLastError());
    line("release.again", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc));
    bits = lock_level(texture, 0x10, &pitch);
    got[0] = word_at(bits, pitch, 0, 0);
    got[1] = word_at(bits, pitch, 2, 3);
    got[2] = word_at(bits, pitch, 9, 11);
    got[3] = word_at(bits, pitch, 10, 11);
    got[4] = word_at(bits, pitch, 9, 12);
    got[5] = word_at(bits, pitch, 20, 20);
    d3d_words("written", 0, got, 6);
    line("locked.dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    unlock_level(texture);
    /* 体験版と同じ全体の塗り。 */
    line("dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    line("fill", (DWORD)FillRect(dc, &all, (HBRUSH)GetStockObject(4)));
    line("release", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc));
    bits = lock_level(texture, 0x10, &pitch);
    got[0] = word_at(bits, pitch, 0, 0);
    got[1] = word_at(bits, pitch, 63, 63);
    d3d_words("black", 0, got, 2);
    unlock_level(texture);
    d3d_release("surface.release", surface);
    d3d_release("texture.release", texture);
    d3d_release("other.release", other);
    DeleteObject(brush);
    ask_dc("back.dc", target);
    ask_dc("memory.dc", memory);
    texture_dc("system.a8r8g8b8", 0, D3DFMT_A8R8G8B8, SYSTEMMEM);
    texture_dc("managed.x8r8g8b8", 0, D3DFMT_X8R8G8B8, MANAGED);
    texture_dc("default.x8r8g8b8", 0, D3DFMT_X8R8G8B8, DEFAULT);
    texture_dc("dynamic.x8r8g8b8", 0x200, D3DFMT_X8R8G8B8, DEFAULT);
}

static void updates(void) {
    void *from = texture_of(SIZE, SIZE, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
    void *to = texture_of(SIZE, SIZE, 0, D3DFMT_X8R8G8B8, DEFAULT);
    void *managed = texture_of(SIZE, SIZE, 0, D3DFMT_X8R8G8B8, MANAGED);
    void *dynamic = texture_of(SIZE, SIZE, 0x200, D3DFMT_X8R8G8B8, DEFAULT);
    void *surface = NULL;
    DWORD pitch;
    HDC dc = NULL;
    show("fresh", to);
    fill(from, 0xFF111111u, 0);
    line("update", update(from, to));
    show("update.show", to);
    fill(from, 0xFF222222u, 0x8000);
    line("update.clean", update(from, to));
    show("update.clean.show", to);
    line("dirty", dirty(from, 5, 5, 10, 10));
    line("update.dirty", update(from, to));
    show("update.dirty.show", to);
    fill(from, 0xFF333333u, 0x8000);
    line("dirty.one", dirty(from, 0, 0, 5, 5));
    line("dirty.two", dirty(from, 20, 20, 31, 41));
    line("update.two", update(from, to));
    show("update.two.show", to);
    fill(from, 0xFF444444u, 0x8000);
    line("dirty.null", SLOT(CALL1, from, TEXTURE9_ADD_DIRTY_RECT)(from, 0));
    line("update.null", update(from, to));
    show("update.null.show", to);
    fill(from, 0xFF555555u, 0x8000);
    line("dirty.past", dirty(from, 0, 0, 65, 64));
    line("dirty.negative", dirty(from, -1, 0, 5, 5));
    line("dirty.empty", dirty(from, 10, 10, 10, 20));
    line("dirty.reversed", dirty(from, 20, 20, 10, 10));
    line("update.bad", update(from, to));
    show("update.bad.show", to);
    /* 離れた矩形を汚し、写った画素のうち汚した所と間の所を数える。 */
    {
        static const DWORD counts[8] = {3, 4, 5, 6, 7, 8, 9, 64};
        DWORD k;
        for (k = 0; k < 8; k++) {
            DWORD i, got[3];
            DWORD fresh = 0x565600u + counts[k];
            BYTE *bits;
            got[0] = 0;
            got[1] = 0;
            got[2] = 0;
            fill(from, 0xFF000000u | fresh, 0x8000);
            for (i = 0; i < counts[k]; i++) {
                int x = (int)(i % 8 * 8), y = (int)(i / 8 * 8);
                got[0] |= dirty(from, x, y, x + 2, y + 2);
            }
            got[0] |= update(from, to);
            bits = read_texture(to, &pitch);
            for (i = 0; i < SIZE * SIZE; i++) {
                DWORD x = i % SIZE, y = i / SIZE;
                BOOL marked = x % 8 < 2 && y % 8 < 2 && y / 8 * 8 + x / 8 < counts[k];
                BOOL copied = (word_at(bits, pitch, x, y) & 0xFFFFFFu) == fresh;
                got[1] += marked && copied;
                got[2] += !marked && copied;
            }
            close_target();
            d3d_words("dirty.many", counts[k], got, 3);
        }
    }
    /* 同じ矩形、含まれる矩形、重なる矩形を繰り返して足したとき。 */
    {
        DWORD k;
        for (k = 0; k < 4; k++) {
            DWORD i, copied = 0;
            DWORD fresh = 0x575700u + k;
            BYTE *bits;
            fill(from, 0xFF000000u | fresh, 0x8000);
            for (i = 0; i < 20; i++) {
                int at = (int)i;
                if (k == 0) {
                    dirty(from, 3, 3, 5, 5);
                } else if (k == 1) {
                    dirty(from, 20 - at, 20 - at, 21 + at, 21 + at);
                } else if (k == 2) {
                    dirty(from, at, 0, at + 2, 2);
                } else {
                    dirty(from, at, at, at + 2, at + 2);
                }
            }
            update(from, to);
            bits = read_texture(to, &pitch);
            for (i = 0; i < SIZE * SIZE; i++) {
                copied += (word_at(bits, pitch, i % SIZE, i / SIZE) & 0xFFFFFFu) == fresh;
            }
            close_target();
            d3d_words("dirty.again", k, &copied, 1);
        }
    }
    /* Lock の矩形は、その矩形だけを汚す。 */
    fill(from, 0xFF666666u, 0x8000);
    {
        static const RECT part = {4, 4, 6, 6};
        DWORD locked[2];
        line("lock.part", SLOT(CALL4, from, TEXTURE9_LOCK_RECT)(from, 0, (DWORD)locked, (DWORD)&part, 0));
        unlock_level(from);
    }
    line("update.part", update(from, to));
    show("update.part.show", to);
    /* 読むだけの Lock は汚さない。 */
    fill(from, 0xFF777777u, 0x8000);
    lock_level(from, 0x10, &pitch);
    unlock_level(from);
    line("update.read", update(from, to));
    show("update.read.show", to);
    /* DC は面の全体を汚すか。 */
    SLOT(CALL2, from, TEXTURE9_GET_SURFACE_LEVEL)(from, 0, (DWORD)&surface);
    SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc);
    SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    line("update.dc", update(from, to));
    show("update.dc.show", to);
    /* 汚れは写した先ごとではなく、写すたびに消える。 */
    fill(from, 0xFF888888u, 0);
    line("update.first", update(from, dynamic));
    show("update.first.show", dynamic);
    line("update.second", update(from, to));
    show("update.second.show", to);
    line("update.managed", update(from, managed));
    line("update.from.managed", update(managed, to));
    line("update.from.default", update(to, dynamic));
    line("update.same", update(from, from));
    line("default.dirty", dirty(to, 0, 0, 5, 5));
    line("managed.dirty", dirty(managed, 0, 0, 5, 5));
    line("from.refs", count_of(from));
    line("to.refs", count_of(to));
    d3d_release("release", from);
    d3d_release("release", to);
    d3d_release("release", managed);
    d3d_release("release", dynamic);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9tex: start\r\n");
    open_device(128, 96);
    surface_dc();
    updates();
    close_device();
    put("d3d9tex: end\r\n");
    ExitProcess(42);
}
