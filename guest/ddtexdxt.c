/*
 * IDirect3DTexture2::Load の DXT テクスチャ: 場所の組、大きさと形式の違い、ミップマップの連鎖。最後にビデオメモリからシステムメモリへ。
 *
 * テクスチャは Lock して塊の語を書き、読み戻す。
 */
#include "ddpix.h"

int _fltused = 0;

#define ROOT 1
#define IS_DXT(n) {4, 0x00545844u | ((DWORD)('0' + (n)) << 24), 0, 0, 0, 0, 0}

static const GUID TEXTURE2 = {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
static const DWORD DXT1[7] = IS_DXT(1);
static const DWORD DXT3[7] = IS_DXT(3);
static const DWORD DXT5[7] = IS_DXT(5);

struct held {
    void *surface;
    void *texture;
};

static struct held open_texture(const DWORD *format, DWORD caps, DWORD width, DWORD levels) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    struct held made = {NULL, NULL};
    DWORD i;
    HRESULT hr;
    wanted.width = width;
    wanted.height = width;
    wanted.caps[0] = TEXTURE | caps;
    if (levels != 0) {
        wanted.flags |= HAS_LEVELS;
        wanted.count = levels;
        wanted.caps[0] |= MIPMAP | COMPLEX;
    }
    for (i = 0; i < 7; i++) {
        wanted.format[i] = format[i];
    }
    hr = make(ROOT, &wanted, &made.surface);
    word(" make", (DWORD)hr);
    if (hr != 0) {
        made.surface = NULL;
        return made;
    }
    word("ask", (DWORD)((CALL3)SLOT(made.surface, 0))(made.surface, &TEXTURE2, &made.texture));
    return made;
}

static DWORD words_of(const DWORD *format, DWORD width) {
    DWORD blocks = (width + 3) / 4;
    return blocks * blocks * (format == DXT1 ? 2u : 4u);
}

/* `surface` から下の段へ順に `each` する。 */
static void levels_of(void *surface, const DWORD *format, DWORD width, DWORD seed, int write) {
    DWORD caps[4] = {TEXTURE | MIPMAP, 0, 0, 0};
    void *level = surface;
    while (level != NULL) {
        void *next = NULL;
        DWORD i;
        BYTE *pixels = open_pixels(level);
        if (!write) {
            put("   level");
        }
        for (i = 0; i < words_of(format, width); i++) {
            if (write) {
                ((DWORD *)pixels)[i] = seed + i * 0x01010101u;
            } else {
                word("", ((const DWORD *)pixels)[i]);
            }
        }
        close_pixels(level);
        if (!write) {
            put("\r\n");
        }
        ((CALL3)SLOT(level, 12))(level, caps, &next);
        if (level != surface) {
            release(level);
        }
        level = next;
        width /= 2;
        seed += 0x10000000u;
    }
}

struct kind {
    const char *name;
    const DWORD *from_format;
    const DWORD *to_format;
    DWORD from_caps;
    DWORD to_caps;
    DWORD from_width;
    DWORD to_width;
    DWORD from_levels;
    DWORD to_levels;
};

static const struct kind KINDS[] = {
    {"dxt1", DXT1, DXT1, SYSTEM, VIDEO, 8, 8, 0, 0},
    {"dxt1 system", DXT1, DXT1, SYSTEM, SYSTEM, 8, 8, 0, 0},
    {"dxt5", DXT5, DXT5, SYSTEM, VIDEO, 8, 8, 0, 0},
    {"video to video", DXT1, DXT1, VIDEO, VIDEO, 8, 8, 0, 0},
    {"chain", DXT1, DXT1, SYSTEM, VIDEO, 16, 16, 5, 5},
    {"chain shorter", DXT1, DXT1, SYSTEM, VIDEO, 16, 16, 5, 3},
    {"chain longer", DXT1, DXT1, SYSTEM, VIDEO, 16, 16, 3, 5},
    {"bigger", DXT1, DXT1, SYSTEM, SYSTEM, 4, 8, 0, 0},
    {"smaller", DXT1, DXT1, SYSTEM, SYSTEM, 8, 4, 0, 0},
    {"other format", DXT1, DXT3, SYSTEM, SYSTEM, 8, 8, 0, 0},
    {"video to system", DXT1, DXT1, VIDEO, SYSTEM, 8, 8, 0, 0},
};

static void run(const struct kind *kind) {
    struct held from;
    struct held to;
    put(kind->name);
    from = open_texture(kind->from_format, kind->from_caps, kind->from_width, kind->from_levels);
    to = open_texture(kind->to_format, kind->to_caps, kind->to_width, kind->to_levels);
    put("\r\n");
    if (from.texture == NULL || to.texture == NULL) {
        return;
    }
    levels_of(from.surface, kind->from_format, kind->from_width, 0x00010203u, 1);
    levels_of(to.surface, kind->to_format, kind->to_width, 0x80808080u, 1);
    word("  load", (DWORD)((CALL2)SLOT(to.texture, 5))(to.texture, from.texture));
    put("\r\n");
    levels_of(to.surface, kind->to_format, kind->to_width, 0, 0);
    release(to.texture);
    release(to.surface);
    release(from.texture);
    release(from.surface);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddtexdxt: start\r\n");
    open_all(OLD);
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        run(&KINDS[i]);
    }
    put("ddtexdxt: exit\r\n");
    ExitProcess(42);
}
