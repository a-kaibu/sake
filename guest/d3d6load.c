/*
 * IDirect3DTexture2::Load: 大きさ・形式・場所・パレット・色のキー・ミップマップの段の違う面の間の写し。
 */
#include "ddpix.h"

int _fltused = 0;

#define ROOT 1
#define ALLOCONLOAD 0x04000000u
#define EMPTY_BYTE 0x11u

static const GUID TEXTURE2 = {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
static const struct form KINDS[6] = {IS_RGB565, IS_A1RGB5, IS_A4RGB4, IS_RGB32, IS_ARGB32, IS_PAL8};

/* 面と、そのテクスチャのインターフェイス。 */
struct held {
    void *surface;
    void *texture;
    DWORD bytes;
    DWORD width;
    DWORD height;
};

static struct held open_texture(const char *name, DWORD kind, DWORD caps, DWORD width, DWORD height, DWORD levels) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    struct held made = {NULL, NULL, KINDS[kind].format[2] / 8, width, height};
    DWORD i;
    HRESULT hr;
    wanted.width = width;
    wanted.height = height;
    wanted.caps[0] = TEXTURE | caps;
    if (levels != 0) {
        wanted.flags |= HAS_LEVELS;
        wanted.count = levels;
        wanted.caps[0] |= MIPMAP | COMPLEX;
    }
    for (i = 0; i < 7; i++) {
        wanted.format[i] = KINDS[kind].format[i];
    }
    put("  ");
    put(name);
    put(" ");
    put(KINDS[kind].name);
    hr = make(ROOT, &wanted, &made.surface);
    word("make", (DWORD)hr);
    if (hr != 0) {
        made.surface = NULL;
        put("\r\n");
        return made;
    }
    word("ask", (DWORD)((CALL3)SLOT(made.surface, 0))(made.surface, &TEXTURE2, &made.texture));
    put("\r\n");
    return made;
}

/* 画素を `seed` から決まる値で埋める。 */
static void fill(const struct held *of, DWORD seed) {
    BYTE *pixels;
    DWORD x;
    DWORD y;
    if (of->surface == NULL) {
        return;
    }
    pixels = open_pixels(of->surface);
    for (y = 0; y < of->height; y++) {
        for (x = 0; x < of->width; x++) {
            store(pixels + y * got[4] + x * of->bytes, of->bytes, seed * 0x01010101u + (y * of->width + x) * 0x01030507u);
        }
    }
    close_pixels(of->surface);
}

static void rows(void *surface, DWORD bytes, DWORD width, DWORD height) {
    const BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < height; y++) {
        put(" ");
        for (x = 0; x < width; x++) {
            word("", load(pixels + y * got[4] + x * bytes, bytes));
        }
    }
    close_pixels(surface);
}

/* 記述の性質と色のキー。 */
static void state_of(const struct held *of) {
    DWORD key[2] = {0x5a5a5a5au, 0x5a5a5a5au};
    DWORD info[31];
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 31; i++) {
        info[i] = 0;
    }
    info[0] = 0x7c;
    ((CALL2)SLOT(of->surface, 22))(of->surface, info);
    word("flags", info[1]);
    word("caps", info[26]);
    hr = (HRESULT)((CALL3)SLOT(of->surface, 16))(of->surface, (void *)8, key);
    word("key", (DWORD)hr);
    if (hr == 0) {
        word("low", key[0]);
        word("high", key[1]);
    }
}

static void copy(const char *name, const struct held *to, const struct held *from) {
    put(name);
    if (to->texture == NULL || from->texture == NULL) {
        put(" skipped\r\n");
        return;
    }
    word("load", (DWORD)((CALL2)SLOT(to->texture, 5))(to->texture, from->texture));
    state_of(to);
    rows(to->surface, to->bytes, to->width, to->height);
    put("\r\n");
}

static void close_texture(struct held *of) {
    if (of->texture != NULL) {
        release(of->texture);
    }
    if (of->surface != NULL) {
        word("  left", release(of->surface));
        put("\r\n");
    }
}

/* 同じ大きさの、場所と形式の組。 */
static void pair(const char *name, DWORD to_kind, DWORD to_caps, DWORD from_kind, DWORD from_caps) {
    struct held from = open_texture("from", from_kind, from_caps, 4, 4, 0);
    struct held to = open_texture("to", to_kind, to_caps, 4, 4, 0);
    fill(&from, 0x80);
    fill(&to, 0x11);
    copy(name, &to, &from);
    close_texture(&to);
    close_texture(&from);
}

static void sizes(const char *name, DWORD to_width, DWORD to_height) {
    struct held from = open_texture("from", 0, SYSTEM, 4, 4, 0);
    struct held to = open_texture("to", 0, SYSTEM, to_width, to_height, 0);
    fill(&from, 0x80);
    fill(&to, 0x11);
    copy(name, &to, &from);
    close_texture(&to);
    close_texture(&from);
}

static void keys(void) {
    DWORD red[2] = {0xf800, 0xf800};
    DWORD blue[2] = {0x1f, 0x1f};
    struct held from = open_texture("from", 0, SYSTEM, 4, 4, 0);
    struct held to = open_texture("to", 0, SYSTEM, 4, 4, 0);
    struct held plain = open_texture("plain", 0, SYSTEM, 4, 4, 0);
    fill(&from, 0x80);
    fill(&plain, 0x40);
    ((CALL3)SLOT(from.surface, 29))(from.surface, (void *)8, red);
    copy("key-from", &to, &from);
    ((CALL3)SLOT(to.surface, 29))(to.surface, (void *)8, blue);
    copy("key-kept", &to, &plain);
    close_texture(&plain);
    close_texture(&to);
    close_texture(&from);
}

typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const BYTE *entries, void **palette, void *outer);
typedef HRESULT(WINAPI *ENTRIES)(void *self, DWORD flags, DWORD base, DWORD count, BYTE *entries);

static void *palette_of(DWORD seed) {
    static BYTE entries[256 * 4];
    void *made = NULL;
    DWORD i;
    for (i = 0; i < 256 * 4; i++) {
        entries[i] = (BYTE)(seed + i);
    }
    word("  palette", (DWORD)((MAKE_PALETTE)SLOT(dd[ROOT], 5))(dd[ROOT], 4 | 0x40, entries, &made, NULL));
    put("\r\n");
    return made;
}

static void shown_entries(const struct held *of) {
    void *palette = NULL;
    BYTE entries[16];
    DWORD i;
    HRESULT hr = (HRESULT)((CALL2)SLOT(of->surface, 20))(of->surface, &palette);
    word("  palette", (DWORD)hr);
    if (hr == 0) {
        ((ENTRIES)SLOT(palette, 4))(palette, 0, 0, 4, entries);
        for (i = 0; i < 4; i++) {
            word("", load(entries + i * 4, 4));
        }
        release(palette);
    }
    put("\r\n");
}

static void palettes(void) {
    void *first = palette_of(1);
    void *second = palette_of(101);
    struct held from = open_texture("from", 5, SYSTEM, 4, 4, 0);
    struct held bare = open_texture("bare", 5, SYSTEM, 4, 4, 0);
    struct held to = open_texture("to", 5, SYSTEM, 4, 4, 0);
    fill(&from, 0x20);
    ((CALL2)SLOT(from.surface, 31))(from.surface, first);
    copy("pal-none", &bare, &from);
    shown_entries(&bare);
    ((CALL2)SLOT(to.surface, 31))(to.surface, second);
    copy("pal-both", &to, &from);
    shown_entries(&to);
    shown_entries(&from);
    {
        void *held = NULL;
        BYTE entries[16];
        ((CALL2)SLOT(to.surface, 20))(to.surface, &held);
        word("  first", held == first);
        word("second", held == second);
        release(held);
        ((ENTRIES)SLOT(second, 4))(second, 0, 0, 4, entries);
        word("kept", load(entries, 4));
        put("\r\n");
    }
    fill(&bare, 0x30);
    ((CALL2)SLOT(bare.surface, 31))(bare.surface, NULL);
    {
        struct held plain = open_texture("plain", 5, SYSTEM, 4, 4, 0);
        fill(&plain, 0x50);
        copy("pal-neither", &bare, &plain);
        copy("pal-to-only", &to, &plain);
        shown_entries(&to);
        close_texture(&plain);
    }
    close_texture(&to);
    close_texture(&bare);
    close_texture(&from);
    release(first);
    release(second);
}

/* 段をたどって画素を書く。 */
static void chain(const struct held *of) {
    void *level = of->surface;
    DWORD side = of->width;
    DWORD caps[4] = {TEXTURE | MIPMAP, 0, 0, 0};
    while (level != NULL) {
        void *next = NULL;
        put("   level");
        rows(level, of->bytes, side, side);
        put("\r\n");
        ((CALL3)SLOT(level, 12))(level, caps, &next);
        if (level != of->surface) {
            release(level);
        }
        level = next;
        side /= 2;
    }
}

static void fill_chain(const struct held *of, DWORD seed) {
    struct held level = *of;
    DWORD caps[4] = {TEXTURE | MIPMAP, 0, 0, 0};
    while (level.surface != NULL) {
        void *next = NULL;
        fill(&level, seed++);
        ((CALL3)SLOT(level.surface, 12))(level.surface, caps, &next);
        if (level.surface != of->surface) {
            release(level.surface);
        }
        level.surface = next;
        level.width /= 2;
        level.height /= 2;
    }
}

static void mips(const char *name, DWORD to_side, DWORD to_levels, DWORD from_side, DWORD from_levels) {
    struct held from = open_texture("from", 0, SYSTEM, from_side, from_side, from_levels);
    struct held to = open_texture("to", 0, SYSTEM, to_side, to_side, to_levels);
    if (from.surface != NULL && to.surface != NULL) {
        fill_chain(&from, 0x80);
        fill_chain(&to, 0x11);
        copy(name, &to, &from);
        chain(&to);
    }
    close_texture(&to);
    close_texture(&from);
}

static void locked(void) {
    struct held from = open_texture("from", 0, SYSTEM, 4, 4, 0);
    struct held to = open_texture("to", 0, SYSTEM, 4, 4, 0);
    fill(&from, 0x80);
    fill(&to, 0x11);
    open_pixels(to.surface);
    word("locked-to load", (DWORD)((CALL2)SLOT(to.texture, 5))(to.texture, from.texture));
    close_pixels(to.surface);
    put("\r\n");
    open_pixels(from.surface);
    word("locked-from load", (DWORD)((CALL2)SLOT(to.texture, 5))(to.texture, from.texture));
    close_pixels(from.surface);
    put("\r\n");
    copy("self", &to, &to);
    {
        struct held wide = open_texture("wide", 3, SYSTEM, 4, 4, 0);
        open_pixels(wide.surface);
        word("locked-mixed load", (DWORD)((CALL2)SLOT(to.texture, 5))(to.texture, wide.texture));
        close_pixels(wide.surface);
        put("\r\n");
        close_texture(&wide);
    }
    close_texture(&to);
    close_texture(&from);
}

void entry(void) {
    DWORD kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6load: start\r\n");
    open_all(OLD);
    for (kind = 0; kind < 5; kind++) {
        pair("same", kind, SYSTEM, kind, SYSTEM);
    }
    pair("to-video", 0, VIDEO, 0, SYSTEM);
    pair("on-load", 0, VIDEO | ALLOCONLOAD, 0, SYSTEM);
    pair("on-load-system", 0, SYSTEM | ALLOCONLOAD, 0, SYSTEM);
    pair("from-video", 0, SYSTEM, 0, VIDEO);
    pair("565-to-32", 3, SYSTEM, 0, SYSTEM);
    pair("32-to-565", 0, SYSTEM, 3, SYSTEM);
    pair("argb-to-rgb", 3, SYSTEM, 4, SYSTEM);
    pair("1555-to-565", 0, SYSTEM, 1, SYSTEM);
    pair("pal-to-565", 0, SYSTEM, 5, SYSTEM);
    sizes("bigger", 8, 8);
    sizes("smaller", 2, 2);
    sizes("wide", 8, 4);
    keys();
    palettes();
    mips("chain", 4, 3, 4, 3);
    mips("chain-shorter", 4, 2, 4, 3);
    mips("chain-longer", 4, 3, 4, 2);
    mips("chain-to-one", 4, 0, 4, 3);
    mips("one-to-chain", 4, 3, 4, 0);
    mips("tail", 2, 2, 8, 4);
    locked();
    {
        struct held to = open_texture("to", 0, SYSTEM, 4, 4, 0);
        put("null");
        word("load", (DWORD)((CALL2)SLOT(to.texture, 5))(to.texture, NULL));
        put("\r\n");
        close_texture(&to);
    }
    close_all();
    put("d3d6load: exit\r\n");
    ExitProcess(42);
}
