/*
 * d3dxtexfake.h の装置に作らせる、呼ばれた方法を書く立方体と立体のテクスチャと、その面と立体の段。
 */
#ifndef SAKE_D3DXCUBEOBJECT_H
#define SAKE_D3DXCUBEOBJECT_H
#include "d3dxtexobject.h"

enum { FACES = 6, FACE_BYTES = 256, VOLUME_BYTES = 1024 };

struct face {
    void **table;
    DWORD face, level;
};
struct cube {
    void **table;
    DWORD size, levels, usage, format, pool;
    struct face surface[FACES][LEVELS];
    BYTE bits[FACES][LEVELS][FACE_BYTES];
};
struct volume_level {
    void **table;
    DWORD level;
};
struct volume {
    void **table;
    DWORD width, height, depth, levels, usage, format, pool;
    struct volume_level level[LEVELS];
    BYTE bits[LEVELS][VOLUME_BYTES];
};

static struct cube the_cube;
static struct volume the_volume;
static DWORD cubes, volumes;
static void *cube_table[22];
static void *face_table[17];
static void *volume_table[22];
static void *level_table[11];

static DWORD full_levels(DWORD longest) {
    DWORD levels = 1;
    while (longest > 1) {
        longest >>= 1;
        levels++;
    }
    return levels;
}

static HRESULT WINAPI cube_query(void *self, const void *iid, void **found) {
    (void)self;
    said("cube.query", 0, (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI cube_add_ref(void *self) {
    (void)self;
    said("cube.addref", 0, NULL, 0);
    return 2;
}
static DWORD WINAPI cube_release(void *self) {
    (void)self;
    said("cube.release", 0, NULL, 0);
    return 1;
}
static DWORD WINAPI cube_type(void *self) {
    (void)self;
    said("cube.gettype", 0, NULL, 0);
    return 5;
}
static DWORD WINAPI cube_level_count(void *self) {
    said("cube.levelcount", 0, NULL, 0);
    return ((struct cube *)self)->levels;
}
static void describe_face(const struct cube *c, DWORD level, DWORD *desc) {
    desc[0] = c->format;
    desc[1] = 1;
    desc[2] = c->usage;
    desc[3] = c->pool;
    desc[4] = 0;
    desc[5] = 0;
    desc[6] = side(c->size, level);
    desc[7] = side(c->size, level);
}
static HRESULT WINAPI cube_level_desc(void *self, DWORD level, DWORD *desc) {
    said("cube.leveldesc", 0, &level, 1);
    describe_face((struct cube *)self, level, desc);
    return 0;
}
static HRESULT WINAPI cube_surface(void *self, DWORD face, DWORD level, void **found) {
    struct cube *c = self;
    DWORD list[2];
    list[0] = face;
    list[1] = level;
    said("cube.getsurface", 0, list, 2);
    if (face >= FACES || level >= c->levels || level >= LEVELS) {
        return (HRESULT)0x8876086C;
    }
    *found = &c->surface[face][level];
    return 0;
}
static HRESULT lock_face(struct cube *c, DWORD face, DWORD level, long *locked, const long *rect) {
    DWORD pitch = pitch_of(c->format, side(c->size, level));
    BYTE *at = c->bits[face][level];
    if (rect) {
        DWORD step = block_of(c->format) ? 4u : 1u;
        at += (DWORD)rect[1] / step * pitch + (DWORD)rect[0] / step * (block_of(c->format) ? block_of(c->format) : bytes_of(c->format));
    }
    locked[0] = (long)pitch;
    locked[1] = (long)at;
    return 0;
}
static HRESULT WINAPI cube_lock(void *self, DWORD face, DWORD level, long *locked, const long *rect, DWORD flags) {
    lock_said("cube.lock", face, level, rect, flags);
    return lock_face(self, face, level, locked, rect);
}
static HRESULT WINAPI cube_unlock(void *self, DWORD face, DWORD level) {
    (void)self;
    said("cube.unlock", face, &level, 1);
    return 0;
}
static HRESULT WINAPI cube_dirty(void *self, DWORD face, const long *rect) {
    (void)self;
    said("cube.dirty", face, rect ? (const DWORD *)rect : NULL, rect ? 4u : 0u);
    return 0;
}

static DWORD place_of(const struct face *f) {
    return f->face * 16u + f->level;
}
static HRESULT WINAPI face_query(void *self, const void *iid, void **found) {
    said("face.query", place_of(self), (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI face_add_ref(void *self) {
    said("face.addref", place_of(self), NULL, 0);
    return 2;
}
static DWORD WINAPI face_release(void *self) {
    said("face.release", place_of(self), NULL, 0);
    return 1;
}
static HRESULT WINAPI face_container(void *self, const void *iid, void **found) {
    said("face.container", place_of(self), (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static HRESULT WINAPI face_desc(void *self, DWORD *desc) {
    struct face *f = self;
    said("face.desc", place_of(self), NULL, 0);
    describe_face(&the_cube, f->level, desc);
    return 0;
}
static HRESULT WINAPI face_lock(void *self, long *locked, const long *rect, DWORD flags) {
    struct face *f = self;
    lock_said("face.lock", place_of(self), f->level, rect, flags);
    return lock_face(&the_cube, f->face, f->level, locked, rect);
}
static HRESULT WINAPI face_unlock(void *self) {
    said("face.unlock", place_of(self), NULL, 0);
    return 0;
}

static HRESULT WINAPI volume_query(void *self, const void *iid, void **found) {
    (void)self;
    said("vol.query", 0, (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI volume_add_ref(void *self) {
    (void)self;
    said("vol.addref", 0, NULL, 0);
    return 2;
}
static DWORD WINAPI volume_release(void *self) {
    (void)self;
    said("vol.release", 0, NULL, 0);
    return 1;
}
static DWORD WINAPI volume_type(void *self) {
    (void)self;
    said("vol.gettype", 0, NULL, 0);
    return 4;
}
static DWORD WINAPI volume_level_count(void *self) {
    said("vol.levelcount", 0, NULL, 0);
    return ((struct volume *)self)->levels;
}
static void describe_volume(const struct volume *v, DWORD level, DWORD *desc) {
    desc[0] = v->format;
    desc[1] = 2;
    desc[2] = v->usage;
    desc[3] = v->pool;
    desc[4] = side(v->width, level);
    desc[5] = side(v->height, level);
    desc[6] = side(v->depth, level);
}
static HRESULT WINAPI volume_level_desc(void *self, DWORD level, DWORD *desc) {
    said("vol.leveldesc", 0, &level, 1);
    describe_volume((struct volume *)self, level, desc);
    return 0;
}
static HRESULT WINAPI volume_get_level(void *self, DWORD level, void **found) {
    struct volume *v = self;
    said("vol.getlevel", 0, &level, 1);
    if (level >= v->levels || level >= LEVELS) {
        return (HRESULT)0x8876086C;
    }
    *found = &v->level[level];
    return 0;
}
static HRESULT lock_box(struct volume *v, DWORD level, long *locked, const DWORD *box) {
    DWORD row = pitch_of(v->format, side(v->width, level));
    DWORD slice = row * rows_of(v->format, side(v->height, level));
    BYTE *at = v->bits[level];
    if (box) {
        DWORD step = block_of(v->format) ? 4u : 1u;
        at += box[4] * slice + box[1] / step * row + box[0] / step * (block_of(v->format) ? block_of(v->format) : bytes_of(v->format));
    }
    locked[0] = (long)row;
    locked[1] = (long)slice;
    locked[2] = (long)at;
    return 0;
}
static void box_said(const char *name, DWORD level, const DWORD *box, DWORD flags) {
    DWORD list[8];
    DWORD i;
    list[0] = level;
    list[1] = flags;
    for (i = 0; i < 6; i++) {
        list[2 + i] = box ? box[i] : D;
    }
    said(name, 0, list, 8);
}
static HRESULT WINAPI volume_lock(void *self, DWORD level, long *locked, const DWORD *box, DWORD flags) {
    box_said("vol.lock", level, box, flags);
    return lock_box(self, level, locked, box);
}
static HRESULT WINAPI volume_unlock(void *self, DWORD level) {
    (void)self;
    said("vol.unlock", 0, &level, 1);
    return 0;
}
static HRESULT WINAPI volume_dirty(void *self, const DWORD *box) {
    (void)self;
    said("vol.dirty", 0, box, box ? 6u : 0u);
    return 0;
}

static HRESULT WINAPI level_query(void *self, const void *iid, void **found) {
    said("level.query", ((struct volume_level *)self)->level, (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static DWORD WINAPI level_add_ref(void *self) {
    said("level.addref", ((struct volume_level *)self)->level, NULL, 0);
    return 2;
}
static DWORD WINAPI level_release(void *self) {
    said("level.release", ((struct volume_level *)self)->level, NULL, 0);
    return 1;
}
static HRESULT WINAPI level_container(void *self, const void *iid, void **found) {
    said("level.container", ((struct volume_level *)self)->level, (const DWORD *)iid, 4);
    *found = NULL;
    return (HRESULT)0x80004002;
}
static HRESULT WINAPI level_desc(void *self, DWORD *desc) {
    DWORD level = ((struct volume_level *)self)->level;
    said("level.desc", level, NULL, 0);
    describe_volume(&the_volume, level, desc);
    return 0;
}
static HRESULT WINAPI level_lock(void *self, long *locked, const DWORD *box, DWORD flags) {
    DWORD level = ((struct volume_level *)self)->level;
    box_said("level.lock", level, box, flags);
    return lock_box(&the_volume, level, locked, box);
}
static HRESULT WINAPI level_unlock(void *self) {
    said("level.unlock", ((struct volume_level *)self)->level, NULL, 0);
    return 0;
}

static HRESULT WINAPI make_cube(void *self, DWORD size, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    DWORD list[6], face, level, b;
    (void)self;
    list[0] = size;
    list[1] = mips;
    list[2] = usage;
    list[3] = format;
    list[4] = pool;
    list[5] = shared != NULL;
    said("CreateCubeTexture", cubes, list, 6);
    if (refusal) {
        return refusal;
    }
    if (size > 8) {
        return (HRESULT)0x8876086C;
    }
    the_cube.table = cube_table;
    the_cube.size = size;
    the_cube.usage = usage;
    the_cube.format = format;
    the_cube.pool = pool;
    the_cube.levels = mips ? mips : full_levels(size);
    for (face = 0; face < FACES; face++) {
        for (level = 0; level < LEVELS; level++) {
            the_cube.surface[face][level].table = face_table;
            the_cube.surface[face][level].face = face;
            the_cube.surface[face][level].level = level;
            for (b = 0; b < FACE_BYTES; b++) {
                the_cube.bits[face][level][b] = 0xCD;
            }
        }
    }
    cubes = 1;
    *texture = &the_cube;
    return 0;
}

static HRESULT WINAPI make_volume(void *self, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool,
    void **texture, void *shared) {
    DWORD list[8], level, b, longest = width > height ? width : height;
    (void)self;
    list[0] = width;
    list[1] = height;
    list[2] = depth;
    list[3] = mips;
    list[4] = usage;
    list[5] = format;
    list[6] = pool;
    list[7] = shared != NULL;
    said("CreateVolumeTexture", volumes, list, 8);
    if (refusal) {
        return refusal;
    }
    if (width > 8 || height > 8 || depth > 4) {
        return (HRESULT)0x8876086C;
    }
    longest = longest > depth ? longest : depth;
    the_volume.table = volume_table;
    the_volume.width = width;
    the_volume.height = height;
    the_volume.depth = depth;
    the_volume.usage = usage;
    the_volume.format = format;
    the_volume.pool = pool;
    the_volume.levels = mips ? mips : full_levels(longest);
    for (level = 0; level < LEVELS; level++) {
        the_volume.level[level].table = level_table;
        the_volume.level[level].level = level;
        for (b = 0; b < VOLUME_BYTES; b++) {
            the_volume.bits[level][b] = 0xCD;
        }
    }
    volumes = 1;
    *texture = &the_volume;
    return 0;
}

static void bytes_said(DWORD place, const BYTE *bytes, DWORD count) {
    DWORD b;
    put("bits ");
    put_hex(place);
    put(" ");
    for (b = 0; b < count; b++) {
        static const char digits[] = "0123456789abcdef";
        char two[3];
        two[0] = digits[bytes[b] >> 4];
        two[1] = digits[bytes[b] & 15];
        two[2] = 0;
        put(two);
    }
    put("\r\n");
}

/* 答えと、作ったテクスチャの画素を書き、次の場合のために忘れる。 */
static void shaped_ended(HRESULT hr, const void *texture) {
    DWORD list[1], face, level, count;
    list[0] = texture == (const void *)0xAAAAAAAAu ? D : texture == NULL ? 0xEu : 0u;
    said("=", (DWORD)hr, list, 1);
    for (face = 0; cubes && face < FACES; face++) {
        for (level = 0; level < the_cube.levels && level < LEVELS; level++) {
            count = pitch_of(the_cube.format, side(the_cube.size, level)) * rows_of(the_cube.format, side(the_cube.size, level));
            bytes_said(face * 16u + level, the_cube.bits[face][level], count < FACE_BYTES ? count : FACE_BYTES);
        }
    }
    for (level = 0; volumes && level < the_volume.levels && level < LEVELS; level++) {
        count = pitch_of(the_volume.format, side(the_volume.width, level)) * rows_of(the_volume.format, side(the_volume.height, level))
            * side(the_volume.depth, level);
        bytes_said(level, the_volume.bits[level], count < VOLUME_BYTES ? count : VOLUME_BYTES);
    }
    cubes = 0;
    volumes = 0;
}

/* 装置の CreateVolumeTexture と CreateCubeTexture と、それぞれの表を入れる。 */
static void shaped_objects(void) {
    objects();
    table[24] = (void *)make_volume;
    table[25] = (void *)make_cube;
    cube_table[0] = (void *)cube_query;
    cube_table[1] = (void *)cube_add_ref;
    cube_table[2] = (void *)cube_release;
    cube_table[10] = (void *)cube_type;
    cube_table[13] = (void *)cube_level_count;
    cube_table[17] = (void *)cube_level_desc;
    cube_table[18] = (void *)cube_surface;
    cube_table[19] = (void *)cube_lock;
    cube_table[20] = (void *)cube_unlock;
    cube_table[21] = (void *)cube_dirty;
    face_table[0] = (void *)face_query;
    face_table[1] = (void *)face_add_ref;
    face_table[2] = (void *)face_release;
    face_table[11] = (void *)face_container;
    face_table[12] = (void *)face_desc;
    face_table[13] = (void *)face_lock;
    face_table[14] = (void *)face_unlock;
    volume_table[0] = (void *)volume_query;
    volume_table[1] = (void *)volume_add_ref;
    volume_table[2] = (void *)volume_release;
    volume_table[10] = (void *)volume_type;
    volume_table[13] = (void *)volume_level_count;
    volume_table[17] = (void *)volume_level_desc;
    volume_table[18] = (void *)volume_get_level;
    volume_table[19] = (void *)volume_lock;
    volume_table[20] = (void *)volume_unlock;
    volume_table[21] = (void *)volume_dirty;
    level_table[0] = (void *)level_query;
    level_table[1] = (void *)level_add_ref;
    level_table[2] = (void *)level_release;
    level_table[7] = (void *)level_container;
    level_table[8] = (void *)level_desc;
    level_table[9] = (void *)level_lock;
    level_table[10] = (void *)level_unlock;
}

#endif
