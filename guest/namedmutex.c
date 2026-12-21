/*
 * 名前つきの mutex の縦断シナリオ (kernel32 の OpenMutexA と、名前つきの CreateMutexA)。NScripter は起動で
 * OpenMutexA(MUTEX_ALL_ACCESS, FALSE, 名前) で二つ目の起動かを確かめ、無ければ CreateMutexA(NULL, FALSE, 名前) で作る。
 *
 * - 無い名前の OpenMutexA (継承する印・権利 0 も)。作った後の OpenMutexA (別のハンドル、同じ mutex)。同じ名前の CreateMutexA (owned は
 *   持つか)。大文字と小文字の違う名前。
 * - 開くときの権利 (MUTEX_ALL_ACCESS・SYNCHRONIZE・SYNCHRONIZE|MUTEX_MODIFY_STATE・0) と、そのハンドルで待つ・放す。
 *   継承する印。
 * - NULL と空の名前。
 * - 最後のハンドルを閉じると名前が消えるか。一つ閉じても他のハンドルで開けるか。
 * - イベントと mutex が名前空間を共有するか (別の種類の名前で作る・開く。イベントを閉じた後の同じ名前)。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値 (ハンドルは 0 でないか) と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);

#define MARK 1234u
#define MUTEX_ALL_ACCESS 0x1F0001u
#define SYNCHRONIZE 0x100000u
#define MUTEX_MODIFY_STATE 0x1u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* ハンドル h で待ち、放す。 */
static void use(const char *wait_name, const char *release_name, HANDLE h) {
    SetLastError(MARK);
    result(wait_name, WaitForSingleObject(h, 0));
    SetLastError(MARK);
    result(release_name, (DWORD)ReleaseMutex(h));
}

void entry(void) {
    HANDLE first;
    HANDLE again;
    HANDLE opened;
    HANDLE sync;
    HANDLE modify;
    HANDLE none;
    HANDLE inherit;
    HANDLE b;
    HANDLE b2;
    HANDLE h;
    HANDLE m;
    HANDLE e;
    DWORD sync_wait;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("namedmutex: start\r\n");

    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-mutex-a");
    result("open.missing", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, TRUE, "sake-mutex-a");
    result("open.missing_inherit", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(0, FALSE, "sake-mutex-a");
    result("open.missing_none", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(SYNCHRONIZE, TRUE, "sake-mutex-a");
    result("open.missing_sync_inherit", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, TRUE, NULL);
    result("open.null_inherit", h != NULL);

    SetLastError(MARK);
    first = CreateMutexA(NULL, FALSE, "sake-mutex-a");
    result("create.first", first != NULL);
    SetLastError(MARK);
    again = CreateMutexA(NULL, TRUE, "sake-mutex-a");
    result("create.again", again != NULL);
    line("create.again.same", again == first);
    SetLastError(MARK);
    result("create.again.release", (DWORD)ReleaseMutex(again));

    SetLastError(MARK);
    opened = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-mutex-a");
    result("open.existing", opened != NULL);
    line("open.existing.same", opened == first);
    SetLastError(MARK);
    result("open.wait.first", WaitForSingleObject(first, 0));
    SetLastError(MARK);
    result("open.release.opened", (DWORD)ReleaseMutex(opened));
    SetLastError(MARK);
    result("open.release.again", (DWORD)ReleaseMutex(first));

    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "SAKE-MUTEX-A");
    result("open.case", h != NULL);

    SetLastError(MARK);
    sync = OpenMutexA(SYNCHRONIZE, FALSE, "sake-mutex-a");
    result("open.sync", sync != NULL);
    SetLastError(MARK);
    sync_wait = WaitForSingleObject(sync, 0);
    result("sync.wait", sync_wait);
    SetLastError(MARK);
    result("sync.release", (DWORD)ReleaseMutex(sync));
    if (sync_wait == 0) {
        SetLastError(MARK);
        result("sync.release.first", (DWORD)ReleaseMutex(first));
    }
    SetLastError(MARK);
    modify = OpenMutexA(SYNCHRONIZE | MUTEX_MODIFY_STATE, FALSE, "sake-mutex-a");
    result("open.modify", modify != NULL);
    use("modify.wait", "modify.release", modify);
    SetLastError(MARK);
    none = OpenMutexA(0, FALSE, "sake-mutex-a");
    result("open.none", none != NULL);
    SetLastError(MARK);
    inherit = OpenMutexA(MUTEX_ALL_ACCESS, TRUE, "sake-mutex-a");
    result("open.inherit", inherit != NULL);
    use("inherit.wait", "inherit.release", inherit);

    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, NULL);
    result("open.null", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "");
    result("open.empty", h != NULL);
    SetLastError(MARK);
    h = CreateMutexA(NULL, FALSE, "");
    result("create.empty", h != NULL);
    if (h != NULL) {
        SetLastError(MARK);
        result("create.empty.again", CreateMutexA(NULL, FALSE, "") != NULL);
    }

    SetLastError(MARK);
    result("close.first", (DWORD)CloseHandle(first));
    CloseHandle(again);
    CloseHandle(opened);
    CloseHandle(sync);
    CloseHandle(modify);
    if (none != NULL) {
        CloseHandle(none);
    }
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-mutex-a");
    result("open.one_left", h != NULL);
    CloseHandle(inherit);
    if (h != NULL) {
        CloseHandle(h);
    }
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-mutex-a");
    result("open.all_closed", h != NULL);

    SetLastError(MARK);
    b = CreateMutexA(NULL, TRUE, "sake-mutex-b");
    result("owned.create", b != NULL);
    SetLastError(MARK);
    b2 = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-mutex-b");
    result("owned.open", b2 != NULL);
    SetLastError(MARK);
    result("owned.release", (DWORD)ReleaseMutex(b2));
    SetLastError(MARK);
    result("owned.release.again", (DWORD)ReleaseMutex(b));
    CloseHandle(b);
    CloseHandle(b2);

    SetLastError(MARK);
    m = CreateMutexA(NULL, FALSE, "sake-kind-a");
    result("kind.mutex", m != NULL);
    SetLastError(MARK);
    h = CreateEventA(NULL, TRUE, FALSE, "sake-kind-a");
    result("kind.event_on_mutex", h != NULL);
    SetLastError(MARK);
    e = CreateEventA(NULL, TRUE, FALSE, "sake-kind-b");
    result("kind.event", e != NULL);
    SetLastError(MARK);
    h = CreateMutexA(NULL, FALSE, "sake-kind-b");
    result("kind.mutex_on_event", h != NULL);
    SetLastError(MARK);
    h = OpenMutexA(MUTEX_ALL_ACCESS, FALSE, "sake-kind-b");
    result("kind.open_on_event", h != NULL);
    CloseHandle(e);
    SetLastError(MARK);
    h = CreateMutexA(NULL, FALSE, "sake-kind-b");
    result("kind.after_close", h != NULL);
    CloseHandle(h);
    CloseHandle(m);
    put("namedmutex: exit\r\n");
    ExitProcess(42);
}
