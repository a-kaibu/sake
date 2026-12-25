/*
 * 旗の付いた写し (CopySubresourceRegion1・UpdateSubresource1) と、捨てる方法 (DiscardResource・DiscardView・DiscardView1)。
 *
 * どの旗がどの使い方の資源で写しを妨げるか、捨てた資源の中身が残るかを測る。
 */
#include "d3d11.h"

typedef void(WINAPI *COPY1)(void *context, void *to, DWORD to_sub, DWORD x, DWORD y, DWORD z, void *from, DWORD from_sub, const DWORD *box, DWORD flags);
typedef void(WINAPI *UPDATE1)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice, DWORD flags);
typedef void(WINAPI *UPDATE)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, MAPPED *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *DROP)(void *context, void *object);
typedef void(WINAPI *DROP_PARTS)(void *context, void *object, const DWORD *rects, DWORD count);

#define CTX(type, slot) SLOT(type, context, slot)

static DWORD noise[64], fresh[64];

/* 4x4 の RGBA8 のテクスチャか、64 バイトのバッファ。 */
static void *make(BOOL flat, DWORD usage, DWORD bind, DWORD cpu, const DWORD *words) {
    const DWORD plane[11] = {4, 4, 1, 1, 28, 1, 0, usage, bind, cpu, 0}, buffer[6] = {64, usage, bind, cpu, 0, 0};
    INITIAL data = {words, 16, 64};
    void *made = NULL;
    DWORD answer = SLOT(MAKE_DATA, device, flat ? DEVICE3_CREATE_TEXTURE_2D : DEVICE3_CREATE_BUFFER)(device, flat ? plane : buffer, &data, &made);
    if (answer != 0) {
        line("make", answer);
    }
    return made;
}

/* 資源の 16 語を、読み出しの面を通して書く。 */
static void show(void *resource, BOOL flat) {
    MAPPED got = {0};
    void *staging = make(flat, USAGE_STAGING, 0, CPU_READ, noise);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    if (CTX(MAP, CONTEXT2_MAP)(context, staging, 0, 1, 0, &got) == 0) {
        put_words(got.data, 16);
        CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, 0);
    }
    SLOT(COUNT, staging, RELEASE)(staging);
}

static void copies(const char *name, BOOL flat, DWORD usage, DWORD bind, DWORD cpu) {
    static const DWORD FLAGS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 16, 0x80000000};
    static const DWORD PART[6] = {1, 1, 0, 3, 3, 1}, BYTES[6] = {16, 0, 0, 32, 1, 1};
    DWORD i, whole;
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        for (whole = 0; whole < 2; whole++) {
            void *to = make(flat, usage, bind, cpu, noise), *from = make(flat, USAGE_DEFAULT, BIND_SRV, 0, fresh);
            const DWORD *box = whole ? NULL : flat ? PART : BYTES;
            put(name);
            put_value("flags", FLAGS[i]);
            put_value("whole", whole);
            CTX(COPY1, CONTEXT2_COPY_SUBRESOURCE_REGION1)(context, to, 0, 0, 0, 0, from, 0, box, FLAGS[i]);
            show(to, flat);
            put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
            done();
            SLOT(COUNT, to, RELEASE)(to);
            SLOT(COUNT, from, RELEASE)(from);
        }
    }
}

static void updates(const char *name, BOOL flat, DWORD bind) {
    static const DWORD FLAGS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 16, 0x80000000};
    static const DWORD PART[6] = {1, 1, 0, 3, 3, 1}, BYTES[6] = {16, 0, 0, 32, 1, 1}, EMPTY[6] = {1, 1, 0, 1, 3, 1};
    DWORD i, turn;
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        for (turn = 0; turn < 3; turn++) {
            void *to = make(flat, USAGE_DEFAULT, bind, 0, noise);
            const DWORD *box = turn == 0 ? NULL : turn == 1 ? (flat ? PART : BYTES) : EMPTY;
            put(name);
            put_value("flags", FLAGS[i]);
            put_value("box", turn);
            CTX(UPDATE1, CONTEXT2_UPDATE_SUBRESOURCE1)(context, to, 0, box, fresh, 16, 64, FLAGS[i]);
            show(to, flat);
            put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
            done();
            SLOT(COUNT, to, RELEASE)(to);
        }
    }
}

/* 定数のバッファの、16 バイトに揃わない箱と、旗の無い古い方法。 */
static void odd(void) {
    static const DWORD BOXES[][6] = {{4, 0, 0, 20, 1, 1}, {16, 0, 0, 24, 1, 1}, {8, 0, 0, 32, 1, 1}, {0, 0, 0, 64, 1, 1}, {16, 0, 0, 32, 1, 1}};
    DWORD i, flags;
    for (i = 0; i < sizeof BOXES / sizeof BOXES[0]; i++) {
        for (flags = 0; flags < 4; flags++) {
            void *to = make(FALSE, USAGE_DEFAULT, BIND_CB, 0, noise);
            put("odd");
            put_value("box", i);
            put_value("flags", flags);
            if (flags == 3) {
                CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, to, 0, BOXES[i], fresh, 16, 64);
            } else {
                CTX(UPDATE1, CONTEXT2_UPDATE_SUBRESOURCE1)(context, to, 0, BOXES[i], fresh, 16, 64, flags);
            }
            show(to, FALSE);
            put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
            done();
            SLOT(COUNT, to, RELEASE)(to);
        }
    }
}

/* 深さの面と、順番の無い見え方と、読み出しの面を捨てる。 */
static void others(void) {
    static const DWORD DEPTH[11] = {4, 4, 1, 1, 40, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    const DWORD RECTS[] = {0, 0, 2, 2};
    INITIAL data = {noise, 16, 64};
    void *deep = NULL, *view = NULL, *plain = make(FALSE, USAGE_DEFAULT, BIND_UAV | BIND_SRV, 0, noise), *seen = NULL, *staging = make(TRUE, USAGE_STAGING, 0, CPU_READ | CPU_WRITE, noise);
    const DWORD words[] = {42, 1, 0, 16, 0};
    DWORD turn;
    MAPPED got = {0};
    line("make.depth", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, DEPTH, &data, &deep));
    line("view.depth", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, deep, NULL, &view));
    line("view.unordered", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, plain, words, &seen));
    for (turn = 0; turn < 3; turn++) {
        static const DWORD COPY[11] = {4, 4, 1, 1, 40, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
        void *out_of = NULL;
        if (turn == 0) {
            CTX(DROP, CONTEXT2_DISCARD_VIEW)(context, view);
        } else if (turn == 1) {
            CTX(DROP_PARTS, CONTEXT2_DISCARD_VIEW1)(context, view, RECTS, 1);
        } else {
            CTX(DROP, CONTEXT2_DISCARD_RESOURCE)(context, deep);
        }
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, COPY, NULL, &out_of);
        CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, out_of, deep);
        put("discard.depth");
        put_value("turn", turn);
        if (CTX(MAP, CONTEXT2_MAP)(context, out_of, 0, 1, 0, &got) == 0) {
            put_words(got.data, 16);
            CTX(UNMAP, CONTEXT2_UNMAP)(context, out_of, 0);
        }
        done();
        SLOT(COUNT, out_of, RELEASE)(out_of);
    }
    CTX(DROP, CONTEXT2_DISCARD_VIEW)(context, seen);
    put("discard.unordered");
    show(plain, FALSE);
    done();
    CTX(DROP, CONTEXT2_DISCARD_RESOURCE)(context, staging);
    put("discard.staging");
    show(staging, TRUE);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

static void discards(void) {
    static const DWORD RECTS[] = {0, 0, 2, 2};
    DWORD turn;
    void *plain = make(TRUE, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, noise), *buffer = make(FALSE, USAGE_DEFAULT, BIND_VB, 0, noise), *view = NULL, *seen = NULL;
    CTX(DROP, CONTEXT2_DISCARD_RESOURCE)(context, plain);
    put("discard.texture");
    show(plain, TRUE);
    done();
    CTX(DROP, CONTEXT2_DISCARD_RESOURCE)(context, buffer);
    put("discard.buffer");
    show(buffer, FALSE);
    done();
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, plain, NULL, &view);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, plain, NULL, &seen);
    for (turn = 0; turn < 4; turn++) {
        void *each = turn & 1 ? seen : view;
        if (turn < 2) {
            CTX(DROP, CONTEXT2_DISCARD_VIEW)(context, each);
        } else {
            CTX(DROP_PARTS, CONTEXT2_DISCARD_VIEW1)(context, each, RECTS, 1);
        }
        put("discard.view");
        put_value("turn", turn);
        show(plain, TRUE);
        done();
    }
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 64; i++) {
        noise[i] = 0x5A5A5A00 + i;
        fresh[i] = 0x11223300 + i;
    }
    open_device();
    copies("copy.default", TRUE, USAGE_DEFAULT, BIND_SRV, 0);
    copies("copy.staging", TRUE, USAGE_STAGING, 0, CPU_READ | CPU_WRITE);
    copies("copy.buffer", FALSE, USAGE_DEFAULT, BIND_VB, 0);
    copies("copy.constants", FALSE, USAGE_DEFAULT, BIND_CB, 0);
    updates("update.texture", TRUE, BIND_SRV);
    updates("update.buffer", FALSE, BIND_VB);
    updates("update.constants", FALSE, BIND_CB);
    odd();
    discards();
    others();
    ExitProcess(42);
}
