/*
 * Direct3D 11 の 1D のテクスチャ: 作る答えと説明、四つの見え方、初めの中身、写しと読み出し。
 *
 * - 幅・段・枚・形・使い方・結び先・その他の旗の、受ける組と誤った組。
 * - 説明を渡さない見え方と、段と枚を選んだ見え方。
 * - 初めの中身の、段と枚ごとの読み出しと、一部の写し。
 * - 全ての形について、作れるか。
 */
#include "d3d11.h"

typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef void(WINAPI *COPY_PART)(void *context, void *to, DWORD to_sub, DWORD x, DWORD y, DWORD z, void *from, DWORD from_sub, const DWORD *box);
typedef void(WINAPI *UPDATE)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);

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

/* 見え方を作り、答えと、できたら説明の語を書く。前もって入れた印の残った語は書かない語。 */
static void view(void *of, DWORD role, const DWORD *desc) {
    void *made = (void *)0x11;
    DWORD words[6], i;
    DWORD answer = SLOT(MAKE_VIEW, device, MAKES[role])(device, of, desc, &made);
    put(" ");
    put(ROLES[role]);
    if (desc != NULL) {
        put_words(desc, role == 0 || role == 3 ? 6 : 5);
    }
    put_value("hr", answer);
    if (answer == 0) {
        for (i = 0; i < 6; i++) {
            words[i] = 0x11;
        }
        SLOT(DESC, made, VIEW_DESC)(made, words);
        put_words(words, 6);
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
    static const DWORD PART[6] = {1, 0, 0, 3, 1, 1}, TALL[6] = {0, 0, 0, 1, 2, 1}, EMPTY[6] = {2, 0, 0, 2, 1, 1};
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
    CTX(COPY_PART, CONTEXT2_COPY_SUBRESOURCE_REGION)(context, back, 0, 4, 0, 0, full, 0, TALL);
    read("region", back, 5, 3, 2);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
    drop(full);
    drop(back);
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
    put_value("null.bad", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, DESCS[5], NULL, NULL));
    done();
    given();
    contents();
    formats();
    put("\r\nd3d11lines: end\r\n");
    ExitProcess(42);
}
