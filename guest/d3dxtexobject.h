/*
 * d3dxtexfake.h の装置に作らせる、呼ばれた方法を書くテクスチャと面、渡す BMP、答えの後に段の画素を書く道具。
 */
#ifndef SAKE_D3DXTEXOBJECT_H
#define SAKE_D3DXTEXOBJECT_H
#include "d3dxtexfake.h"

enum { A8R8G8B8 = 21, X8R8G8B8 = 22, R5G6B5 = 23, A4R4G4B4 = 26, DXT1 = 0x31545844u };
enum { DXT2 = 0x32545844u, DXT3 = 0x33545844u, DXT4 = 0x34545844u, DXT5 = 0x35545844u };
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
    switch (format) {
    case A8R8G8B8:
    case X8R8G8B8:
    case 31: /* A2B10G10R10 */
    case 34: /* G16R16 */
    case 35: /* A2R10G10B10 */
        return 4u;
    case 41: /* P8 */
    case 50: /* L8 */
        return 1u;
    case 36: /* A16B16G16R16 */
        return 8u;
    default:
        return 2u;
    }
}

/* 4x4 の塊で並ぶ形式の塊のバイト数。画素ごとの形式は 0。 */
static DWORD block_of(DWORD format) {
    switch (format) {
    case DXT1:
        return 8u;
    case DXT2:
    case DXT3:
    case DXT4:
    case DXT5:
        return 16u;
    default:
        return 0u;
    }
}

static DWORD pitch_of(DWORD format, DWORD width) {
    return block_of(format) ? (width + 3u) / 4u * block_of(format) : width * bytes_of(format);
}

static DWORD rows_of(DWORD format, DWORD height) {
    return block_of(format) ? (height + 3u) / 4u : height;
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
    DWORD pitch = pitch_of(t->format, side(t->width, level));
    BYTE *at = t->bits[level];
    if (rect) {
        DWORD step = block_of(t->format) ? 4u : 1u;
        at += (DWORD)rect[1] / step * pitch + (DWORD)rect[0] / step * (block_of(t->format) ? block_of(t->format) : bytes_of(t->format));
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
            DWORD count = pitch_of(textures[t].format, side(textures[t].width, level)) * rows_of(textures[t].format, side(textures[t].height, level));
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
static inline DWORD bitmap(DWORD width, DWORD height, DWORD bits) {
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

static inline void ended(HRESULT hr, const void *texture) {
    DWORD list[1];
    list[0] = texture == (const void *)0xAAAAAAAAu ? D : texture == NULL ? 0xEu : number_of(texture);
    said("=", (DWORD)hr, list, 1);
    contents();
}

/* 装置の CreateTexture と UpdateTexture、テクスチャと面の表を入れる。 */
static void objects(void) {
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
}

#endif
