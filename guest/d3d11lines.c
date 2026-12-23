/*
 * Direct3D 11 の 1D のテクスチャ: 作る答えと説明、四つの見え方、初めの中身、写しと読み出し。
 *
 * - 幅・段・枚・形・使い方・結び先・その他の旗の、受ける組と誤った組。
 * - 説明を渡さない見え方と、段と枚を選んだ見え方。
 * - 初めの中身の、段と枚ごとの読み出しと、一部の写し。
 * - 答えるインターフェイスと、段と枚を選んだ塗りつぶしと、二つの描く先の組。
 * - 全ての形について、作れるか。
 */
#include "d3d11.h"

typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef void(WINAPI *COPY_PART)(void *context, void *to, DWORD to_sub, DWORD x, DWORD y, DWORD z, void *from, DWORD from_sub, const DWORD *box);
typedef void(WINAPI *UPDATE)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *CLEAR)(void *context, void *view, const DWORD *color);

#define CTX(type, slot) SLOT(type, context, slot)

/* 幅・段・枚・形・使い方・結び先・CPU・その他。 */
static const DWORD DESCS[][8] = {
    {16, 1, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {16, 0, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {16, 5, 3, 0x1C, 0, BIND_SRV | BIND_RTV | BIND_UAV, 0, 0},
    {16, 6, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {16384, 1, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {16385, 1, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {0, 1, 1, 0x1C, 0, BIND_SRV, 0, 0},
    {4, 1, 0, 0x1C, 0, BIND_SRV, 0, 0},
    {4, 1, 2048, 0x1C, 0, BIND_SRV, 0, 0},
    {4, 1, 2049, 0x1C, 0, BIND_SRV, 0, 0},
    {5, 0, 2, 0x1C, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS},
    {5, 0, 2, 0x1C, 0, BIND_SRV, 0, MISC_MIPS},
    {4, 1, 6, 0x1C, 0, BIND_SRV, 0, MISC_CUBE},
    {4, 1, 1, 0x47, 0, BIND_SRV, 0, 0},
    {4, 1, 1, 0x2D, 0, BIND_DSV, 0, 0},
    {4, 2, 2, 0x13, 0, BIND_DSV | BIND_SRV, 0, 0},
    {4, 1, 1, 0x1C, 0, BIND_DSV, 0, 0},
    {4, 1, 1, 0x1C, 0, BIND_VB, 0, 0},
    {4, 1, 1, 0x1C, 0, 0, 0, 0},
    {4, 1, 1, 0x1C, 1, BIND_SRV, 0, 0},
    {4, 1, 1, 0x1C, 2, BIND_SRV, CPU_WRITE, 0},
    {4, 2, 1, 0x1C, 2, BIND_SRV, CPU_WRITE, 0},
    {4, 1, 2, 0x1C, 2, BIND_SRV, CPU_WRITE, 0},
    {4, 2, 2, 0x1C, 3, 0, CPU_READ | CPU_WRITE, 0},
    {4, 1, 1, 0x1C, 3, BIND_SRV, CPU_READ, 0},
    {4, 1, 1, 0x1B, 0, BIND_SRV | BIND_RTV, 0, 0},
    {4, 1, 1, 0, 0, BIND_SRV, 0, 0},
    {4, 1, 1, 0x100, 0, BIND_SRV, 0, 0},
};

static const DWORD MAKES[] = {DEVICE3_CREATE_SHADER_RESOURCE_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW};
static const char *const ROLES[] = {"srv", "uav", "rtv", "dsv"};

static void drop(void *made) {
    if (made != NULL) {
        SLOT(COUNT, made, RELEASE)(made);
    }
}

static void *ribbon(const char *name, const DWORD *desc, const INITIAL *data) {
    DWORD got[9], i, type = 0xCCCCCCCC;
    void *made = (void *)0x11;
    DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, desc, data, &made);
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    for (i = 0; i < 9; i++) {
        got[i] = 0x11;
    }
    SLOT(DESC, made, RESOURCE_DESC)(made, got);
    put_words(got, 9);
    SLOT(DESC, made, RESOURCE_TYPE)(made, &type);
    put_value("type", type);
    done();
    return made;
}

/* 見え方を作り、答えと、できたら説明の語を書く。次元の使わない語は、装置が決まった値を書かないので、書き出さない。 */
static void view(void *of, DWORD role, const DWORD *desc) {
    void *made = (void *)0x11;
    DWORD words[6];
    DWORD answer = SLOT(MAKE_VIEW, device, MAKES[role])(device, of, desc, &made);
    put(" ");
    put(ROLES[role]);
    if (desc != NULL) {
        put_words(desc, role == 0 || role == 3 ? 6 : 5);
    }
    put_value("hr", answer);
    if (answer == 0) {
        SLOT(DESC, made, VIEW_DESC)(made, words);
        put_words(words, role == 0 ? (words[1] == 2 ? 4 : 6) : role == 3 ? (words[1] == 1 ? 4 : 6) : words[1] == 2 ? 3 : 5);
        drop(made);
    }
    done();
}

static void given(void) {
    static const DWORD COLOUR[8] = {16, 5, 3, 0x1C, 0, BIND_SRV | BIND_RTV | BIND_UAV, 0, 0};
    static const DWORD DEPTH[8] = {16, 5, 3, 0x13, 0, BIND_SRV | BIND_DSV, 0, 0};
    static const DWORD SRVS[][6] = {
        {0x1C, 2, 0, 5, 0, 0}, {0x1C, 2, 1, 0xFFFFFFFF, 0, 0}, {0x1C, 2, 5, 1, 0, 0}, {0x1C, 2, 0, 0, 0, 0}, {0, 2, 0, 1, 0, 0},
        {0x1C, 3, 0, 5, 0, 3}, {0x1C, 3, 1, 2, 1, 0xFFFFFFFF}, {0x1C, 3, 0, 1, 1, 3}, {0x1C, 3, 0, 1, 3, 1}, {0x1C, 4, 0, 1, 0, 0},
        {0x1C, 5, 0, 1, 0, 1}, {0x1C, 1, 0, 1, 0, 0}, {0x1D, 2, 0, 1, 0, 0},
    };
    static const DWORD TARGETS[][5] = {
        {0x1C, 2, 0, 0, 0}, {0x1C, 2, 4, 0, 0}, {0x1C, 2, 5, 0, 0}, {0x1C, 3, 0, 0, 3}, {0x1C, 3, 2, 1, 0xFFFFFFFF}, {0x1C, 3, 0, 1, 3}, {0x1C, 3, 0, 0, 0},
        {0x1C, 4, 0, 0, 0}, {0, 2, 1, 0, 0},
    };
    static const DWORD DEPTHS[][6] = {
        {0x14, 1, 0, 0, 0, 0}, {0x14, 1, 1, 4, 0, 0}, {0x14, 1, 0, 5, 0, 0}, {0x14, 2, 0, 0, 0, 3}, {0x14, 2, 3, 2, 1, 0xFFFFFFFF}, {0x14, 2, 0, 0, 2, 2}, {0x14, 3, 0, 0, 0, 0},
    };
    DWORD i;
    void *made = ribbon("given.colour", COLOUR, NULL);
    for (i = 0; i < sizeof SRVS / sizeof SRVS[0]; i++) {
        view(made, 0, SRVS[i]);
    }
    for (i = 0; i < sizeof TARGETS / sizeof TARGETS[0]; i++) {
        view(made, 1, TARGETS[i]);
        view(made, 2, TARGETS[i]);
    }
    drop(made);
    made = ribbon("given.depth", DEPTH, NULL);
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        view(made, 3, DEPTHS[i]);
    }
    drop(made);
}

/* 読み出しの面 `from` の全ての番を書く。 */
static void read(const char *name, void *from, DWORD width, DWORD mips, DWORD array) {
    DWORD slice, mip;
    for (slice = 0; slice < array; slice++) {
        for (mip = 0; mip < mips; mip++) {
            DWORD got[3] = {0, 0xCCCCCCCC, 0xCCCCCCCC}, wide = width >> mip;
            DWORD answer = CTX(MAP, CONTEXT2_MAP)(context, from, slice * mips + mip, 1, 0, got);
            put(name);
            put_value("map", answer);
            if (answer == 0) {
                put_value("row", got[1]);
                put_value("slice", got[2]);
                put_words((const DWORD *)got[0], wide == 0 ? 1 : wide);
                CTX(UNMAP, CONTEXT2_UNMAP)(context, from, slice * mips + mip);
            }
            done();
        }
    }
}

static void contents(void) {
    static const DWORD FULL[8] = {5, 3, 2, 0x1C, 0, BIND_SRV, 0, 0}, BACK[8] = {5, 3, 2, 0x1C, 3, 0, CPU_READ, 0};
    static const DWORD PART[6] = {1, 0, 0, 3, 1, 1}, EMPTY[6] = {2, 0, 0, 2, 1, 1};
    static DWORD texels[6][8];
    INITIAL data[6];
    void *full, *back;
    DWORD i, k;
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 8; k++) {
            texels[i][k] = 0xA0000000 | i << 8 | k;
        }
        data[i].memory = texels[i];
        data[i].pitch = 0;
        data[i].slice = 0;
    }
    full = ribbon("contents.full", FULL, data);
    back = ribbon("contents.back", BACK, NULL);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, back, full);
    read("copied", back, 5, 3, 2);
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, full, 0, PART, texels[5], 0, 0);
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, full, 4, NULL, texels[0], 0, 0);
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, full, 3, EMPTY, texels[0], 0, 0);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, back, full);
    read("updated", back, 5, 3, 2);
    CTX(COPY_PART, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, back, 3, 2, 0, 0, full, 0, PART);
    CTX(COPY_PART, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, back, 1, 0, 0, 0, full, 4, NULL);
    read("region", back, 5, 3, 2);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
    drop(full);
    drop(back);
}

/* 答えるインターフェイスと、主な面と同じ番地か。 */
static void kinds(const char *name, const DWORD *desc) {
    static const struct {
        const char *name;
        IID iid;
    } IIDS[] = {
        {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
        {"child", {0x1841E5C8, 0x16B0, 0x489B, {0xBC, 0xC8, 0x44, 0xCF, 0xB0, 0xD5, 0xDE, 0xAE}}},
        {"resource", {0xDC8E63F3, 0xD12B, 0x4952, {0xB4, 0x7B, 0x5E, 0x45, 0x02, 0x6A, 0x86, 0x2D}}},
        {"buffer", {0x48570B85, 0xD1EE, 0x4FCD, {0xA2, 0x50, 0xEB, 0x35, 0x07, 0x22, 0xB0, 0x37}}},
        {"texture1d", {0xF8FB5C27, 0xC6B3, 0x4F75, {0xA4, 0xC8, 0x43, 0x9A, 0xF2, 0xEF, 0x56, 0x4C}}},
        {"texture2d", {0x6F15AAF2, 0xD208, 0x4E89, {0x9A, 0xB4, 0x48, 0x95, 0x35, 0xD3, 0x4F, 0x9C}}},
        {"dxgi_object", {0xAEC22FB8, 0x76F3, 0x4639, {0x9B, 0xE0, 0x28, 0xEB, 0x43, 0xA6, 0x7A, 0x2E}}},
        {"dxgi_resource", {0x035F3AB4, 0x482E, 0x4E50, {0xB4, 0x1F, 0x8A, 0x7F, 0x8B, 0xD8, 0x96, 0x0B}}},
        {"dxgi_resource1", {0x30961379, 0x4609, 0x4A41, {0x99, 0x8E, 0x54, 0xFE, 0x56, 0x7E, 0xE0, 0xC1}}},
        {"dxgi_surface", {0xCAFCB56C, 0x6AC3, 0x4889, {0xBF, 0x47, 0x9E, 0x23, 0xBB, 0xD2, 0x60, 0xEC}}},
        {"dxgi_surface1", {0x4AE63092, 0x6327, 0x4C1B, {0x80, 0xAE, 0xBF, 0xE1, 0x2E, 0xA3, 0x2B, 0x86}}},
        {"dxgi_surface2", {0xABA496DD, 0xB617, 0x4CB8, {0xA8, 0x66, 0xBC, 0x44, 0xD7, 0xEB, 0x1F, 0xA2}}},
    };
    void *made = ribbon(name, desc, NULL);
    DWORD i;
    for (i = 0; i < sizeof IIDS / sizeof IIDS[0]; i++) {
        void *face = NULL;
        put(" ");
        put(IIDS[i].name);
        put_value("hr", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IIDS[i].iid, &face));
        put_value("main", face == made);
        done();
        drop(face);
    }
    drop(made);
}

/* 段と枚を選んだ描く先の塗りつぶし。 */
static void clears(void) {
    static const DWORD FULL[8] = {5, 2, 3, 0x1C, 0, BIND_RTV, 0, 0}, BACK[8] = {5, 2, 3, 0x1C, 3, 0, CPU_READ, 0};
    static const DWORD VIEWS[][5] = {{0x1C, 3, 0, 1, 2}, {0x1C, 2, 1, 0, 0}, {0x1C, 3, 1, 2, 1}};
    static const DWORD COLORS[][4] = {{0x3F800000, 0, 0x3F000000, 0x3F800000}, {0, 0x3F800000, 0, 0x3E800000}, {0x3E800000, 0x3E800000, 0x3F800000, 0}};
    void *full = ribbon("clears.full", FULL, NULL), *back = ribbon("clears.back", BACK, NULL);
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *target = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, full, VIEWS[i], &target);
        CTX(CLEAR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, target, COLORS[i]);
        drop(target);
    }
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, back, full);
    read("cleared", back, 5, 2, 3);
    drop(full);
    drop(back);
}

/* 1D と、同じ幅の 2D・同じ枚数の 2D・同じ幅の 1D の、二つの描く先。 */
static void targets(void) {
    static const DWORD LINE[8] = {4, 1, 2, 0x1C, 0, BIND_RTV, 0, 0}, PLANE[11] = {4, 1, 1, 2, 0x1C, 1, 0, 0, BIND_RTV, 0, 0};
    static const DWORD ONE[5] = {0x1C, 2, 0, 0, 0}, BOTH[5] = {0x1C, 3, 0, 0, 2}, FLAT[5] = {0x1C, 4, 0, 0, 0}, STACK[5] = {0x1C, 5, 0, 0, 2};
    const DWORD *PAIRS[4][2] = {{ONE, FLAT}, {BOTH, STACK}, {ONE, ONE}, {BOTH, BOTH}};
    void *first = ribbon("targets.first", LINE, NULL), *second = ribbon("targets.second", LINE, NULL), *plane = NULL, *views[2], *got[2];
    DWORD i, k;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, PLANE, NULL, &plane);
    for (i = 0; i < 4; i++) {
        views[0] = NULL;
        views[1] = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, first, PAIRS[i][0], &views[0]);
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, i < 2 ? plane : second, PAIRS[i][1], &views[1]);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 2, views, NULL);
        got[0] = NULL;
        got[1] = NULL;
        CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 2, got, NULL);
        put_value("targets", i);
        for (k = 0; k < 2; k++) {
            put_value("made", views[k] != NULL);
            put_value("bound", got[k] != NULL && got[k] == views[k]);
            drop(got[k]);
        }
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop(views[0]);
        drop(views[1]);
    }
    drop(first);
    drop(second);
    drop(plane);
}

/* 形 0 から 132 までの、結び先ごとの、作れるかの並び。 */
static void formats(void) {
    static const DWORD BINDS[] = {0, BIND_SRV, BIND_RTV, BIND_DSV, BIND_UAV};
    DWORD bind, format;
    for (bind = 0; bind < 5; bind++) {
        put_value("formats", BINDS[bind]);
        put(" ");
        for (format = 0; format <= 132; format++) {
            DWORD desc[8] = {8, 1, 1, 0, 0, 0, 0, 0};
            void *made = NULL;
            desc[3] = format;
            desc[5] = BINDS[bind];
            put(SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, desc, NULL, &made) == 0 ? "1" : "0");
            drop(made);
        }
        done();
    }
}

/* 形 0 から 99 までの、結び先ごとの、2D と 3D のテクスチャを作れるかの並び。 */
static void solids(void) {
    static const DWORD BINDS[] = {0, BIND_SRV, BIND_RTV, BIND_DSV, BIND_UAV};
    DWORD i, format;
    for (i = 0; i < 10; i++) {
        put_value("solids", i / 5 + 2);
        put_value("bind", BINDS[i % 5]);
        put(" ");
        for (format = 0; format < 100; format++) {
            DWORD flat[11] = {8, 8, 1, 1, 0, 1, 0, 0, 0, 0, 0}, deep[9] = {8, 8, 8, 1, 0, 0, 0, 0, 0};
            void *made = NULL;
            flat[4] = format;
            deep[4] = format;
            flat[8] = deep[6] = BINDS[i % 5];
            put(SLOT(MAKE_DATA, device, i < 5 ? DEVICE3_CREATE_TEXTURE_2D : DEVICE3_CREATE_TEXTURE_3D)(device, i < 5 ? flat : deep, NULL, &made) == 0 ? "1" : "0");
            drop(made);
        }
        done();
    }
}

/* 仲間に順番の無い見え方の旗の無い形の 2D のテクスチャの、形 0 から 99 までの、順番の無い見え方と並べる見え方を作れるかの並び。 */
static void recast(void) {
    static const DWORD LONE[] = {0x17, 0x1B, 0x21, 0x27, 0x5A, 0x5C};
    static const DWORD FORMATS[] = {0x01, 0x05, 0x09, 0x0F, 0x13, 0x17, 0x1B, 0x1C, 0x1D, 0x21, 0x27, 0x2C, 0x30, 0x35, 0x3C, 0x57, 0x58, 0x59, 0x5A, 0x5B, 0x5C};
    DWORD i, role, format;
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        DWORD desc[11] = {8, 8, 1, 1, 0, 1, 0, 0, BIND_UAV | BIND_SRV, 0, 0};
        void *made = NULL;
        desc[4] = FORMATS[i];
        put_value("recast", FORMATS[i]);
        put_value("made", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &made));
        for (role = 0; made != NULL && role < 2; role++) {
            put(" ");
            for (format = 0; format < 100; format++) {
                DWORD view[5] = {0, 4, 0, 1, 0};
                void *seen = NULL;
                view[0] = format;
                put(SLOT(MAKE_VIEW, device, role == 0 ? DEVICE3_CREATE_UNORDERED_ACCESS_VIEW : DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, view, &seen) == 0 ? "1" : "0");
                drop(seen);
            }
        }
        done();
        drop(made);
    }
    for (i = 0; i < 2 * (sizeof LONE / sizeof LONE[0]); i++) {
        DWORD line[8] = {8, 1, 1, 0, 0, BIND_UAV, 0, 0}, deep[9] = {8, 8, 8, 1, 0, 0, BIND_UAV, 0, 0}, kind = i & 1;
        void *made = NULL;
        line[3] = LONE[i >> 1];
        deep[4] = LONE[i >> 1];
        put_value("recast", LONE[i >> 1]);
        put_value("deep", kind);
        put_value("made", SLOT(MAKE_DATA, device, kind == 0 ? DEVICE3_CREATE_TEXTURE_1D : DEVICE3_CREATE_TEXTURE_3D)(device, kind == 0 ? line : deep, NULL, &made));
        put(" ");
        for (format = 0; made != NULL && format < 100; format++) {
            DWORD view[5] = {0, 0, 0, 0, 1};
            void *seen = NULL;
            view[0] = format;
            view[1] = kind == 0 ? 2 : 8;
            put(SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, made, view, &seen) == 0 ? "1" : "0");
            drop(seen);
        }
        done();
        drop(made);
    }
}

void entry(void) {
    DWORD i, role;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11lines: start\r\n");
    open_device();
    for (i = 0; i < sizeof DESCS / sizeof DESCS[0]; i++) {
        void *made = ribbon("line", DESCS[i], NULL);
        for (role = 0; made != NULL && role < 4; role++) {
            view(made, role, NULL);
        }
        drop(made);
    }
    put_value("null", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, DESCS[0], NULL, NULL));
    {
        void *made = (void *)0x11;
        put_value("null.desc", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, NULL, NULL, &made));
        put_value("out", (DWORD)made);
    }
    put_value("null.bad", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, DESCS[5], NULL, NULL));
    done();
    given();
    kinds("kinds.one", DESCS[0]);
    kinds("kinds.many", DESCS[2]);
    contents();
    clears();
    targets();
    formats();
    solids();
    recast();
    put("\r\nd3d11lines: end\r\n");
    ExitProcess(42);
}
