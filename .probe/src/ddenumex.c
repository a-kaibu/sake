/*
 * DirectDrawEnumerateExA。体験版 9ecfad46086a (吉里吉里2) は画面のドライバーを列挙し、呼び戻しで GUID・説明・名前・モニターを控える。
 *
 * 旗 (DDENUM_ATTACHEDSECONDARYDEVICES 1・DDENUM_DETACHEDSECONDARYDEVICES 2・DDENUM_NONDISPLAYDEVICES 4 の組と、他の旗) ごとに、
 * 呼び戻しの引数 (GUID、モニターに付いた装置の説明、名前、文脈、モニターが NULL か)、続ける答えと止める答えの数、最後のエラー (前に 1234)、
 * 呼び戻しの中のエラーが残るか、NULL の呼び戻しの答えを書く。モニターに付いた装置の GUID を控え、NULL・その GUID・知らない GUID・全て 0 の GUID で
 * DirectDraw 本体を作り、二つの識別が同じかを見る (作った後の最後のエラーは実行ごとに変わるので書かない)。
 */
#include "out.h"

typedef BOOL(WINAPI *CALLBACKEXA)(void *guid, char *description, char *name, void *context, HANDLE monitor);
IMPORT DWORD WINAPI DirectDrawEnumerateExA(CALLBACKEXA callback, void *context, DWORD flags);
IMPORT DWORD WINAPI DirectDrawCreateEx(const void *guid, void **object, const void *iid, void *outer);
IMPORT DWORD WINAPI DirectDrawCreate(const void *guid, void **object, void *outer);
typedef DWORD(WINAPI *METHOD1)(void *object);
typedef DWORD(WINAPI *METHOD3)(void *object, void *identifier, DWORD flags);

#define MARK 1234u

static int calls;
static BOOL answer_of;
static DWORD attached[4];
/* IID_IDirectDraw7。 */
static const DWORD iid7[4] = {0x15e65ec0u, 0x11d23b9cu, 0x60002fb9u, 0x5bea9797u};
/* DDDEVICEIDENTIFIER2 (1068 バイト)。 */
static DWORD identifiers[2][267];

static BOOL WINAPI each(void *guid, char *description, char *name, void *context, HANDLE monitor) {
    calls++;
    if (guid != NULL) {
        int i;
        for (i = 0; i < 4; i++) {
            attached[i] = ((DWORD *)guid)[i];
            line("  guid", attached[i]);
        }
        put("  description=");
        put(description);
        put("\r\n");
    }
    line("  guid.null", guid == NULL);
    put("  name=");
    put(name);
    put("\r\n");
    line("  context", (DWORD)context);
    line("  monitor.null", monitor == NULL);
    line("  error", GetLastError());
    SetLastError(0x77);
    return answer_of;
}

static void run(const char *name, CALLBACKEXA callback, void *context, DWORD flags, BOOL answer) {
    DWORD result;
    DWORD error;
    calls = 0;
    answer_of = answer;
    SetLastError(MARK);
    result = DirectDrawEnumerateExA(callback, context, flags);
    error = GetLastError();
    line(name, result);
    line("  after", error);
    line("  calls", (DWORD)calls);
}

/* 装置 `guid` の DirectDraw 本体を作り、識別を `identifier` に得て解放する。 */
static void create(const char *name, const DWORD *guid, DWORD *identifier) {
    DWORD *object = (DWORD *)0x5a5a5a5a;
    line(name, DirectDrawCreateEx(guid, (void **)&object, iid7, NULL));
    if (object == NULL || object == (DWORD *)0x5a5a5a5a) {
        line("  object", (DWORD)object);
        return;
    }
    line("  identifier", ((METHOD3)(*(DWORD **)object)[27])(object, identifier, 0));
    line("  release", ((METHOD1)(*(DWORD **)object)[2])(object));
}

static void create_old(const char *name, const DWORD *guid) {
    DWORD *object = (DWORD *)0x5a5a5a5a;
    line(name, DirectDrawCreate(guid, (void **)&object, NULL));
    if (object == NULL || object == (DWORD *)0x5a5a5a5a) {
        line("  object", (DWORD)object);
        return;
    }
    line("  release", ((METHOD1)(*(DWORD **)object)[2])(object));
}

void entry(void) {
    DWORD other[4];
    DWORD same = 1;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddenumex: start\r\n");
    run("primary", each, (void *)0x1234567, 0, 1);
    run("primary.stop", each, NULL, 0, 0);
    run("attached", each, (void *)0x1234567, 1, 1);
    run("attached.stop", each, NULL, 1, 0);
    run("detached", each, NULL, 2, 1);
    run("nondisplay", each, NULL, 4, 1);
    run("every", each, NULL, 7, 1);
    run("other.flag", each, NULL, 8, 1);
    run("high.flag", each, NULL, 0x80000001u, 1);
    run("null", NULL, NULL, 1, 0);
    run("null.other", NULL, NULL, 8, 0);
    create("create.null", NULL, identifiers[0]);
    create("create.guid", attached, identifiers[1]);
    for (i = 0; i < 267; i++) {
        same &= identifiers[0][i] == identifiers[1][i];
    }
    line("identifier.same", same);
    for (i = 0; i < 4; i++) {
        other[i] = attached[i];
    }
    other[0] ^= 0x100;
    create("create.other", other, identifiers[1]);
    create_old("old.null", NULL);
    create_old("old.guid", attached);
    create_old("old.other", other);
    for (i = 0; i < 4; i++) {
        other[i] = 0;
    }
    create("create.zero", other, identifiers[1]);
    create_old("old.zero", other);
    put("ddenumex: exit\r\n");
    ExitProcess(42);
}
