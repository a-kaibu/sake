/*
 * ミップマップの下の段とキューブマップの面が、色のキー・テクスチャの段・参照・一意さの数・版ごとのインターフェイスを、根の面とどう分け合うか。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *KEY)(void *self, DWORD flags, DWORD *key);

static void state(const char *name, void *part, DWORD root) {
    DWORD key[2] = {0x5a5a5a5a, 0x5a5a5a5a};
    DWORD value = 0x5a5a5a5a;
    put("  ");
    put(name);
    word("refs", refs(part));
    word("key", (DWORD)((KEY)SLOT(part, 16))(part, 8, key));
    word("low", key[0]);
    if (root < 2) {
        word("unique", (DWORD)((CALL2)SLOT(part, 43))(part, &value));
        word("value", value);
    }
    counts("dd");
    described(part, root);
    put("\r\n");
}

static void group(DWORD root, const char *name, DWORD caps, DWORD caps2, DWORD flags, DWORD next_caps, DWORD next_caps2) {
    void *top = NULL;
    void *part = NULL;
    void *face;
    void *again;
    void *owner = NULL;
    DWORD key[2] = {7, 7};
    DWORD wanted[4] = {next_caps, next_caps2, 0, 0};
    DWORD i;
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = HAS_CAPS | HAS_SIZE | flags;
    desc[2] = 16;
    desc[3] = 16;
    desc[16] = 3;
    desc[17] = 3;
    desc[26] = caps;
    desc[27] = caps2;
    if (root < 2) {
        desc[30] = (flags & 0x100000) != 0 ? 2 : 0;
    }
    put(ROOTS[root].name);
    put(" ");
    put(name);
    word("flags", flags);
    word("hr", (DWORD)((CALL4)SLOT(dd[root], 6))(dd[root], desc, &top, NULL));
    put("\r\n");
    if (top == NULL) {
        return;
    }
    state("top", top, root);
    line("  part", (DWORD)((CALL3)SLOT(top, 12))(top, wanted, &part));
    if (part == NULL) {
        release(top);
        return;
    }
    state("part", part, root);
    line("  part.setkey", (DWORD)((KEY)SLOT(part, 29))(part, 8, key));
    state("top", top, root);
    state("part", part, root);
    key[0] = 9;
    key[1] = 9;
    line("  top.setkey", (DWORD)((KEY)SLOT(top, 29))(top, 8, key));
    state("top", top, root);
    state("part", part, root);
    if (root < 2) {
        line("  part.change", (DWORD)((CALL1)SLOT(part, 44))(part));
        state("top", top, root);
        state("part", part, root);
        line("  part.getdd", (DWORD)((CALL2)SLOT(part, 36))(part, &owner));
        word("  same", owner == dd[root]);
        put("\r\n");
        if (owner != NULL) {
            release(owner);
        }
    }
    for (i = 0; i < ALL_FACES; i++) {
        if (ask(part, i, &face) == 0) {
            put("  part to ");
            put(FACES[i].name);
            word("same", face == part);
            word("refs", refs(face));
            word("top", refs(top));
            again = NULL;
            ask(part, i, &again);
            word("again", again == face);
            release(again);
            word("release", release(face));
            put("\r\n");
        }
    }
    line("  part.release", release(part));
    ((CALL3)SLOT(top, 12))(top, wanted, &part);
    line("  top.addref.part", (DWORD)((CALL1)SLOT(part, 1))(part));
    line("  part.release", release(part));
    line("  part.release", release(part));
    line("  top.release", release(top));
    counts("after");
    put("\r\n");
}

void entry(void) {
    enum maker maker;
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddparts: start\r\n");
    for (maker = EX; maker <= OLD; maker++) {
        open_all(maker);
        put(maker == EX ? "ex\r\n" : "old\r\n");
        for (root = 0; root < ROOT_COUNT; root++) {
            group(root, "mip.sys", TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0, MIPMAP, 0);
            group(root, "mip.sys", TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0x10000, MIPMAP, 0);
            group(root, "mip.sys", TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0x100000, MIPMAP, 0);
            group(root, "mip.vid", TEXTURE | MIPMAP | COMPLEX | VIDEO, 0, 0x10000, MIPMAP, 0);
            if (root == 0) {
                group(root, "cube.sys", TEXTURE | COMPLEX | SYSTEM, 0xfe00, 0x10000, TEXTURE, 0x800);
                group(root, "cube.vid", TEXTURE | COMPLEX | VIDEO, 0xfe00, 0x110000, TEXTURE, 0x800);
            }
        }
        end_all();
    }
    put("ddparts: exit\r\n");
    ExitProcess(42);
}
