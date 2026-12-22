/*
 * D2D1CreateFactory の後の最後のエラー: プロセスで最初の失敗がIID の誤りのとき。
 *
 * 種類・度合い・IID の誤りと成功を並べ、呼ぶたびに最後のエラーを書く。最初の失敗とその後で値が変わるため、最初の失敗ごとにゲストを分ける。
 */
#include "out.h"
#include "d2d.h"

static void make(const char *name, DWORD type, DWORD face, const DWORD *level) {
    void *made = NULL;
    DWORD hr;
    SetLastError(1234);
    hr = D2D1CreateFactory(type, d2d_faces[face].iid, level, &made);
    put(name);
    put("=");
    put_hex(hr);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (made != NULL) {
        SLOT(CALL0, made, FACTORY_RELEASE)(made);
    }
}

void entry(void) {
    static const DWORD levels[] = {0, 1, 2, 3, 4};
    DWORD i, type;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2derriid: start\r\n");
    make("first.iid", 0, D2D_FACES - 1, NULL);
    make("next.type", 2, 1, NULL);
    make("next.type", 2, 1, NULL);
    make("next.iid", 0, D2D_FACES - 1, NULL);
    make("multi", 1, 1, NULL);
    make("multi.iid", 1, D2D_FACES - 1, NULL);
    for (type = 0; type < 3; type++) {
        make("type", type, 1, NULL);
        make("type.iid", type, D2D_FACES - 1, NULL);
        for (i = 0; i < 5; i++) {
            make("type.level", type, 1, &levels[i]);
        }
        make("type.multithread", type, 3, NULL);
    }
    put("d2derriid: end\r\n");
    ExitProcess(42);
}
