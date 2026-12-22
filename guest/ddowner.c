/*
 * DirectDrawCreateEx で作った DirectDraw のテクスチャの面が、どの版の DirectDraw の参照を持つか。
 *
 * IDirect3D7 をどの版から問い合わせたか (問い合わせないか) と、どの版からテクスチャを作ったかの組で、四つの版の参照の数を
 * 作る前・作った後・手放した後に書く。最後に、付けた深度の面を別の版で外す組を書く。
 */
#include "ddroots.h"

typedef HRESULT(WINAPI *DETACH)(void *self, DWORD flags, void *attached);

/* 面を作る。版 1・2 の記述は 0x6c。 */
static DWORD make(DWORD root, DWORD caps, void **made) {
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = 7;
    desc[2] = 8;
    desc[3] = 8;
    desc[26] = caps;
    if (caps == 0x20800) {
        desc[1] = 0x1007;
        desc[18] = 32;
        desc[19] = 0x400;
        desc[21] = 16;
        desc[23] = 0xffff;
    }
    return (DWORD)((CALL4)SLOT(dd[root], 6))(dd[root], desc, made, NULL);
}

static void title(DWORD asker, DWORD root) {
    put(asker < ROOT_COUNT ? ROOTS[asker].name : "none");
    put(" ");
    put(ROOTS[root].name);
}

/* 問い合わせてからテクスチャを作る。 */
static void asked_first(enum maker maker, DWORD asker, DWORD root) {
    void *d3d = NULL;
    void *one = NULL;
    void *two = NULL;
    open_all(maker);
    title(asker, root);
    if (asker < ROOT_COUNT) {
        ((CALL3)SLOT(dd[asker], 0))(dd[asker], &D3DS[maker == EX ? 3 : 2].iid, &d3d);
    }
    counts("before");
    word("one", make(root, 0x1800, &one));
    counts("one");
    word("two", make(root, 0x1800, &two));
    counts("two");
    word("release", release(one));
    counts("left");
    if (d3d != NULL) {
        word("d3d", release(d3d));
        counts("d3d");
    }
    word("release", release(two));
    counts("after");
    close_all();
}

/* テクスチャを作ってから問い合わせる。 */
static void asked_after(DWORD asker, DWORD root) {
    void *d3d = NULL;
    void *one = NULL;
    void *two = NULL;
    open_all(EX);
    title(asker, root);
    put(" after");
    word("one", make(root, 0x1800, &one));
    counts("one");
    word("ask", (DWORD)((CALL3)SLOT(dd[asker], 0))(dd[asker], &D3DS[3].iid, &d3d));
    counts("ask");
    word("two", make(root, 0x1800, &two));
    counts("two");
    word("d3d", release(d3d));
    counts("d3d");
    word("release", release(one));
    word("release", release(two));
    counts("after");
    close_all();
}

/* 深度の面を `with` の版で付け、`by` の版で外す。 */
static void detach(DWORD with, DWORD by) {
    void *front = NULL;
    void *depth = NULL;
    void *attached;
    void *removed;
    open_all(EX);
    make(0, 0x2840, &front);
    make(0, 0x20800, &depth);
    ask(depth, with, &attached);
    ask(depth, by, &removed);
    put(FACES[with].name);
    put(" detached by ");
    put(FACES[by].name);
    word("attach", (DWORD)((CALL2)SLOT(front, 3))(front, attached));
    word("with", refs(attached));
    word("by", refs(removed));
    word("detach", (DWORD)((DETACH)SLOT(front, 8))(front, 0, removed));
    word("with", refs(attached));
    word("by", refs(removed));
    word("again", (DWORD)((DETACH)SLOT(front, 8))(front, 0, removed));
    word("with", refs(attached));
    word("by", refs(removed));
    word("all", (DWORD)((DETACH)SLOT(front, 8))(front, 0, NULL));
    word("with", refs(attached));
    word("by", refs(removed));
    word("front", release(front));
    word("with", refs(attached));
    release(removed);
    release(attached);
    word("depth", release(depth));
    counts("after");
    close_all();
}

void entry(void) {
    DWORD asker;
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddowner: start\r\n");
    for (asker = 0; asker <= ROOT_COUNT; asker++) {
        for (root = 0; root < ROOT_COUNT; root++) {
            asked_first(EX, asker, root);
        }
    }
    for (asker = 0; asker < ROOT_COUNT; asker++) {
        for (root = 0; root < ROOT_COUNT; root++) {
            asked_after(asker, root);
        }
    }
    put("old\r\n");
    for (asker = 0; asker <= ROOT_COUNT; asker++) {
        for (root = 0; root < ROOT_COUNT; root++) {
            asked_first(OLD, asker, root);
        }
    }
    for (asker = 1; asker < ALL_FACES; asker++) {
        for (root = 1; root < ALL_FACES; root++) {
            detach(asker, root);
        }
    }
    put("ddowner: exit\r\n");
    ExitProcess(42);
}
