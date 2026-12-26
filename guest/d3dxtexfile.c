/*
 * D3DXCreateTextureFromFileInMemory{,Ex} (d3dx9_35.dll) が装置とテクスチャと面の何をどの順で呼び、何を書くか。
 *
 * 装置は d3dxtexfake.h の自作の物。CreateTexture は自作のテクスチャを返し、テクスチャと面の方法は呼ばれるたびに
 * 名前と引数を書く。答えの後に、作ったテクスチャごとに段の画素を書く。
 */
#include "d3dxtexfake.h"

IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemory(void *device, const void *data, DWORD size, void **texture);
IMPORT HRESULT WINAPI D3DXCreateTextureFromFileInMemoryEx(void *device, const void *data, DWORD size, DWORD width, DWORD height, DWORD mips,
    DWORD usage, DWORD format, DWORD pool, DWORD filter, DWORD mip_filter, DWORD key, DWORD *info, void *palette, void **texture);

enum { A8R8G8B8 = 21, X8R8G8B8 = 22, R5G6B5 = 23, A4R4G4B4 = 26, DXT1 = 0x31545844u };
enum { POOL_DEFAULT = 0, POOL_MANAGED = 1, POOL_SYSTEMMEM = 2, POOL_SCRATCH = 3 };
enum { NONE = 1, POINT = 2, LINEAR = 3, TRIANGLE = 4, BOX = 5 };
#define D 0xFFFFFFFFu
#define NONPOW2 0xFFFFFFFEu
#define FROM_FILE 0xFFFFFFFDu
enum { TEXTURES = 4, LEVELS = 5, LEVEL_BYTES = 1024 };

struct surface {
    void **table;
    DWORD texture, level;
};
struct texture {
    void **table;
    DWORD width, height, levels, usage, format, pool;
    struct surface surface[LEVELS];
    BYTE bits[LEVELS][LEVEL_BYTES];
};

static struct texture textures[TEXTURES];
static DWORD made;
static void *texture_table[22];
static void *surface_table[17];

static DWORD bytes_of(DWORD format) {
    return format == A8R8G8B8 || format == X8R8G8B8 ? 4u : 2u;
}

static DWORD side(DWORD whole, DWORD level) {
    DWORD s = whole >> level;
    return s ? s : 1u;
}

static void said(const char *name, DWORD texture, const DWORD *list, DWORD count) {
    DWORD i;
    put(name);
    put(" ");
    put_hex(texture);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(list[i]);
    }
    put("\r\n");
}

static DWORD number_of(const void *self) {
    return (DWORD)((const struct texture *)self - textures);
}

static HRESULT WINAPI tex_query(void *self, const void *iid, void **found) {
    said("tex.query", number_of(self), (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI tex_add_ref(void *self) {
    said("tex.addref", number_of(self), NULL, 0);
    return 2;
}
static DWORD WINAPI tex_release(void *self) {
    said("tex.release", number_of(self), NULL, 0);
    return 1;
}
static DWORD WINAPI tex_type(void *self) {
    said("tex.gettype", number_of(self), NULL, 0);
    return 3;
}
static DWORD WINAPI tex_level_count(void *self) {
    said("tex.levelcount", number_of(self), NULL, 0);
    return ((struct texture *)self)->levels;
}

static void describe(const struct texture *t, DWORD level, DWORD *desc) {
    desc[0] = t->format;
    desc[1] = 1;
    desc[2] = t->usage;
    desc[3] = t->pool;
    desc[4] = 0;
    desc[5] = 0;
    desc[6] = side(t->width, level);
    desc[7] = side(t->height, level);
}

static HRESULT WINAPI tex_level_desc(void *self, DWORD level, DWORD *desc) {
    said("tex.leveldesc", number_of(self), &level, 1);
    describe((struct texture *)self, level, desc);
    return 0;
}

static HRESULT WINAPI tex_surface(void *self, DWORD level, void **found) {
    struct texture *t = self;
    said("tex.getsurface", number_of(self), &level, 1);
    if (level >= t->levels || level >= LEVELS) {
        return (HRESULT)0x8876086C;
    }
    *found = &t->surface[level];
    return 0;
}

static void lock_said(const char *name, DWORD texture, DWORD level, const long *rect, DWORD flags) {
    DWORD list[6];
    DWORD i;
    list[0] = level;
    list[1] = flags;
    for (i = 0; i < 4; i++) {
        list[2 + i] = rect ? (DWORD)rect[i] : D;
    }
    said(name, texture, list, 6);
}

static HRESULT lock_level(struct texture *t, DWORD level, long *locked, const long *rect) {
    DWORD pitch = side(t->width, level) * bytes_of(t->format);
    BYTE *at = t->bits[level];
    if (rect) {
        at += (DWORD)rect[1] * pitch + (DWORD)rect[0] * bytes_of(t->format);
    }
    locked[0] = (long)pitch;
    locked[1] = (long)at;
    return 0;
}

static HRESULT WINAPI tex_lock(void *self, DWORD level, long *locked, const long *rect, DWORD flags) {
    lock_said("tex.lock", number_of(self), level, rect, flags);
    return lock_level(self, level, locked, rect);
}
static HRESULT WINAPI tex_unlock(void *self, DWORD level) {
    said("tex.unlock", number_of(self), &level, 1);
    return 0;
}
static HRESULT WINAPI tex_dirty(void *self, const long *rect) {
    said("tex.dirty", number_of(self), rect ? (const DWORD *)rect : NULL, rect ? 4u : 0u);
    return 0;
}
static void WINAPI tex_filter_levels(void *self) {
    said("tex.generate", number_of(self), NULL, 0);
}

static DWORD level_of(const struct surface *s) {
    return s->texture * 16u + s->level;
}
static HRESULT WINAPI surf_query(void *self, const void *iid, void **found) {
    said("surf.query", level_of(self), (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI surf_add_ref(void *self) {
    said("surf.addref", level_of(self), NULL, 0);
    return 2;
}
static DWORD WINAPI surf_release(void *self) {
    said("surf.release", level_of(self), NULL, 0);
    return 1;
}
static HRESULT WINAPI surf_container(void *self, const void *iid, void **found) {
    said("surf.container", level_of(self), (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static HRESULT WINAPI surf_desc(void *self, DWORD *desc) {
    struct surface *s = self;
    said("surf.desc", level_of(self), NULL, 0);
    describe(&textures[s->texture], s->level, desc);
    return 0;
}
static HRESULT WINAPI surf_lock(void *self, long *locked, const long *rect, DWORD flags) {
    struct surface *s = self;
    lock_said("surf.lock", level_of(self), s->level, rect, flags);
    return lock_level(&textures[s->texture], s->level, locked, rect);
}
static HRESULT WINAPI surf_unlock(void *self) {
    said("surf.unlock", level_of(self), NULL, 0);
    return 0;
}

static HRESULT WINAPI make_texture(void *self, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    DWORD list[7], i, longest = width > height ? width : height;
    struct texture *t;
    (void)self;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    list[6] = shared != NULL;
    said("CreateTexture", made, list, 7);
    if (refusal) {
        return refusal;
    }
    if (made >= TEXTURES || width > 16 || height > 16) {
        return (HRESULT)0x8876086C;
    }
    t = &textures[made];
    t->table = texture_table;
    t->width = width;
    t->height = height;
    t->usage = usage;
    t->format = format;
    t->pool = pool;
    t->levels = 1;
    if (mips == 0) {
        while (longest > 1) {
            longest >>= 1;
            t->levels++;
        }
    } else {
        t->levels = mips;
    }
    for (i = 0; i < LEVELS; i++) {
        DWORD b;
        t->surface[i].table = surface_table;
        t->surface[i].texture = made;
        t->surface[i].level = i;
        for (b = 0; b < LEVEL_BYTES; b++) {
            t->bits[i][b] = 0xCD;
        }
    }
    made++;
    *texture = t;
    return 0;
}

static HRESULT WINAPI update_texture(void *self, void *from, void *to) {
    DWORD list[1];
    (void)self;
    list[0] = number_of(to);
    said("UpdateTexture", number_of(from), list, 1);
    return 0;
}

/* 作ったテクスチャの段の画素を書き、次の場合のために忘れる。 */
static void contents(void) {
    DWORD t, level, b;
    for (t = 0; t < made; t++) {
        for (level = 0; level < textures[t].levels && level < LEVELS; level++) {
            DWORD count = side(textures[t].width, level) * side(textures[t].height, level) * bytes_of(textures[t].format);
            put("bits ");
            put_hex(t * 16u + level);
            put(" ");
            for (b = 0; b < count && b < LEVEL_BYTES; b++) {
                static const char digits[] = "0123456789abcdef";
                char two[3];
                two[0] = digits[textures[t].bits[level][b] >> 4];
                two[1] = digits[textures[t].bits[level][b] & 15];
                two[2] = 0;
                put(two);
            }
            put("\r\n");
        }
    }
    made = 0;
}

static BYTE file[2048];

/* 画素が全て違う BMP。下の行から並び、画素は B = 16x+1、G = 16y+2、R = 8x+8y+3、A = 200-8x。 */
static DWORD bitmap(DWORD width, DWORD height, DWORD bits) {
    DWORD stride = (width * bits / 8u + 3u) & ~3u, x, y, i;
    DWORD header[13];
    for (i = 0; i < sizeof file; i++) {
        file[i] = 0;
    }
    file[0] = 'B';
    file[1] = 'M';
    header[0] = 54 + stride * height;
    header[1] = 0;
    header[2] = 54;
    header[3] = 40;
    header[4] = width;
    header[5] = height;
    header[6] = 1u | bits << 16;
    for (i = 7; i < 13; i++) {
        header[i] = 0;
    }
    for (i = 0; i < sizeof header; i++) {
        file[2 + i] = ((const BYTE *)header)[i];
    }
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            BYTE *at = file + 54 + (height - 1 - y) * stride + x * bits / 8u;
            at[0] = (BYTE)(16 * x + 1);
            at[1] = (BYTE)(16 * y + 2);
            at[2] = (BYTE)(8 * x + 8 * y + 3);
            if (bits == 32) {
                at[3] = (BYTE)(200 - 8 * x);
            }
        }
    }
    return header[0];
}

static void ended(HRESULT hr, const void *texture) {
    DWORD list[1];
    list[0] = texture == (const void *)0xAAAAAAAAu ? D : texture == NULL ? 0xEu : number_of(texture);
    said("=", (DWORD)hr, list, 1);
    contents();
}

static void plain(const char *name, const void *data, DWORD size) {
    void *texture = (void *)0xAAAAAAAAu;
    put(name);
    put("\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, data, size, &texture), texture);
}

struct ask {
    DWORD width, height, mips, usage, format, pool, filter, mip_filter, key;
};

static void extended_(const char *name, const void *data, DWORD size, struct ask a) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD info[7], i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    put(name);
    put("\r\n");
    hr = D3DXCreateTextureFromFileInMemoryEx(
        device, data, size, a.width, a.height, a.mips, a.usage, a.format, a.pool, a.filter, a.mip_filter, a.key, info, NULL, &texture);
    values("info", info, 7);
    ended(hr, texture);
}

static const struct ask BASE = {D, D, D, 0, 0, POOL_MANAGED, D, D, 0};

static void cases(void) {
    struct ask a;
    DWORD size;
    size = bitmap(4, 4, 32);
    plain("plain 4x4x32", file, size);
    size = bitmap(5, 3, 24);
    plain("plain 5x3x24", file, size);
    size = bitmap(8, 8, 32);
    extended_("ex base", file, size, BASE);
    a = BASE;
    a.mips = 1;
    a.pool = POOL_DEFAULT;
    extended_("ex default pool", file, size, a);
    a.pool = POOL_SYSTEMMEM;
    extended_("ex systemmem", file, size, a);
    a.pool = POOL_SCRATCH;
    extended_("ex scratch", file, size, a);
    a = BASE;
    a.mips = 1;
    a.width = 4;
    a.height = 4;
    extended_("ex shrink", file, size, a);
    a.filter = NONE;
    extended_("ex shrink none", file, size, a);
    a = BASE;
    a.mips = 0;
    a.mip_filter = POINT;
    extended_("ex mips point", file, size, a);
    a = BASE;
    a.mips = 2;
    a.format = R5G6B5;
    extended_("ex 565", file, size, a);
    a = BASE;
    a.mips = 1;
    a.key = 0xc8031001u;
    extended_("ex key", file, size, a);
    size = bitmap(5, 3, 32);
    a = BASE;
    a.mips = 1;
    extended_("ex 5x3", file, size, a);
    a.width = NONPOW2;
    a.height = NONPOW2;
    extended_("ex nonpow2", file, size, a);
    a.width = FROM_FILE;
    a.height = FROM_FILE;
    a.mips = FROM_FILE;
    a.format = FROM_FILE;
    extended_("ex from file", file, size, a);
    a = BASE;
    a.mips = 1;
    a.filter = 0;
    extended_("ex filter zero", file, size, a);
    a.filter = D;
    a.mips = 0;
    a.mip_filter = 0;
    extended_("ex mip filter zero", file, size, a);
}

/* アルファの桁の値で、画像の形式がどう変わるか。kind 0 は全部 0、1 は左上の一点だけ、2 は右下の一点だけが 1。 */
static void alphas(void) {
    DWORD kind, x, y, size;
    struct ask a = BASE;
    a.mips = 1;
    for (kind = 0; kind < 3; kind++) {
        size = bitmap(4, 4, 32);
        for (y = 0; y < 4; y++) {
            for (x = 0; x < 4; x++) {
                file[54 + (3 - y) * 16 + x * 4 + 3] = (BYTE)((kind == 1 && x == 0 && y == 0) || (kind == 2 && x == 3 && y == 3) ? 1 : 0);
            }
        }
        extended_(kind == 0 ? "alpha none" : kind == 1 ? "alpha first" : "alpha last", file, size, a);
    }
    size = bitmap(4, 4, 32);
    extended = 1;
    plain("plain ex device", file, size);
    extended_("ex ex device", file, size, a);
    extended = 0;
}

static void failures(void) {
    void *texture = (void *)0xAAAAAAAAu;
    DWORD size = bitmap(4, 4, 32);
    put("null data\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, NULL, size, &texture), texture);
    put("zero size\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, 0, &texture), texture);
    put("junk\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, "junk junk junk", 14, &texture), texture);
    put("short\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, 60, &texture), texture);
    put("null out\r\n");
    ended(D3DXCreateTextureFromFileInMemory(device, file, size, NULL), texture);
    put("null device\r\n");
    ended(D3DXCreateTextureFromFileInMemory(NULL, file, size, &texture), texture);
    refusal = (HRESULT)0x8876017C;
    plain("refused", file, size);
    refusal = 0;
}

void entry(void) {
    setup("d3dxtexfile");
    table[23] = (void *)make_texture;
    table[31] = (void *)update_texture;
    texture_table[0] = (void *)tex_query;
    texture_table[1] = (void *)tex_add_ref;
    texture_table[2] = (void *)tex_release;
    texture_table[10] = (void *)tex_type;
    texture_table[13] = (void *)tex_level_count;
    texture_table[16] = (void *)tex_filter_levels;
    texture_table[17] = (void *)tex_level_desc;
    texture_table[18] = (void *)tex_surface;
    texture_table[19] = (void *)tex_lock;
    texture_table[20] = (void *)tex_unlock;
    texture_table[21] = (void *)tex_dirty;
    surface_table[0] = (void *)surf_query;
    surface_table[1] = (void *)surf_add_ref;
    surface_table[2] = (void *)surf_release;
    surface_table[11] = (void *)surf_container;
    surface_table[12] = (void *)surf_desc;
    surface_table[13] = (void *)surf_lock;
    surface_table[14] = (void *)surf_unlock;
    cases();
    alphas();
    failures();
    put("d3dxtexfile: end\r\n");
    ExitProcess(42);
}
