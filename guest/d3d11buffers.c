/*
 * Direct3D 11 の、バッファの見え方: 形のある・生の・構造の並びのバッファの、シェーダ・順番の無い・描く先の見え方。
 *
 * - 全ての形について、作れるか。
 * - 範囲・旗・次元・形の組の答えと、GetDesc の書く語。
 * - 説明を渡さないとき。
 * - 重なる見え方の結び付けと、範囲を選んだ描く先の塗りつぶし。
 * - 二つの描く先の要素の数の組。
 */
#include "d3d11.h"

typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *UAV_CALL)(void *context, DWORD first, DWORD many, void **views, const DWORD *counts);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *CLEAR)(void *context, void *view, const DWORD *color);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);

#define CTX(type, slot) SLOT(type, context, slot)
enum { MISC_RAW = 0x20, MISC_STRUCTURED = 0x40 };
enum { SRV, UAV, RTV };

static const DWORD MAKES[] = {DEVICE3_CREATE_SHADER_RESOURCE_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW};
static const char *const ROLES[] = {"srv", "uav", "rtv"};

static void *buffer(const char *name, DWORD size, DWORD bind, DWORD misc, DWORD stride) {
    DWORD desc[6];
    void *made = NULL;
    desc[0] = size;
    desc[1] = USAGE_DEFAULT;
    desc[2] = bind;
    desc[3] = 0;
    desc[4] = misc;
    desc[5] = stride;
    put(name);
    put_value("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made));
    done();
    return made;
}

/* 見え方を一つ作り、答えと、できたら説明の語を書く。次元の使わない語は、装置が決まった値を書かないので、書き出さない。 */
static void *view(const char *name, void *of, DWORD role, const DWORD *desc) {
    void *made = (void *)0x11;
    DWORD words[6];
    DWORD answer = SLOT(MAKE_VIEW, device, MAKES[role])(device, of, desc, &made);
    put(name);
    put(".");
    put(ROLES[role]);
    if (desc != NULL) {
        put_words(desc, role == RTV ? 4 : 5);
    }
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    SLOT(DESC, made, VIEW_DESC)(made, words);
    put_words(words, role == UAV || words[1] == 11 ? 5 : 4);
    done();
    return made;
}

static void drop_view(void *made) {
    if (made != NULL) {
        SLOT(COUNT, made, RELEASE)(made);
    }
}

/* 形 0 から 120 までの、要素一つの見え方が作れるかを、1 と 0 の並びで書く。 */
static void formats(const char *name, void *of) {
    DWORD role, format, first;
    for (role = 0; role < 3; role++) {
        for (first = 0; first < 2; first++) {
            put(name);
            put(".formats.");
            put(ROLES[role]);
            put(first == 0 ? ".first " : ".second ");
            for (format = 0; format <= 120; format++) {
                DWORD desc[6];
                void *made = NULL;
                if (format == 67) {
                    put("-"); /* DXGI_FORMAT_R9G9B9E5_SHAREDEXP は、装置が落ちる */
                    continue;
                }
                desc[0] = format;
                desc[1] = 1;
                desc[2] = first;
                desc[3] = 1;
                desc[4] = 0;
                desc[5] = 0;
                put(SLOT(MAKE_VIEW, device, MAKES[role])(device, of, desc, &made) == 0 ? "1" : "0");
                drop_view(made);
            }
            done();
        }
    }
}

/* 一つのバッファの、形・次元・範囲・旗の組。 */
static void shapes(const char *name, void *of) {
    static const DWORD FORMATS[] = {0, 28, 39, 41, 42, 2, 6};
    static const DWORD PARTS[][3] = {{0, 1, 0}, {0, 0, 0}, {1, 3, 0}, {0, 4, 0}, {0, 8, 0}, {3, 1, 0}, {0, 16, 0}, {0, 17, 0}, {15, 1, 0}, {16, 1, 0}, {0, 0xFFFFFFFF, 0}, {0xFFFFFFFF, 1, 0}, {0, 4, 1}, {4, 12, 1}, {2, 4, 1}, {0, 3, 1}, {0, 4, 2}, {0, 4, 3}, {0, 4, 4}, {0, 4, 6}};
    DWORD role, format, part, dimension;
    for (role = 0; role < 3; role++) {
        drop_view(view(name, of, role, NULL));
        for (dimension = 1; dimension < 3; dimension++) {
            if (dimension == 2 && role != SRV) {
                continue;
            }
            for (format = 0; format < sizeof FORMATS / sizeof FORMATS[0]; format++) {
                for (part = 0; part < sizeof PARTS / sizeof PARTS[0]; part++) {
                    DWORD desc[6];
                    desc[0] = FORMATS[format];
                    desc[1] = dimension == 1 ? 1 : 11;
                    desc[2] = PARTS[part][0];
                    desc[3] = PARTS[part][1];
                    desc[4] = PARTS[part][2];
                    desc[5] = 0;
                    if ((role == RTV || (role == SRV && dimension == 1)) && desc[4] != 0) {
                        continue;
                    }
                    drop_view(view(name, of, role, desc));
                }
            }
        }
    }
}

static void put_slot(DWORD take, DWORD slot, void *const *views, DWORD many) {
    void *got = NULL;
    DWORD i;
    char name[2] = "0";
    CTX(SLOTS_CALL, take)(context, slot, 1, &got);
    if (got != NULL) {
        name[0] = '?';
        for (i = 0; i < many; i++) {
            if (views[i] == got) {
                name[0] = (char)('a' + i);
            }
        }
        SLOT(COUNT, got, RELEASE)(got);
    }
    put(name);
}

/* 重ならない範囲と重なる範囲の、書く口と読む口。 */
static void overlap(void *of) {
    static const DWORD DESCS[4][5] = {{42, 1, 0, 4, 0}, {42, 1, 4, 4, 0}, {42, 1, 3, 2, 0}, {42, 1, 0, 8, 0}};
    void *srv[4], *uav[4], *none = NULL;
    DWORD i, k;
    for (i = 0; i < 4; i++) {
        srv[i] = view("overlap", of, SRV, DESCS[i]);
        uav[i] = view("overlap", of, UAV, DESCS[i]);
    }
    for (i = 0; i < 4; i++) {
        put("overlap.pairs ");
        for (k = 0; k < 4; k++) {
            CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv[k]);
            CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 1, &uav[i], NULL);
            put_slot(CONTEXT2_CS_GET_SHADER_RESOURCES, 0, srv, 4);
            CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 1, 1, &uav[k], NULL);
            put_slot(CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 0, uav, 4);
            put_slot(CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 1, uav, 4);
            put(" ");
            CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 1, &none, NULL);
            CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 1, 1, &none, NULL);
        }
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
    }
    for (i = 0; i < 4; i++) {
        drop_view(srv[i]);
        drop_view(uav[i]);
    }
}

/* 範囲を選んだ描く先の塗りつぶし。 */
static void clears(void *of) {
    static const DWORD DESCS[][4] = {{28, 1, 0, 0xFFFFFFFF}, {28, 1, 1, 3}, {2, 1, 2, 1}, {6, 1, 1, 1}, {61, 1, 62, 2}};
    static const DWORD COLORS[][4] = {{0, 0, 0, 0}, {0x3F800000, 0, 0x3F000000, 0x3F800000}, {0x3F800000, 0x40000000, 0x40400000, 0x40800000}, {0x40A00000, 0x40C00000, 0x40E00000, 0}, {0x3F000000, 0, 0, 0}};
    DWORD desc[6] = {64, 3, 0, CPU_READ, 0, 0}, got[3] = {0, 0, 0}, i;
    void *back = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &back);
    for (i = 0; i < 5; i++) {
        void *target = view("clears", of, RTV, DESCS[i]);
        if (target != NULL) {
            CTX(CLEAR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, target, COLORS[i]);
            CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, back, of);
            put_value("map", CTX(MAP, CONTEXT2_MAP)(context, back, 0, 1, 0, got));
            put_words((const DWORD *)got[0], 16);
            done();
            CTX(UNMAP, CONTEXT2_UNMAP)(context, back, 0);
        }
        drop_view(target);
    }
    drop_view(back);
}

/* 二つの描く先の、要素の数の組。二つ目は別のバッファか、幅 4 高さ 1 のテクスチャ。 */
static void targets(void *first, void *second) {
    static const DWORD PAIRS[][4] = {{4, 28, 4, 28}, {4, 28, 8, 28}, {4, 28, 4, 2}, {4, 2, 6, 28}, {1, 28, 4, 28}};
    static const DWORD PLANE[11] = {4, 1, 1, 1, 28, 1, 0, 0, BIND_RTV, 0, 0};
    void *plane = NULL, *views[2], *got[2];
    DWORD i, k;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, PLANE, NULL, &plane);
    for (i = 0; i < 7; i++) {
        for (k = 0; k < 2; k++) {
            DWORD desc[4] = {0, 1, 0, 0};
            DWORD row = i < 5 ? i : i - 5;
            desc[0] = PAIRS[row][k * 2 + 1];
            desc[3] = PAIRS[row][k * 2];
            views[k] = NULL;
            SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, k == 0 ? first : i < 5 ? second : plane, i < 5 || k == 0 ? desc : NULL, &views[k]);
        }
        if (i == 6) {
            DWORD desc[4] = {28, 1, 0, 8};
            drop_view(views[0]);
            SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, first, desc, &views[0]);
        }
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 2, views, NULL);
        got[0] = NULL;
        got[1] = NULL;
        CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 2, got, NULL);
        put_value("targets", i);
        for (k = 0; k < 2; k++) {
            put_value("made", views[k] != NULL);
            put_value("bound", got[k] != NULL && got[k] == views[k]);
            drop_view(got[k]);
        }
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop_view(views[0]);
        drop_view(views[1]);
    }
    drop_view(plane);
}

void entry(void) {
    void *typed, *raw, *structured, *thin, *plain, *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11buffers: start\r\n");
    open_device();
    typed = buffer("typed", 64, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0);
    raw = buffer("raw", 64, BIND_SRV | BIND_UAV, MISC_RAW, 0);
    structured = buffer("structured", 64, BIND_SRV | BIND_UAV, MISC_STRUCTURED, 4);
    thin = buffer("thin", 24, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0);
    plain = buffer("plain", 64, BIND_VB, 0, 0);
    other = buffer("other", 128, BIND_RTV, 0, 0);
    formats("typed", typed);
    formats("thin", thin);
    shapes("typed", typed);
    shapes("raw", raw);
    shapes("structured", structured);
    drop_view(view("plain", plain, SRV, NULL));
    overlap(typed);
    clears(typed);
    targets(typed, other);
    put("\r\nd3d11buffers: end\r\n");
    ExitProcess(42);
}
