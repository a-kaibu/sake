/*
 * DirectDraw の面のインターフェイスの版 (IDirectDrawSurface・2・3・4・7) の同一性と参照の数。
 *
 * DirectDraw の四つの版で面を作り、どの版からどの版を問い合わせても、返る番地が版ごとに一つか、参照の数が版ごとか
 * 面で一つかを書く。番地そのものは走りごとに変わるので、見つけた順の番号で書く。版ごとの GetCaps・GetSurfaceDesc の
 * 大きさ、Get* の返す版、面の DC から面を引く GetSurfaceFromDC も測る。協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "ddroots.h"

/* 一つの版からの問い合わせの答え。 */
static void ask_row(void *object, const char *from, DWORD face) {
    void *got;
    HRESULT hr = ask(object, face, &got);
    put("  ");
    put(from);
    put("->");
    put(FACES[face].name);
    word("hr", (DWORD)hr);
    if (hr != 0) {
        word("out", (DWORD)got);
        put("\r\n");
        return;
    }
    word("id", id(got));
    word("refs", refs(got));
    word("from", refs(object));
    word("release", release(got));
    put("\r\n");
}

/* 版ごとの GetCaps・GetSurfaceDesc・IsLost・GetDDInterface。 */
static void face_row(void *object, DWORD face) {
    static const DWORD sizes[] = {0x6c, 0x7c};
    DWORD got[4] = {0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a};
    DWORD i;
    put("  ");
    put(FACES[face].name);
    word("id", id(object));
    word("caps.hr", (DWORD)((CALL2)SLOT(object, 14))(object, got));
    for (i = 0; i < 4; i++) {
        word("caps", got[i]);
    }
    for (i = 0; i < 2; i++) {
        clear(sizes[i]);
        word("desc.hr", (DWORD)((CALL2)SLOT(object, 22))(object, desc));
        word("size", desc[0]);
        word("flags", desc[1]);
        word("caps", desc[26]);
    }
    if (face >= 2) {
        void *owner = (void *)0x5a5a5a5a;
        HRESULT hr = ((CALL2)SLOT(object, 36))(object, &owner);
        word("dd.hr", (DWORD)hr);
        if (hr == 0) {
            word("dd", id(owner));
            release(owner);
        }
    }
    put("\r\n");
}

/* GetDC の DC から、面を作った DirectDraw の GetSurfaceFromDC (版 4・7) が返す面。 */
static void from_dc(void *owner, void *made) {
    HANDLE dc = NULL;
    void *found = (void *)0x5a5a5a5a;
    HRESULT hr;
    line("  getdc", (DWORD)((CALL2)SLOT(made, 17))(made, &dc));
    hr = ((CALL3)SLOT(owner, 24))(owner, dc, &found);
    put("  fromdc");
    word("hr", (DWORD)hr);
    word("id", hr == 0 ? id(found) : (DWORD)found);
    if (hr == 0) {
        word("refs", refs(found));
        word("release", release(found));
    }
    put("\r\n");
    found = (void *)0x5a5a5a5a;
    hr = ((CALL3)SLOT(owner, 24))(owner, NULL, &found);
    put("  fromdc.null");
    word("hr", (DWORD)hr);
    word("out", (DWORD)found);
    put("\r\n");
    line("  fromdc.noout", (DWORD)((CALL3)SLOT(owner, 24))(owner, dc, NULL));
    line("  releasedc", (DWORD)((CALL2)SLOT(made, 26))(made, dc));
    found = (void *)0x5a5a5a5a;
    hr = ((CALL3)SLOT(owner, 24))(owner, dc, &found);
    put("  fromdc.closed");
    word("hr", (DWORD)hr);
    word("out", (DWORD)found);
    put("\r\n");
}

static void matrix(void *from_dd, DWORD root, DWORD caps) {
    void *made = NULL;
    void *faces[ALL_FACES];
    DWORD from;
    DWORD to;
    HRESULT hr;
    seen_count = 0;
    id(from_dd);
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = 7;
    desc[2] = 16;
    desc[3] = 32;
    desc[26] = caps;
    hr = ((CALL4)SLOT(from_dd, 6))(from_dd, desc, &made, NULL);
    put(ROOTS[root].name);
    word("caps", caps);
    word("create", (DWORD)hr);
    word("dd.refs", refs(from_dd));
    put("\r\n");
    if (hr != 0) {
        return;
    }
    put("  made");
    word("id", id(made));
    word("refs", refs(made));
    put("\r\n");
    for (to = 0; to < FACE_COUNT; to++) {
        ask_row(made, "made", to);
    }
    /* 全ての版を同時に持ち、版どうしの問い合わせを全て並べる。 */
    for (from = 0; from < ALL_FACES; from++) {
        ask(made, from, &faces[from]);
    }
    for (from = 0; from < ALL_FACES; from++) {
        for (to = 0; to < ALL_FACES; to++) {
            ask_row(faces[from], FACES[from].name, to);
        }
    }
    for (from = 1; from < ALL_FACES; from++) {
        face_row(faces[from], from);
    }
    if (root < 2) {
        from_dc(from_dd, made);
    }
    word(" dd.refs", refs(from_dd));
    /* 作った版を先に手放し、ほかの版だけで面が生きるか見る。 */
    word("made.release", release(made));
    for (from = 0; from < ALL_FACES; from++) {
        word(FACES[from].name, release(faces[from]));
    }
    word("dd.refs", refs(from_dd));
    put("\r\n");
}

/* DirectDraw の版どうしの問い合わせ。 */
static void roots(void *const *list) {
    DWORD from;
    DWORD to;
    seen_count = 0;
    for (from = 0; from < 4; from++) {
        id(list[from]);
    }
    for (from = 0; from < 4; from++) {
        for (to = 0; to <= 4; to++) {
            const GUID *iid = to < 4 ? &ROOTS[to].iid : &FACES[0].iid;
            void *got = (void *)0x5a5a5a5a;
            HRESULT hr = ((CALL3)SLOT(list[from], 0))(list[from], iid, &got);
            put(ROOTS[from].name);
            put("->");
            put(to < 4 ? ROOTS[to].name : "unk");
            word("hr", (DWORD)hr);
            if (hr == 0) {
                word("id", id(got));
                word("refs", refs(got));
                word("release", release(got));
            }
            put("\r\n");
        }
    }
}

static void whole(enum maker maker) {
    DWORD root;
    put(maker == EX ? "DirectDrawCreateEx\r\n" : "DirectDrawCreate\r\n");
    open_all(maker);
    roots(dd);
    for (root = 0; root < ROOT_COUNT; root++) {
        matrix(dd[root], root, 0x840);
        matrix(dd[root], root, 0x1800);
    }
    close_all();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfaces: start\r\n");
    whole(EX);
    whole(OLD);
    put("ddfaces: exit\r\n");
    ExitProcess(42);
}
