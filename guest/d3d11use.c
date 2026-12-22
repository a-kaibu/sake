/*
 * Direct3D 11 の直ちの文脈の縦断シナリオ (体験版 35b2 の Unity が使う呼び出し)。
 *
 * - Map・Unmap の答え、行と面の歩幅、使い方の合わない写像。
 * - UpdateSubresource・CopySubresourceRegion・CopyResource の結果を staging へ写して読む。
 * - ClearRenderTargetView・ClearDepthStencilView の書く画素。
 * - 結び付けた物の参照の数と、*Get* が返す物。
 * - 問い合わせの Begin・End・GetData。
 */
#include "d3d11.h"

static void seen(const char *text) {
    if (GetLastError() != 1234u) {
        put("{error}");
        SetLastError(1234u);
    }
    put(text);
}
#define put seen


typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} TEXTURE2;

typedef struct {
    DWORD left, top, front, right, bottom, back;
} BOX;

typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD sub, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *UPDATE_CALL)(void *context, void *resource, DWORD sub, const BOX *box, const void *data, DWORD row, DWORD depth);
typedef void(WINAPI *REGION_CALL)(void *context, void *to, DWORD sub, DWORD x, DWORD y, DWORD z, void *from, DWORD from_sub, const BOX *box);
typedef void(WINAPI *PAIR_CALL)(void *context, void *first, void *second);
typedef void(WINAPI *ONE_CALL)(void *context, void *object);
typedef void(WINAPI *PLAIN_CALL)(void *context);
typedef void(WINAPI *CLEAR_COLOR)(void *context, void *view, const DWORD *color);
typedef void(WINAPI *CLEAR_DEPTH)(void *context, void *view, DWORD flags, DWORD depth, DWORD stencil);
typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *BLEND_CALL)(void *context, void *state, const DWORD *factor, DWORD mask);
typedef void(WINAPI *BLEND_TAKE)(void *context, void **state, DWORD *factor, DWORD *mask);
typedef void(WINAPI *DEPTH_CALL)(void *context, void *state, DWORD reference);
typedef void(WINAPI *DEPTH_TAKE)(void *context, void **state, DWORD *reference);
typedef void(WINAPI *RECTS_CALL)(void *context, DWORD many, const void *rects);
typedef void(WINAPI *RECTS_TAKE)(void *context, DWORD *many, void *rects);
typedef void(WINAPI *SHADER_CALL)(void *context, void *shader, void **classes, DWORD many);
typedef DWORD(WINAPI *DATA_CALL)(void *context, void *query, void *data, DWORD size, DWORD flags);

#define CTX(type, slot) SLOT(type, context, slot)

static unsigned char source[4096];

static void *texture(const TEXTURE2 *desc) {
    void *made = NULL;
    DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &made);
    if (answer != 0) {
        put_value("texture.failed", answer);
        done();
    }
    return made;
}

static void *buffer(DWORD size, DWORD usage, DWORD bind, DWORD cpu) {
    DWORD desc[6] = {size, usage, bind, cpu, 0, 0};
    void *made = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made);
    return made;
}

static void release(void *object) { SLOT(COUNT, object, RELEASE)(object); }

/* 写して、歩幅と `bytes` バイトを書く。 */
static DWORD map(const char *name, void *resource, DWORD sub, DWORD type, DWORD flags) {
    MAPPED mapped = {(void *)0x11, 0xCCCCCCCC, 0xCCCCCCCC};
    DWORD answer = CTX(MAP_CALL, CONTEXT2_MAP)(context, resource, sub, type, flags, &mapped);
    put(name);
    put_value("type", type);
    put_value("sub", sub);
    put_value("hr", answer);
    put_value("data", answer == 0 ? mapped.data != NULL : (DWORD)mapped.data);
    put_value("align", answer == 0 ? (DWORD)mapped.data % 16 : 0);
    put_value("row", mapped.row);
    put_value("depth", mapped.depth);
    done();
    return answer;
}

static void unmap(void *resource, DWORD sub) { CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, resource, sub); }

/* 使い方ごとの全ての写し方。 */
static void maps(const char *name, void *resource) {
    DWORD type;
    for (type = 0; type <= 6; type++) {
        if (map(name, resource, 0, type, 0) == 0) {
            unmap(resource, 0);
        }
    }
}

static void mapping(void) {
    static const TEXTURE2 STAGING[] = {
        {1, 1, 1, 1, 0x1C, 1, 0, 3, 0, CPU_WRITE, 0}, {1024, 1, 1, 1, 0x38, 1, 0, 3, 0, CPU_WRITE, 0}, {256, 64, 1, 1, 0x38, 1, 0, 3, 0, CPU_WRITE, 0},
        {3, 3, 2, 2, 0x1C, 1, 0, 3, 0, CPU_WRITE | CPU_READ, 0}, {5, 7, 1, 1, 0x41, 1, 0, 3, 0, CPU_READ, 0}, {8, 8, 4, 1, 0x47, 1, 0, 3, 0, CPU_READ, 0},
        {13, 5, 1, 1, 0x02, 1, 0, 3, 0, CPU_READ, 0}, {64, 64, 1, 1, 0x1C, 1, 0, 2, BIND_SRV, CPU_WRITE, 0}, {65, 3, 1, 1, 0x1C, 1, 0, 2, BIND_SRV, CPU_WRITE, 0},
    };
    static const TEXTURE2 PLAIN = {64, 64, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0};
    DWORD i, sub;
    void *made = buffer(64, USAGE_DYNAMIC, BIND_CB, CPU_WRITE);
    maps("dynamic", made);
    map("dynamic.first", made, 0, 4, 0);
    map("dynamic.twice", made, 0, 4, 0);
    map("dynamic.twice.keep", made, 0, 5, 0);
    unmap(made, 0);
    unmap(made, 0);
    map("dynamic.sub1", made, 1, 4, 0);
    map("dynamic.wait", made, 0, 4, 0x100000);
    unmap(made, 0);
    map("dynamic.flag1", made, 0, 4, 1);
    unmap(made, 0);
    release(made);
    made = buffer(20, USAGE_DYNAMIC, BIND_VB, CPU_WRITE);
    maps("vertex", made);
    release(made);
    made = buffer(64, USAGE_DEFAULT, BIND_CB, 0);
    maps("default", made);
    release(made);
    made = buffer(20, USAGE_STAGING, 0, CPU_WRITE);
    maps("staging.write", made);
    release(made);
    made = buffer(20, USAGE_STAGING, 0, CPU_READ);
    maps("staging.read", made);
    release(made);
    made = texture(&PLAIN);
    maps("texture", made);
    release(made);
    for (i = 0; i < sizeof STAGING / sizeof STAGING[0]; i++) {
        made = texture(&STAGING[i]);
        put_value("format", STAGING[i].format);
        put_value("width", STAGING[i].width);
        put_value("height", STAGING[i].height);
        done();
        for (sub = 0; sub <= STAGING[i].mips * STAGING[i].array; sub++) {
            DWORD type = STAGING[i].usage == USAGE_DYNAMIC ? 4 : (STAGING[i].cpu & CPU_READ) != 0 ? 1 : 2;
            if (map(" map", made, sub, type, 0) == 0) {
                unmap(made, sub);
            }
        }
        release(made);
    }
}

/* `resource` の番 `sub` を staging へ写し、画素を行ごとに `row` バイト書く。 */
static void show(const char *name, void *resource, const TEXTURE2 *desc, DWORD row, DWORD rows) {
    TEXTURE2 copy = *desc;
    MAPPED mapped;
    void *read;
    DWORD sub, x, y;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.misc = 0;
    copy.cpu = CPU_READ;
    read = texture(&copy);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, resource);
    for (sub = 0; sub < desc->mips * desc->array; sub++) {
        DWORD answer = CTX(MAP_CALL, CONTEXT2_MAP)(context, read, sub, 1, 0, &mapped);
        put(name);
        put_value("sub", sub);
        put_value("hr", answer);
        for (y = 0; answer == 0 && y < rows; y++) {
            for (x = 0; x < row; x += 4) {
                put(x == 0 ? " | " : " ");
                put_hex(*(DWORD *)((unsigned char *)mapped.data + y * mapped.row + x));
            }
        }
        done();
        unmap(read, sub);
    }
    release(read);
}

static void copies(void) {
    static const TEXTURE2 SMALL = {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0}, MANY = {4, 4, 1, 2, 0x1C, 1, 0, 0, BIND_SRV, 0, 0};
    static const TEXTURE2 STAGE = {4, 4, 1, 1, 0x1C, 1, 0, 3, 0, CPU_WRITE, 0}, OTHER = {4, 4, 1, 1, 0x1D, 1, 0, 0, BIND_SRV, 0, 0};
    static const TEXTURE2 FLOAT = {4, 4, 1, 1, 0x29, 1, 0, 0, BIND_SRV, 0, 0}, WIDE = {8, 8, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0};
    static const TEXTURE2 BLOCKS = {8, 8, 1, 1, 0x47, 1, 0, 0, BIND_SRV, 0, 0};
    static const BOX PART = {1, 1, 0, 3, 3, 1}, EMPTY = {1, 1, 0, 1, 3, 1}, REVERSED = {3, 1, 0, 1, 3, 1}, BLOCK = {4, 0, 0, 8, 4, 1};
    void *small = texture(&SMALL), *many = texture(&MANY), *stage = texture(&STAGE), *other = texture(&OTHER), *real = texture(&FLOAT), *wide = texture(&WIDE), *blocks = texture(&BLOCKS);
    MAPPED mapped;
    DWORD x, y;
    show("new", small, &SMALL, 16, 4);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 0, NULL, source, 16, 64);
    show("update", small, &SMALL, 16, 4);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 0, &PART, source + 64, 12, 0);
    show("update.part", small, &SMALL, 16, 4);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 0, &EMPTY, source, 16, 64);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 0, &REVERSED, source, 16, 64);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 1, NULL, source, 16, 64);
    show("update.nothing", small, &SMALL, 16, 4);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, small, 0, NULL, source + 128, 0, 0);
    show("update.pitch0", small, &SMALL, 16, 4);
    CTX(MAP_CALL, CONTEXT2_MAP)(context, stage, 0, 2, 0, &mapped);
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 16; x++) {
            ((unsigned char *)mapped.data)[y * mapped.row + x] = source[256 + y * 16 + x];
        }
    }
    unmap(stage, 0);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, many, 1, 0, 0, 0, stage, 0, NULL);
    show("region.array", many, &MANY, 16, 4);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, many, 0, 1, 2, 0, stage, 0, &PART);
    show("region.part", many, &MANY, 16, 4);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, many, 0, 0, 0, 0, stage, 0, &EMPTY);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, many, 0, 0, 0, 0, stage, 1, NULL);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, many, 2, 0, 0, 0, stage, 0, NULL);
    show("region.nothing", many, &MANY, 16, 4);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, other, 0, 0, 0, 0, stage, 0, NULL);
    show("region.srgb", other, &OTHER, 16, 4);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, real, 0, 0, 0, 0, stage, 0, NULL);
    show("region.float", real, &FLOAT, 16, 4);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, wide, stage);
    show("copy.larger", wide, &WIDE, 32, 8);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, small, small);
    CTX(REGION_CALL, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, small, 0, 2, 0, 0, small, 0, &PART);
    show("region.itself", small, &SMALL, 16, 4);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, blocks, 0, NULL, source, 16, 32);
    show("update.blocks", blocks, &BLOCKS, 16, 2);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, blocks, 0, &BLOCK, source + 512, 8, 8);
    show("update.block", blocks, &BLOCKS, 16, 2);
    release(small);
    release(many);
    release(stage);
    release(other);
    release(real);
    release(wide);
    release(blocks);
}

static void clears(void) {
    /* 形・画素のバイト。 */
    static const DWORD FORMATS[][2] = {{0x1C, 4}, {0x1D, 4}, {0x57, 4}, {0x29, 4}, {0x0A, 8}, {0x02, 16}, {0x18, 4}, {0x3D, 4}, {0x41, 4}, {0x38, 4}, {0x1F, 4}, {0x1E, 4}, {0x55, 4}};
    static const DWORD COLORS[][4] = {
        {0, 0, 0, 0x3CA0A0A1}, {0x3F800000, 0x3F000000, 0x3E800000, 0x3F400000}, {0xBF800000, 0x40000000, 0x3B008081, 0x3B008080},
        {0x7FC00000, 0x7F800000, 0xFF800000, 0x3E99999A}, {0x3DCCCCCD, 0x3E4CCCCD, 0x3ECCCCCD, 0x3F4CCCCD}, {0x3F7F0000, 0x3F7F7F80, 0x3F7E8000, 0x00000001},
    };
    static const DWORD DEPTHS[][2] = {{0x14, 0x15}, {0x2D, 0x2E}, {0x28, 0x29}, {0x37, 0x38}};
    static const DWORD VALUES[] = {0x3F800000, 0, 0x3F000000, 0x3DCCCCCD, 0xBF800000, 0x40000000, 0x7FC00000, 0x33800000, 0x34000000};
    DWORD i, k;
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        TEXTURE2 desc = {4, 1, 1, 1, FORMATS[i][0], 1, 0, 0, BIND_RTV, 0, 0};
        void *made = texture(&desc), *view = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, NULL, &view);
        put_value("format", desc.format);
        done();
        for (k = 0; k < sizeof COLORS / sizeof COLORS[0]; k++) {
            CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, COLORS[k]);
            show(" clear", made, &desc, FORMATS[i][1], 1);
        }
        release(view);
        release(made);
    }
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        TEXTURE2 desc = {2, 1, 1, 1, DEPTHS[i][0], 1, 0, 0, BIND_DSV, 0, 0};
        void *made = texture(&desc), *view = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, made, NULL, &view);
        put_value("depth", desc.format);
        done();
        for (k = 0; k < sizeof VALUES / sizeof VALUES[0]; k++) {
            CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, view, 3, VALUES[k], 0xA5);
            show(" clear", made, &desc, desc.format == 0x14 ? 8 : 4, 1);
        }
        CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, view, 1, 0x3F800000, 0x11);
        show(" depth", made, &desc, desc.format == 0x14 ? 8 : 4, 1);
        CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, view, 2, 0, 0x22);
        show(" stencil", made, &desc, desc.format == 0x14 ? 8 : 4, 1);
        CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, view, 0, 0, 0x33);
        show(" none", made, &desc, desc.format == 0x14 ? 8 : 4, 1);
        release(view);
        release(made);
    }
}

static void binds(void) {
    static const TEXTURE2 TARGET = {64, 48, 1, 1, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0}, DEPTH = {64, 48, 1, 1, 0x14, 1, 0, 0, BIND_DSV, 0, 0};
    static const TEXTURE2 SMALL = {32, 32, 1, 1, 0x14, 1, 0, 0, BIND_DSV, 0, 0};
    static const DWORD STAGES[][2] = {{CONTEXT2_VS_SET_SHADER_RESOURCES, CONTEXT2_VS_GET_SHADER_RESOURCES}, {CONTEXT2_PS_SET_SHADER_RESOURCES, CONTEXT2_PS_GET_SHADER_RESOURCES}, {CONTEXT2_GS_SET_SHADER_RESOURCES, CONTEXT2_GS_GET_SHADER_RESOURCES}};
    static const DWORD VIEWPORTS[2][6] = {{0, 0, 0x42800000, 0x42400000, 0, 0x3F800000}, {0x3F800000, 0x40000000, 0x40400000, 0x40800000, 0, 0x3F000000}};
    static const LONG RECTS[2][4] = {{0, 0, 64, 48}, {5, 6, 1, 2}};
    static const DWORD FACTOR[4] = {0x3F000000, 0x3E800000, 0x3F800000, 0};
    static DWORD blend[66];
    void *target = texture(&TARGET), *depth = texture(&DEPTH), *small = texture(&SMALL);
    void *rtv = NULL, *srv = NULL, *dsv = NULL, *tiny = NULL, *state = NULL, *got = (void *)0x11, *other = (void *)0x11;
    void *many[32];
    DWORD values[40], i, words = 0;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, target, NULL, &rtv);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, target, NULL, &srv);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, depth, NULL, &dsv);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, small, NULL, &tiny);
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, &other);
    put("targets.none");
    put_value("target", (DWORD)got);
    put_value("depth", (DWORD)other);
    done();
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, dsv);
    put("targets.set");
    put_value("target", count(rtv));
    put_value("depth", count(dsv));
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, &other);
    put_value("same", got == rtv);
    put_value("depth.same", other == dsv);
    put_value("target", count(rtv));
    release(got);
    release(other);
    done();
    for (i = 0; i < 3; i++) {
        CTX(SLOTS_CALL, STAGES[i][0])(context, 0, 1, &srv);
        got = (void *)0x11;
        CTX(SLOTS_CALL, STAGES[i][1])(context, 0, 1, &got);
        put("srv.while_target");
        put_value("null", got == NULL);
        done();
        if (got != NULL) {
            release(got);
        }
    }
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, &other);
    put("targets.clear");
    put_value("target", (DWORD)got);
    put_value("depth", (DWORD)other);
    done();
    for (i = 0; i < 3; i++) {
        CTX(SLOTS_CALL, STAGES[i][0])(context, 3, 1, &srv);
        got = (void *)0x11;
        CTX(SLOTS_CALL, STAGES[i][1])(context, 3, 1, &got);
        put("srv.set");
        put_value("same", got == srv);
        put_value("count", count(srv));
        done();
        release(got);
    }
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, NULL);
    for (i = 0; i < 3; i++) {
        got = (void *)0x11;
        CTX(SLOTS_CALL, STAGES[i][1])(context, 3, 1, &got);
        put("srv.after_target");
        put_value("null", got == NULL);
        done();
        if (got != NULL) {
            release(got);
        }
    }
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, tiny);
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, &other);
    put("targets.mismatch");
    put_value("target", got == rtv);
    put_value("depth", other == tiny);
    done();
    if (got != NULL) {
        release(got);
    }
    if (other != NULL) {
        release(other);
    }
    for (i = 0; i < 32; i++) {
        many[i] = NULL;
    }
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 32, many);
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &words, NULL);
    line("viewports.none", words);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 2, VIEWPORTS);
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &words, NULL);
    line("viewports", words);
    fill(values, sizeof values, 0xCC);
    words = 3;
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &words, values);
    put_value("viewports.three", words);
    put_words(values, 19);
    done();
    fill(values, sizeof values, 0xCC);
    words = 1;
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &words, values);
    put_value("viewports.one", words);
    put_words(values, 7);
    done();
    CTX(RECTS_CALL, CONTEXT2_RS_SET_SCISSOR_RECTS)(context, 2, RECTS);
    fill(values, sizeof values, 0xCC);
    words = 3;
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_SCISSOR_RECTS)(context, &words, values);
    put_value("scissors", words);
    put_words(values, 13);
    done();
    CTX(BLEND_TAKE, CONTEXT2_OM_GET_BLEND_STATE)(context, &got, values, values + 4);
    put_value("blend.none", (DWORD)got);
    put_words(values, 5);
    done();
    for (i = 0; i < 8; i++) {
        blend[3 + i * 8] = blend[6 + i * 8] = 2;
        blend[4 + i * 8] = blend[5 + i * 8] = blend[7 + i * 8] = blend[8 + i * 8] = 1;
    }
    SLOT(MAKE, device, DEVICE3_CREATE_BLEND_STATE)(device, blend, &state);
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, state, FACTOR, 0x1234);
    CTX(BLEND_TAKE, CONTEXT2_OM_GET_BLEND_STATE)(context, &got, values, values + 4);
    put_value("blend.same", got == state);
    put_value("count", count(state));
    put_words(values, 5);
    done();
    release(got);
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, state, NULL, 0xFFFFFFFF);
    CTX(BLEND_TAKE, CONTEXT2_OM_GET_BLEND_STATE)(context, NULL, values, values + 4);
    put("blend.null_factor");
    put_words(values, 5);
    done();
    CTX(DEPTH_TAKE, CONTEXT2_OM_GET_DEPTH_STENCIL_STATE)(context, &got, values);
    put_value("depth.none", (DWORD)got);
    put_words(values, 1);
    done();
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, NULL, 0x1FF);
    CTX(DEPTH_TAKE, CONTEXT2_OM_GET_DEPTH_STENCIL_STATE)(context, &got, values);
    put_value("depth.null", (DWORD)got);
    put_words(values, 1);
    done();
    put_value("released.state", SLOT(COUNT, state, RELEASE)(state));
    CTX(BLEND_TAKE, CONTEXT2_OM_GET_BLEND_STATE)(context, &got, values, values + 4);
    put_value("blend.after_release.same", got == state);
    put_value("count", got == NULL ? 0 : SLOT(COUNT, got, RELEASE)(got));
    done();
    put_value("released.target", SLOT(COUNT, rtv, RELEASE)(rtv));
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, NULL);
    put_value("target.after_release.same", got == rtv);
    put_value("count", got == NULL ? 0 : SLOT(COUNT, got, RELEASE)(got));
    put_value("device", count(device));
    done();
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, &other);
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &words, NULL);
    put_value("clear_state.target", (DWORD)got);
    put_value("depth", (DWORD)other);
    put_value("viewports", words);
    put_value("device", count(device));
    done();
    release(srv);
    release(dsv);
    release(tiny);
    release(target);
    release(depth);
    release(small);
    CTX(PLAIN_CALL, CONTEXT2_FLUSH)(context);
    put_value("device.after", count(device));
    done();
}

static void query(const char *name, DWORD type, DWORD size) {
    DWORD desc[2] = {type, 0}, data[24], answer, i;
    void *made = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, desc, &made);
    put(name);
    fill(data, sizeof data, 0xCC);
    put_value("never", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data, size, 0));
    put_value("null", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, NULL, 0, 0));
    if (type != 0 && type != 2) {
        CTX(ONE_CALL, CONTEXT2_BEGIN)(context, made);
        put_value("open", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data, size, 0));
    }
    CTX(ONE_CALL, CONTEXT2_END)(context, made);
    CTX(PLAIN_CALL, CONTEXT2_FLUSH)(context);
    do {
        answer = CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, NULL, 0, 0);
    } while (answer == 1);
    put_value("ended", answer);
    answer = CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data, size, 0);
    put_value("read", answer);
    put_value("again", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data, size, 1));
    put_value("small", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data + 12, size - 1, 0));
    put_value("large", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data + 12, size + 1, 0));
    put_value("flag2", CTX(DATA_CALL, CONTEXT2_GET_DATA)(context, made, data, size, 2));
    if (type == 2) {
        put_value("any", (data[0] | data[1]) != 0);
    } else if (type == 3) {
        put_value("frequency.any", (data[0] | data[1]) != 0);
        put_value("disjoint", data[2]);
        put_value("tail", data[3]);
    } else {
        for (i = 0; i < size / 4 + 1; i++) {
            put(" ");
            put_hex(data[i]);
        }
    }
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    done();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11use: start\r\n");
    for (i = 0; i < sizeof source; i++) {
        source[i] = (unsigned char)(i * 7 + (i >> 8) * 13 + 1);
    }
    SetLastError(1234u);
    open_device();
    put("opened\r\n");
    SetLastError(1234u);
    mapping();
    copies();
    clears();
    binds();
    query("event", 0, 4);
    query("occlusion", 1, 8);
    query("timestamp", 2, 8);
    query("disjoint", 3, 16);
    query("statistics", 4, 88);
    query("predicate", 5, 4);
    line("error", GetLastError());
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\nd3d11use: end\r\n");
    ExitProcess(42);
}
