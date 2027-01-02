/*
 * Lock か GetDC をしている面に UpdateSurface・StretchRect・ColorFill・UpdateTexture をした時の答えと画素。
 *
 * 元は 0x00223344、写す先は 0x00112233 で塗る。持っている間に呼び、返してから写す先の左上の画素を読む。
 */
#include "d3d9target.h"

#define RENDERTARGET 1u
#define DYNAMIC 0x200u
#define READONLY 0x10u

/* 持ち方。 */
enum { NOTHING, LOCKED, READ_LOCKED, DC };

static const char *const holds[] = {"none", "locked", "readonly", "dc"};

static void *surface_of(DWORD pool, int target_kind) {
    void *made = NULL;
    DWORD hr = target_kind ? SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 16, 16, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&made, 0)
                           : SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 16, 16, D3DFMT_X8R8G8B8, pool, (DWORD)&made, 0);
    if (hr != 0) {
        line("surface.failed", hr);
        ExitProcess(5);
    }
    return made;
}

static void fill(void *surface, DWORD color) {
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    DWORD hr = SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0);
    if (hr != 0) {
        line("fill.failed", hr);
        ExitProcess(6);
    }
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = color;
        }
    }
    SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
}

static DWORD first(void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD word;
    if (SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0) != 0) {
        return 0xDEADDEADu;
    }
    word = *(DWORD *)locked[1] & 0xFFFFFFu;
    SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
    return word;
}

/* 元と写す先の DC を別に持つ。 */
enum { FROM, TO };

static DWORD taken_dc[2];

static void take(void *surface, int how, int side) {
    DWORD locked[2] = {0, 0};
    taken_dc[side] = 0;
    if (how == LOCKED || how == READ_LOCKED) {
        line("  take", SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, how == READ_LOCKED ? READONLY : 0));
    } else if (how == DC) {
        line("  take", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&taken_dc[side]));
    }
}

static void give(void *surface, int how, int side) {
    if (how == LOCKED || how == READ_LOCKED) {
        line("  give", SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface));
    } else if (how == DC) {
        line("  give", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, taken_dc[side]));
    }
}

static void said_of(const char *name, int from_how, int to_how) {
    put(name);
    put(" from ");
    put(holds[from_how]);
    put(" to ");
    put(holds[to_how]);
    put("\r\n");
}

static void update_surface(void) {
    int from_how, to_how;
    for (from_how = NOTHING; from_how <= DC; from_how++) {
        for (to_how = NOTHING; to_how <= DC; to_how++) {
            void *from = surface_of(SYSTEMMEM, 0);
            void *to = surface_of(DEFAULT, 0);
            said_of("UpdateSurface", from_how, to_how);
            fill(from, 0x00223344u);
            fill(to, 0x00112233u);
            take(from, from_how, FROM);
            take(to, to_how, TO);
            line("  result", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)from, 0, (DWORD)to, 0));
            give(from, from_how, FROM);
            give(to, to_how, TO);
            line("  pixel", first(to));
            SLOT(CALL0, from, D3D9_RELEASE)(from);
            SLOT(CALL0, to, D3D9_RELEASE)(to);
        }
    }
}

static void stretch(int to_target) {
    int from_how, to_how;
    for (from_how = NOTHING; from_how <= DC; from_how++) {
        for (to_how = NOTHING; to_how <= DC; to_how++) {
            void *from = surface_of(DEFAULT, 0);
            void *to = surface_of(DEFAULT, to_target);
            said_of(to_target ? "StretchRect to target" : "StretchRect", from_how, to_how);
            fill(from, 0x00223344u);
            fill(to, 0x00112233u);
            take(from, from_how, FROM);
            take(to, to_how, TO);
            line("  result", SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)from, 0, (DWORD)to, 0, 0));
            give(from, from_how, FROM);
            give(to, to_how, TO);
            line("  pixel", first(to));
            SLOT(CALL0, from, D3D9_RELEASE)(from);
            SLOT(CALL0, to, D3D9_RELEASE)(to);
        }
    }
}

static void color_fill(int to_target) {
    int how;
    for (how = NOTHING; how <= DC; how++) {
        void *to = surface_of(DEFAULT, to_target);
        said_of(to_target ? "ColorFill target" : "ColorFill", NOTHING, how);
        fill(to, 0x00112233u);
        take(to, how, TO);
        line("  result", SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)to, 0, 0xFF445566u));
        give(to, how, TO);
        line("  pixel", first(to));
        SLOT(CALL0, to, D3D9_RELEASE)(to);
    }
}

static void update_texture(void) {
    int from_how, to_how;
    for (from_how = NOTHING; from_how <= DC; from_how++) {
        for (to_how = NOTHING; to_how <= DC; to_how++) {
            void *from = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, SYSTEMMEM);
            void *to = texture_of(16, 16, DYNAMIC, D3DFMT_X8R8G8B8, DEFAULT);
            void *from_level = NULL, *to_level = NULL;
            SLOT(CALL2, from, TEXTURE9_GET_SURFACE_LEVEL)(from, 0, (DWORD)&from_level);
            SLOT(CALL2, to, TEXTURE9_GET_SURFACE_LEVEL)(to, 0, (DWORD)&to_level);
            said_of("UpdateTexture", from_how, to_how);
            fill(from_level, 0x00223344u);
            fill(to_level, 0x00112233u);
            take(from_level, from_how, FROM);
            take(to_level, to_how, TO);
            line("  result", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to));
            give(from_level, from_how, FROM);
            give(to_level, to_how, TO);
            line("  pixel", first(to_level));
            /* 汚れた所が残っていれば、次の UpdateTexture が写す。 */
            line("  again", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to));
            line("  pixel", first(to_level));
            SLOT(CALL0, from_level, D3D9_RELEASE)(from_level);
            SLOT(CALL0, to_level, D3D9_RELEASE)(to_level);
            SLOT(CALL0, from, D3D9_RELEASE)(from);
            SLOT(CALL0, to, D3D9_RELEASE)(to);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9held: start\r\n");
    open_device(64, 48);
    update_surface();
    stretch(0);
    stretch(1);
    color_fill(0);
    color_fill(1);
    update_texture();
    close_device();
    put("d3d9held: end\r\n");
    ExitProcess(42);
}
