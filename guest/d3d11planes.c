/*
 * Direct3D 11.3 の版1の作成を確かめるゲスト: CreateTexture2D1・CreateTexture3D1・CreateShaderResourceView1・
 * CreateRenderTargetView1 と、その物の GetDesc1・QueryInterface。
 */
#include "d3d11.h"

enum { TEXTURE_DESC = RESOURCE_DESC, TEXTURE_DESC1, VIEW_DESC1 = VIEW_DESC + 1 };

typedef DWORD(WINAPI *MAKE_VIEW1)(void *device, void *resource, const void *desc, void **out);

static DWORD device_before;

static const IID TEXTURE2 = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID TEXTURE2_1 = {0x51218251, 0x1e33, 0x4617, {0x9c, 0xcb, 0x4d, 0x3a, 0x43, 0x67, 0xe7, 0xbb}};
static const IID TEXTURE3_1 = {0x0c711683, 0x2853, 0x4846, {0x9b, 0xb0, 0xf3, 0xe6, 0x06, 0x39, 0xe4, 0x6a}};
static const IID SRV1 = {0x91308b87, 0x9040, 0x411d, {0x8c, 0x67, 0xc3, 0x92, 0x53, 0xce, 0x38, 0x02}};
static const IID RTV1 = {0xffbe2e23, 0xf011, 0x418a, {0xac, 0x56, 0x5c, 0xee, 0xd7, 0xc5, 0xb9, 0x4b}};

static void counts(void *made) {
    put_value("count", count(made));
    put_value("device", count(device) - device_before);
}

static void drop(void *made) {
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    put_value("device", count(device) - device_before);
}

static void describe(void *made, DWORD slot, DWORD words) {
    DWORD desc[16];
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, made, slot)(made, desc);
    put_words(desc, words + 1);
}

/* 見え方の説明の共用体のうち、次元ごとに使う語 (最初の語からのビット)。`later` は版1の面の番号の語を足す。使わない語を装置は書かないので、書き出さない。 */
static void described(void *made, DWORD slot, DWORD words, DWORD srv, DWORD later) {
    static const DWORD SRV[] = {0x3, 0xF, 0xF, 0x3F, 0xF, 0x3F, 0x3, 0xF, 0xF, 0xF, 0x3F, 0x1F};
    static const DWORD TARGET[] = {0x3, 0xF, 0x7, 0x1F, 0x7, 0x1F, 0x3, 0xF, 0x1F};
    DWORD desc[16], mask, i;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, made, slot)(made, desc);
    mask = srv ? SRV[desc[1]] : TARGET[desc[1]];
    if (later && (desc[1] == 4 || desc[1] == 5)) {
        mask |= mask + 1;
    }
    for (i = 0; i < words; i++) {
        desc[i] = mask >> i & 1 ? desc[i] : 0;
    }
    put_words(desc, words + 1);
}

static void queried(const char *name, void *made, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, iid, &got);
    put(" ");
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", got == made);
        SLOT(COUNT, got, RELEASE)(got);
    } else {
        put_value("null", got == NULL);
    }
}

static void *plane(const char *name, const DWORD *desc, DWORD words) {
    static INITIAL data[96];
    static unsigned char zeros[0x4000];
    void *made = (void *)0x11;
    DWORD i, answer;
    for (i = 0; i < 96; i++) {
        data[i].memory = zeros;
        data[i].pitch = 64;
        data[i].slice = 0;
    }
    SetLastError(1234u);
    answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, desc, desc[words - 4] == USAGE_DEFAULT ? NULL : data, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    counts(made);
    describe(made, TEXTURE_DESC, 11);
    describe(made, TEXTURE_DESC1, 12);
    queried("texture2d", made, &TEXTURE2);
    queried("texture2d1", made, &TEXTURE2_1);
    return made;
}

static void planes(void) {
    static const DWORD USAGES[3][2] = {{USAGE_DEFAULT, 0}, {USAGE_DYNAMIC, CPU_WRITE}, {USAGE_STAGING, CPU_READ}};
    DWORD desc[12] = {8, 8, 1, 1, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0, 0}, layout, u;
    void *made;
    for (u = 0; u < 3; u++) {
        for (layout = 0; layout < 4; layout++) {
            desc[7] = USAGES[u][0];
            desc[8] = desc[7] == USAGE_STAGING ? 0 : BIND_SRV;
            desc[9] = USAGES[u][1];
            desc[11] = layout;
            put_value("usage", u);
            put_value("layout", layout);
            made = plane(" texture2d1", desc, 12);
            if (made != NULL) {
                drop(made);
                done();
            }
        }
    }
    desc[7] = USAGE_DEFAULT;
    desc[8] = BIND_SRV;
    desc[9] = 0;
    desc[11] = 0;
    desc[0] = 0;
    plane("texture2d1.zero", desc, 12);
    put("texture2d1.null");
    desc[0] = 8;
    put_value("out", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, desc, NULL, NULL));
    made = (void *)0x11;
    put_value("desc", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, NULL, NULL, &made));
    put_value("made", (DWORD)made);
    done();
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &made);
    put("texture2d.older");
    queried("texture2d1", made, &TEXTURE2_1);
    describe(made, TEXTURE_DESC1, 12);
    drop(made);
    done();
}

static void volumes(void) {
    static const DWORD USAGES[3][2] = {{USAGE_DEFAULT, 0}, {USAGE_DYNAMIC, CPU_WRITE}, {USAGE_STAGING, CPU_READ}};
    DWORD desc[10] = {4, 4, 4, 1, 0x1C, USAGE_DEFAULT, BIND_SRV, 0, 0, 0}, layout, u;
    for (u = 0; u < 3; u++) for (layout = 0; layout < 4; layout++) {
        void *made = (void *)0x11;
        DWORD answer;
        desc[5] = USAGES[u][0];
        desc[6] = desc[5] == USAGE_STAGING ? 0 : BIND_SRV;
        desc[7] = USAGES[u][1];
        desc[9] = layout;
        answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D1)(device, desc, NULL, &made);
        put("texture3d1");
        put_value("usage", u);
        put_value("layout", layout);
        put_value("hr", answer);
        if (answer == 0) {
            counts(made);
            describe(made, TEXTURE_DESC, 9);
            describe(made, TEXTURE_DESC1, 10);
            queried("texture3d1", made, &TEXTURE3_1);
            drop(made);
        }
        done();
    }
}

static void view(const char *name, DWORD maker, void *texture, const DWORD *desc, DWORD words) {
    const IID *later = maker == DEVICE3_CREATE_SHADER_RESOURCE_VIEW1 ? &SRV1 : &RTV1;
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(MAKE_VIEW1, device, maker)(device, texture, desc, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    counts(made);
    described(made, VIEW_DESC, words - 1, maker == DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, 0);
    described(made, VIEW_DESC1, words, maker == DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, 1);
    queried("later", made, later);
    drop(made);
    done();
}

static void views(void) {
    static const DWORD SINGLE[12] = {8, 8, 1, 1, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0};
    static const DWORD LAYERS[12] = {8, 8, 4, 3, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0};
    void *single = NULL, *layers = NULL;
    DWORD slot, dimension, value;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, SINGLE, NULL, &single);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, LAYERS, NULL, &layers);
    for (slot = DEVICE3_CREATE_SHADER_RESOURCE_VIEW1; slot <= DEVICE3_CREATE_RENDER_TARGET_VIEW1; slot += 2) {
        DWORD srv = slot == DEVICE3_CREATE_SHADER_RESOURCE_VIEW1;
        DWORD words = srv ? 7 : 6;
        put_value("maker", srv);
        done();
        view("view.null", slot, single, NULL, words);
        view("view.null.layers", slot, layers, NULL, words);
        for (value = 0; value < 3; value++) {
            /* 2D: SRV は 形・次元・最も細かい段・段の数・面、RTV は 形・次元・段・面。 */
            DWORD flat[7] = {0x1C, 4, 0, 1, value, 0, 0};
            DWORD target[6] = {0x1C, 4, 0, value, 0, 0};
            DWORD array[7] = {0x1C, 5, 0, 2, 1, 2, value};
            DWORD span[6] = {0x1C, 5, 1, 1, 2, value};
            put_value("plane", value);
            put(" ");
            view("view.flat", slot, single, srv ? flat : target, words);
            put_value("plane", value);
            put(" ");
            view("view.array", slot, layers, srv ? array : span, words);
        }
        for (dimension = 0; dimension < 12; dimension++) {
            DWORD desc[7] = {0x1C, dimension, 0, 1, 0, 1, 0};
            put_value("dimension", dimension);
            put(" ");
            view("view.any", slot, single, desc, words);
        }
        put("view.out");
        put_value("out", SLOT(MAKE_VIEW1, device, slot)(device, single, NULL, NULL));
        put_value("resource", SLOT(MAKE_VIEW1, device, slot)(device, NULL, NULL, NULL));
        done();
        {
            void *older = NULL;
            SLOT(MAKE_VIEW, device, srv ? DEVICE3_CREATE_SHADER_RESOURCE_VIEW : DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, layers, NULL, &older);
            put("view.older");
            queried("later", older, srv ? &SRV1 : &RTV1);
            described(older, VIEW_DESC1, words, srv, 1);
            drop(older);
            done();
        }
    }
    SLOT(COUNT, single, RELEASE)(single);
    SLOT(COUNT, layers, RELEASE)(layers);
}

static void kinds(void) {
    /* 2D: 一枚、枚と段の並び、標本 4、標本 4 の並び、型の無い深さ。 */
    static const DWORD SHAPES[5][12] = {
        {8, 8, 1, 1, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0},
        {8, 8, 4, 3, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0},
        {8, 8, 1, 1, 0x1C, 4, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0},
        {8, 8, 1, 3, 0x1C, 4, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0},
        {8, 8, 1, 1, 0x2C, 1, 0, USAGE_DEFAULT, BIND_SRV | 0x40, 0, 0, 0},
    };
    DWORD i, dimension, shot;
    for (i = 0; i < 5; i++) {
        void *texture = NULL;
        DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, SHAPES[i], NULL, &texture);
        put_value("kind", i);
        put_value("hr", answer);
        done();
        if (answer != 0) {
            continue;
        }
        for (dimension = 4; dimension < 8; dimension++) {
            for (shot = 0; shot < 2; shot++) {
                /* 二つの語の組: 一枚目だけと、二枚目から二枚。 */
                DWORD srv[7] = {0x1C, dimension, 0, 1, 0, 1, 0}, rtv[6] = {0x1C, dimension, 0, 0, 1, 0}, plane_one[7];
                DWORD k;
                if (i == 4) {
                    srv[0] = 0x2E;
                }
                if (shot == 1) {
                    srv[2] = dimension == 7 ? 1 : 0;
                    srv[3] = dimension == 7 ? 2 : 1;
                    srv[4] = 1;
                    srv[5] = 2;
                    rtv[2] = dimension == 7 ? 1 : 0;
                    rtv[3] = dimension == 7 ? 2 : 1;
                    rtv[4] = 2;
                }
                put_value("dimension", dimension);
                put_value("shot", shot);
                put(" ");
                view("srv0", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, texture, srv, 7);
                if (i < 4) {
                    put_value("dimension", dimension);
                    put_value("shot", shot);
                    put(" ");
                    view("rtv0", DEVICE3_CREATE_RENDER_TARGET_VIEW1, texture, rtv, 6);
                }
                {
                    void *made = (void *)0x11;
                    DWORD old[6] = {srv[0], dimension, srv[2], srv[3], srv[4], srv[5]};
                    put_value("dimension", dimension);
                    put_value("shot", shot);
                    put(" srv.old");
                    put_value("hr", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture, old, &made));
                    if (made != NULL && made != (void *)0x11) {
                        described(made, VIEW_DESC, 6, 1, 0);
                        SLOT(COUNT, made, RELEASE)(made);
                    }
                    if (i < 4) {
                        DWORD target[5] = {rtv[0], dimension, rtv[2], rtv[3], rtv[4]};
                        made = (void *)0x11;
                        put(" rtv.old");
                        put_value("hr", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture, target, &made));
                        if (made != NULL && made != (void *)0x11) {
                            described(made, VIEW_DESC, 5, 0, 0);
                            SLOT(COUNT, made, RELEASE)(made);
                        }
                    }
                    done();
                }
                for (k = 0; k < 7; k++) {
                    plane_one[k] = srv[k];
                }
                if (dimension == 4) {
                    plane_one[4] = 1;
                }
                if (i == 4 && dimension == 4) {
                    plane_one[0] = 0x2F;
                    put("stencil");
                    put(" ");
                    view("plane1", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, texture, plane_one, 7);
                    plane_one[4] = 0;
                    put("stencil");
                    put(" ");
                    view("plane0", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, texture, plane_one, 7);
                }
            }
        }
        SLOT(COUNT, texture, RELEASE)(texture);
    }
}

static void rest(void) {
    /* 深さの見え方の標本の次元を、標本が一つのテクスチャで。枚の並びは 3 枚。 */
    static const DWORD DEPTHS[2][12] = {
        {8, 8, 1, 1, 0x27, 1, 0, USAGE_DEFAULT, 0x40, 0, 0, 0},
        {8, 8, 4, 3, 0x27, 1, 0, USAGE_DEFAULT, 0x40, 0, 0, 0},
    };
    static const DWORD CUBE[12] = {8, 8, 1, 6, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, MISC_CUBE, 0};
    static const DWORD BLOCK[10] = {4, 4, 4, 1, 0x1C, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0, 0};
    static const DWORD BYTES[6] = {64, USAGE_DEFAULT, BIND_SRV, 0, 0, 0};
    static const DWORD SHAPED[2][7] = {{0x1C, 9, 0, 1, 0, 0, 0}, {0x1C, 8, 0, 1, 0, 0, 0}};
    static const DWORD TARGET[6] = {0x1C, 8, 0, 1, 2, 0}, ELEMENTS[7] = {0x1C, 1, 2, 4, 0, 0, 0};
    DWORD desc[12] = {8, 8, 1, 1, 0x1C, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0, 4}, volume[10], i, shot, k;
    void *made, *thing;
    for (i = 0; i < 2; i++) {
        thing = NULL;
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, DEPTHS[i], NULL, &thing);
        for (shot = 0; shot < 4; shot++) {
            DWORD dsv[6] = {0x28, shot < 2 ? 5u : 6u, 0, shot == 3 ? 1u : 0u, shot == 3 ? 2u : 1u, 0};
            made = (void *)0x11;
            put_value("depth", i);
            put_value("shot", shot);
            put_value("hr", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, thing, dsv, &made));
            if (made != NULL && made != (void *)0x11) {
                DWORD got[7];
                fill(got, sizeof got, 0xCC);
                SLOT(DESC, made, VIEW_DESC)(made, got);
                if (got[1] == 5) {
                    got[3] = got[4] = got[5] = 0;
                }
                put_words(got, shot < 2 ? 4 : 6);
                SLOT(COUNT, made, RELEASE)(made);
            }
            done();
        }
        SLOT(COUNT, thing, RELEASE)(thing);
    }
    for (i = 0; i < 2; i++) {
        desc[11] = i == 0 ? 4 : 0xFFFFFFFF;
        put_value("default", desc[11]);
        made = plane(" texture2d1", desc, 12);
        if (made != NULL) {
            drop(made);
            done();
        }
    }
    for (k = 0; k < 10; k++) {
        volume[k] = BLOCK[k];
    }
    volume[5] = USAGE_IMMUTABLE;
    volume[6] = BIND_SRV;
    for (i = 0; i < 2; i++) {
        static INITIAL data = {0, 16, 64};
        static unsigned char zeros[256];
        data.memory = zeros;
        volume[9] = i == 0 ? 1 : 4;
        made = (void *)0x11;
        put_value("immutable3d", volume[9]);
        put_value("hr", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D1)(device, volume, &data, &made));
        if (made != NULL && made != (void *)0x11) {
            describe(made, TEXTURE_DESC1, 10);
            SLOT(COUNT, made, RELEASE)(made);
        }
        done();
    }
    volume[5] = USAGE_DEFAULT;
    volume[9] = 4;
    made = (void *)0x11;
    put("default3d");
    put_value("hr", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D1)(device, volume, NULL, &made));
    done();
    thing = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, CUBE, NULL, &thing);
    view("shape.cube", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, thing, SHAPED[0], 7);
    view("shape.cube.null", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, thing, NULL, 7);
    SLOT(COUNT, thing, RELEASE)(thing);
    thing = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D1)(device, BLOCK, NULL, &thing);
    view("shape.volume", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, thing, SHAPED[1], 7);
    view("shape.volume.target", DEVICE3_CREATE_RENDER_TARGET_VIEW1, thing, TARGET, 6);
    view("shape.volume.null", DEVICE3_CREATE_RENDER_TARGET_VIEW1, thing, NULL, 6);
    SLOT(COUNT, thing, RELEASE)(thing);
    thing = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, BYTES, NULL, &thing);
    view("shape.buffer", DEVICE3_CREATE_SHADER_RESOURCE_VIEW1, thing, ELEMENTS, 7);
    SLOT(COUNT, thing, RELEASE)(thing);
}

static void layouts(void) {
    static const DWORD LAYOUTS[3] = {4, 5, 0xFFFFFFFF};
    DWORD desc[12] = {8, 8, 1, 1, 0x1C, 1, 0, USAGE_IMMUTABLE, BIND_SRV, 0, 0, 0}, i;
    void *made;
    for (i = 0; i < 4; i++) {
        desc[11] = i;
        put_value("immutable", i);
        made = plane(" texture2d1", desc, 12);
        if (made != NULL) {
            drop(made);
            done();
        }
    }
    desc[7] = USAGE_DYNAMIC;
    desc[9] = CPU_WRITE;
    for (i = 0; i < 3; i++) {
        desc[11] = LAYOUTS[i];
        put_value("dynamic", LAYOUTS[i]);
        made = plane(" texture2d1", desc, 12);
        if (made != NULL) {
            drop(made);
            done();
        }
    }
    /* 段の並びと枚の並びの staging、規則の形。 */
    desc[7] = USAGE_STAGING;
    desc[8] = 0;
    desc[9] = CPU_READ;
    desc[2] = 4;
    desc[3] = 2;
    desc[11] = 1;
    put("staging.many");
    made = plane(" texture2d1", desc, 12);
    if (made != NULL) {
        drop(made);
        done();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11planes: start\r\n");
    open_device();
    device_before = count(device);
    planes();
    volumes();
    views();
    layouts();
    kinds();
    rest();
    put("d3d11planes: end\r\n");
    ExitProcess(42);
}
