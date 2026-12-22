/*
 * 一つの DirectDraw の本体に IDirect3D7 を何度も問い合わせたときの、オブジェクトの同一性と参照の数 (体験版 9ecf は描画の装置を
 * 作り直すたびに問い合わせる)。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

#define LAST_ERROR 0x4D2u

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);

static DWORD add_ref(void *object) {
    return ((REFFN)(*(void ***)object)[1])(object);
}

static DWORD release(void *object) {
    return ((REFFN)(*(void ***)object)[2])(object);
}

/* `object` の参照の数 (AddRef と Release を一つずつ呼んで見る)。 */
static void count(const char *name, void *object) {
    DWORD raised = add_ref(object);
    line(name, raised);
    line(name, release(object));
}

static void *query(const char *name, void *object) {
    void *found = NULL;
    HRESULT hr;
    SetLastError(LAST_ERROR);
    hr = ((QIFN)(*(void ***)object)[0])(object, &IID_D3D7, &found);
    line(name, (DWORD)hr);
    line("  error", GetLastError());
    if (found == NULL) {
        ExitProcess(44);
    }
    return found;
}

void entry(void) {
    void *dd = NULL;
    void *first;
    void *second;
    void *third;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_DD7, NULL));
    if (dd == NULL) {
        ExitProcess(43);
    }
    count("dd.fresh", dd);
    first = query("first", dd);
    count("d3d.first", first);
    count("dd.first", dd);
    second = query("second", dd);
    line("second.same", (DWORD)(second == first));
    count("d3d.second", second);
    count("dd.second", dd);
    line("release.second", release(second));
    line("release.first", release(first));
    count("dd.released", dd);
    /* 使う側の参照が尽きても、本体が持つ同じオブジェクトが返る。 */
    third = query("third", dd);
    line("third.same", (DWORD)(third == first));
    count("d3d.third", third);
    line("release.third", release(third));
    line("release.dd", release(dd));
    ExitProcess(42);
}
