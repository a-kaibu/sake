/*
 * D3DXCheckCubeTextureRequirements・D3DXCheckVolumeTextureRequirements・D3DXCreateCubeTexture・D3DXCreateVolumeTexture
 * (d3dx9_35.dll) が装置に何を聞き、大きさ・段・形式をどう直すか。
 *
 * 自作の装置 (d3dxtexfake.h) を渡し、直した値と作る呼び出しを書く。
 */
#include "d3dxtexfake.h"

IMPORT HRESULT WINAPI D3DXCheckCubeTextureRequirements(void *device, DWORD *size, DWORD *mips, DWORD usage, DWORD *format, DWORD pool);
IMPORT HRESULT WINAPI D3DXCheckVolumeTextureRequirements(void *device, DWORD *width, DWORD *height, DWORD *depth, DWORD *mips, DWORD usage,
    DWORD *format, DWORD pool);
IMPORT HRESULT WINAPI D3DXCreateCubeTexture(void *device, DWORD size, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);
IMPORT HRESULT WINAPI D3DXCreateVolumeTexture(void *device, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format,
    DWORD pool, void **texture);

static HRESULT WINAPI create_volume(void *self, DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool,
    void **texture, void *shared) {
    DWORD list[8];
    (void)self;
    list[0] = width;
    list[1] = height;
    list[2] = depth;
    list[3] = mips;
    list[4] = usage;
    list[5] = format;
    list[6] = pool;
    list[7] = shared != NULL;
    values("CreateVolumeTexture", list, 8);
    if (refusal) {
        return refusal;
    }
    *texture = (void *)0x2345;
    return 0;
}

static HRESULT WINAPI create_cube(void *self, DWORD size, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    DWORD list[6];
    (void)self;
    list[0] = size;
    list[1] = mips;
    list[2] = usage;
    list[3] = format;
    list[4] = pool;
    list[5] = shared != NULL;
    values("CreateCubeTexture", list, 6);
    if (refusal) {
        return refusal;
    }
    *texture = (void *)0x3456;
    return 0;
}

static void cube(DWORD size, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[5], s = size, m = mips, f = format;
    HRESULT hr;
    list[0] = size;
    list[1] = mips;
    list[2] = usage;
    list[3] = format;
    list[4] = pool;
    values("cube", list, 5);
    hr = D3DXCheckCubeTextureRequirements(device, &s, &m, usage, &f, pool);
    list[0] = (DWORD)hr;
    list[1] = s;
    list[2] = m;
    list[3] = f;
    values("=", list, 4);
}

static void volume(DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[7], w = width, h = height, d = depth, m = mips, f = format;
    HRESULT hr;
    list[0] = width;
    list[1] = height;
    list[2] = depth;
    list[3] = mips;
    list[4] = usage;
    list[5] = format;
    list[6] = pool;
    values("volume", list, 7);
    hr = D3DXCheckVolumeTextureRequirements(device, &w, &h, &d, &m, usage, &f, pool);
    list[0] = (DWORD)hr;
    list[1] = w;
    list[2] = h;
    list[3] = d;
    list[4] = m;
    list[5] = f;
    values("=", list, 6);
}

static void made(HRESULT hr, void *texture) {
    DWORD list[2];
    list[0] = (DWORD)hr;
    list[1] = (DWORD)texture;
    values("=", list, 2);
}

static void make_cube(DWORD size, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put("create.cube\r\n");
    hr = D3DXCreateCubeTexture(device, size, mips, usage, format, pool, &texture);
    made(hr, texture);
}

static void make_volume(DWORD width, DWORD height, DWORD depth, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    put("create.volume\r\n");
    hr = D3DXCreateVolumeTexture(device, width, height, depth, mips, usage, format, pool, &texture);
    made(hr, texture);
}

enum { CUBEMAP = 0x800, VOLUMEMAP = 0x2000, MIPMAP = 0x4000, MIPVOLUMEMAP = 0x8000, MIPCUBEMAP = 0x10000, CUBEMAP_POW2 = 0x20000,
    VOLUMEMAP_POW2 = 0x40000, ALL = CUBEMAP | VOLUMEMAP | MIPMAP | MIPVOLUMEMAP | MIPCUBEMAP };

static const DWORD CUBE_CAPS[] = {ALL, ALL | 2, ALL | CUBEMAP_POW2, ALL | 0x20, ALL | 0x102, ALL & ~CUBEMAP, ALL & ~MIPCUBEMAP, ALL & ~MIPMAP};
static const DWORD VOLUME_CAPS[] = {ALL, ALL | 2, ALL | VOLUMEMAP_POW2, ALL | 0x20, ALL | 0x102, ALL & ~VOLUMEMAP, ALL & ~MIPVOLUMEMAP,
    ALL & ~MIPMAP};
static const DWORD SIZES[] = {0, 1, 3, 33, 100, 600, 5000, 0xFFFFFFFFu, 0xFFFFFFFEu};
static const DWORD KINDS[] = {21, 0x31545844u};

static void cube_sizes(void) {
    DWORD c, k, s;
    for (c = 0; c < sizeof CUBE_CAPS / sizeof CUBE_CAPS[0]; c++) {
        for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
            put("cube.sizes ");
            put_hex(CUBE_CAPS[c]);
            put(" ");
            put_hex(KINDS[k]);
            put("\r\n");
            caps[TEXTURE_CAPS] = CUBE_CAPS[c];
            for (s = 0; s < sizeof SIZES / sizeof SIZES[0]; s++) {
                DWORD list[5], size = SIZES[s], mips = 0, format = KINDS[k];
                HRESULT hr;
                logging = 0;
                hr = D3DXCheckCubeTextureRequirements(device, &size, &mips, 0, &format, 0);
                logging = 1;
                list[0] = SIZES[s];
                list[1] = (DWORD)hr;
                list[2] = size;
                list[3] = mips;
                list[4] = format;
                values("", list, 5);
            }
        }
    }
    caps[TEXTURE_CAPS] = ALL;
}

static const DWORD BOXES[][3] = {{0, 0, 0}, {1, 1, 1}, {3, 5, 7}, {33, 17, 9}, {600, 100, 1000}, {5000, 3, 3}, {0xFFFFFFFFu, 33, 5},
    {33, 0xFFFFFFFFu, 0xFFFFFFFFu}, {0xFFFFFFFFu, 0xFFFFFFFFu, 17}, {0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu}, {100, 33, 0}};

static void volume_sizes(void) {
    DWORD c, k, s;
    for (c = 0; c < sizeof VOLUME_CAPS / sizeof VOLUME_CAPS[0]; c++) {
        for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
            put("volume.sizes ");
            put_hex(VOLUME_CAPS[c]);
            put(" ");
            put_hex(KINDS[k]);
            put("\r\n");
            caps[TEXTURE_CAPS] = VOLUME_CAPS[c];
            for (s = 0; s < sizeof BOXES / sizeof BOXES[0]; s++) {
                DWORD list[6], w = BOXES[s][0], h = BOXES[s][1], d = BOXES[s][2], mips = 0, format = KINDS[k];
                HRESULT hr;
                logging = 0;
                hr = D3DXCheckVolumeTextureRequirements(device, &w, &h, &d, &mips, 0, &format, 0);
                logging = 1;
                list[0] = (DWORD)hr;
                list[1] = w;
                list[2] = h;
                list[3] = d;
                list[4] = mips;
                list[5] = format;
                values("", list, 6);
            }
        }
    }
    caps[TEXTURE_CAPS] = ALL;
}

static void limits(void) {
    static const DWORD ASPECTS[] = {0, 2, 3};
    DWORD a;
    caps[MAX_WIDTH] = 4096;
    caps[MAX_HEIGHT] = 1024;
    caps[MAX_VOLUME] = 256;
    for (a = 0; a < 3; a++) {
        caps[MAX_ASPECT] = ASPECTS[a];
        cube(5000, 0, 0, 21, 3);
        logging = 0;
        {
            DWORD size = 5000, mips = 0, format = 21, list[2];
            D3DXCheckCubeTextureRequirements(device, &size, &mips, 0, &format, 0);
            list[0] = size;
            list[1] = mips;
            logging = 1;
            values("cube.limit", list, 2);
            logging = 0;
        }
        {
            static const DWORD GIVEN[][3] = {{1000, 3, 1}, {1, 1000, 3}, {3, 1, 1000}, {5000, 5000, 5000}};
            DWORD i;
            for (i = 0; i < 4; i++) {
                DWORD w = GIVEN[i][0], h = GIVEN[i][1], d = GIVEN[i][2], mips = 0, format = 21, list[4];
                D3DXCheckVolumeTextureRequirements(device, &w, &h, &d, &mips, 0, &format, 0);
                list[0] = w;
                list[1] = h;
                list[2] = d;
                list[3] = mips;
                logging = 1;
                values("volume.limit", list, 4);
                logging = 0;
            }
        }
        logging = 1;
    }
    caps[MAX_HEIGHT] = 4096;
    caps[MAX_VOLUME] = 512;
    caps[MAX_ASPECT] = 8192;
}

/* 使い方と置き場と段の数。 */
static void pools(void) {
    static const DWORD GIVEN[][3] = {{0, 0, 3}, {0, 3, 3}, {0x400, 1, 0}, {0x400, 3, 0}, {8, 0, 0}, {0, 0, 4}, {1, 3, 0}, {2, 0, 0},
        {0x200, 20, 0}, {0, 1, 1}, {0, 1, 2}};
    DWORD i;
    for (i = 0; i < sizeof GIVEN / sizeof GIVEN[0]; i++) {
        cube(33, GIVEN[i][1], GIVEN[i][0], 21, GIVEN[i][2]);
        volume(33, 17, 9, GIVEN[i][1], GIVEN[i][0], 21, GIVEN[i][2]);
    }
}

static void formats(void) {
    static const DWORD REQUESTS[] = {21, 0x31545844u, 0, 999};
    DWORD i;
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = 0;
    }
    restricted = 1;
    refused[index_of(21)] = 1;
    refused[index_of(0x31545844u)] = 1;
    for (i = 0; i < 4; i++) {
        cube(33, 1, 0, REQUESTS[i], 0);
        volume(33, 17, 9, 1, 0, REQUESTS[i], 0);
    }
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = 1;
    }
    cube(33, 1, 0, 21, 0);
    volume(33, 17, 9, 1, 0, 21, 0);
    restricted = 0;
}

static void nulls(void) {
    DWORD s = 33, m = 0, list[3];
    logging = 0;
    list[0] = (DWORD)D3DXCheckCubeTextureRequirements(device, NULL, &m, 0, NULL, 0);
    list[1] = m;
    logging = 1;
    values("cube.no.size", list, 2);
    logging = 0;
    list[0] = (DWORD)D3DXCheckCubeTextureRequirements(device, &s, NULL, 0, NULL, 0);
    list[1] = s;
    logging = 1;
    values("cube.no.mips", list, 2);
    logging = 0;
    s = 33;
    m = 0;
    list[0] = (DWORD)D3DXCheckVolumeTextureRequirements(device, NULL, &s, NULL, &m, 0, NULL, 0);
    list[1] = s;
    list[2] = m;
    logging = 1;
    values("volume.no.width.depth", list, 3);
    line("cube.null.device", (DWORD)D3DXCheckCubeTextureRequirements(NULL, &s, &m, 0, NULL, 0));
    line("volume.null.device", (DWORD)D3DXCreateVolumeTexture(NULL, 1, 1, 1, 1, 0, 21, 0, NULL));
    line("cube.null.out", (DWORD)D3DXCreateCubeTexture(device, 4, 1, 0, 21, 0, NULL));
    line("volume.null.out", (DWORD)D3DXCreateVolumeTexture(device, 4, 4, 4, 1, 0, 21, 0, NULL));
}

/* NONPOW2CONDITIONAL だけの装置の段と、立方体の辺を絞る最大の幅と高さ。 */
static void conditional(void) {
    static const DWORD SIDES[] = {32, 33};
    static const DWORD LEVELS[] = {0, 1, 3};
    static const DWORD GIVEN[] = {ALL | 0x100, ALL | 0x102, ALL | 2, ALL | CUBEMAP_POW2 | VOLUMEMAP_POW2 | 0x100};
    DWORD c, s, m;
    for (c = 0; c < 4; c++) {
        caps[TEXTURE_CAPS] = GIVEN[c];
        put("conditional ");
        line("caps", GIVEN[c]);
        for (s = 0; s < 2; s++) {
            for (m = 0; m < 3; m++) {
                DWORD w = SIDES[s], h = SIDES[s], d = SIDES[s], mips = LEVELS[m], format = 21, list[3];
                logging = 0;
                D3DXCheckTextureRequirements(device, &w, &h, &mips, 0, &format, 0);
                list[0] = w;
                list[1] = h;
                list[2] = mips;
                logging = 1;
                values("texture", list, 3);
                logging = 0;
                w = SIDES[s];
                mips = LEVELS[m];
                D3DXCheckCubeTextureRequirements(device, &w, &mips, 0, &format, 0);
                list[0] = w;
                list[1] = mips;
                logging = 1;
                values("cube.side", list, 2);
                logging = 0;
                w = SIDES[s];
                h = 32;
                d = 32;
                mips = LEVELS[m];
                D3DXCheckVolumeTextureRequirements(device, &w, &h, &d, &mips, 0, &format, 0);
                list[0] = w;
                list[1] = d;
                list[2] = mips;
                logging = 1;
                values("volume.side", list, 3);
            }
        }
    }
    for (c = 0; c < 2; c++) {
    caps[TEXTURE_CAPS] = c == 0 ? ALL | 0x100 : ALL & ~(MIPMAP | MIPCUBEMAP | MIPVOLUMEMAP);
    for (m = 0; m < 2; m++) {
        DWORD w = 33, h = 32, d = 32, mips = m, format = 21, list[2];
        logging = 0;
        D3DXCheckTextureRequirements(device, &w, &h, &mips, 0x400, &format, 0);
        list[0] = m;
        list[1] = mips;
        logging = 1;
        values("autogen.texture", list, 2);
        logging = 0;
        w = 33;
        mips = m;
        D3DXCheckCubeTextureRequirements(device, &w, &mips, 0x400, &format, 0);
        list[1] = mips;
        logging = 1;
        values("autogen.cube", list, 2);
        logging = 0;
        w = 33;
        mips = m;
        D3DXCheckVolumeTextureRequirements(device, &w, &h, &d, &mips, 0x400, &format, 0);
        list[1] = mips;
        logging = 1;
        values("autogen.volume", list, 2);
    }
    }
    caps[TEXTURE_CAPS] = ALL;
    caps[MAX_WIDTH] = 1024;
    caps[MAX_HEIGHT] = 2048;
    {
        DWORD size = 5000, mips = 0, format = 21, list[2];
        logging = 0;
        D3DXCheckCubeTextureRequirements(device, &size, &mips, 0, &format, 0);
        list[0] = size;
        list[1] = mips;
        logging = 1;
        values("cube.tall", list, 2);
    }
    caps[MAX_WIDTH] = 4096;
    caps[MAX_HEIGHT] = 4096;
}

void entry(void) {
    table[24] = (void *)create_volume;
    table[25] = (void *)create_cube;
    setup("d3dxcube");
    caps[TEXTURE_CAPS] = ALL;
    cube(33, 0, 0, 21, 0);
    volume(33, 17, 9, 0, 0, 21, 0);
    cube(0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0xFFFFFFFFu, 1);
    volume(33, 17, 9, 0, 0, 21, 1);
    make_cube(33, 0, 0, 21, 0);
    make_volume(33, 17, 9, 0, 0, 21, 0);
    make_cube(33, 0, 0, 21, 1);
    make_volume(33, 17, 9, 0, 0, 21, 1);
    make_cube(33, 0, 0, 21, 3);
    make_volume(33, 17, 9, 0, 0, 21, 3);
    extended = 1;
    make_cube(33, 0, 0, 21, 1);
    make_volume(33, 17, 9, 0, 0, 21, 1);
    extended = 0;
    refusal = (HRESULT)0x8007000E;
    make_cube(33, 0, 0, 21, 0);
    make_volume(33, 17, 9, 0, 0, 21, 0);
    refusal = 0;
    cube_sizes();
    volume_sizes();
    limits();
    pools();
    formats();
    nulls();
    conditional();
    put("d3dxcube: end\r\n");
    ExitProcess(42);
}
