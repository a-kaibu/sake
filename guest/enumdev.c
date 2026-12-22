/*
 * 画面の装置の列挙の縦断シナリオ (user32 の EnumDisplayDevicesA と EnumDisplayDevicesW)。体験版 113f は装置の名を
 * GetMonitorInfoA の szDevice と順に比べ、DISPLAY_DEVICEA の cb を 0x1a8 にし、装置に NULL、旗に 0 を渡す。
 *
 * 呼ぶたびに構造体を 0xEE で埋めて cb を置き、最後のエラーを 1234 にする。
 * - "adapter.<番号>": NULL の装置の、番号の順の全てのアダプター。
 * - "monitor.<番号>": 一つ目のアダプターの名を渡したモニター。旗 0 と EDD_GET_DEVICE_INTERFACE_NAME。
 * - "cb": cb を 0 と、欄の終わりの前後にし、答え・エラー・cb の後の値・欄ごとの書かれたバイトの数を書く。
 * - 無い番号・無い装置の名・大文字と小文字・他の旗。
 * - "large": 構造体より大きい cb。EnumDisplayDevicesW は成功すると 844 バイト目から後ろに、初期化していない自分のスタックの中身を
 *   写す (走らせるたびに違う) ので、EnumDisplayDevicesA だけで測る。
 * 装置の番号 (DeviceID) と鍵 (DeviceKey) の {…} の中は機械ごとに変わるので、`*` に替えて書く。
 */
#include "sehseen.h"
#include "userw.h"

IMPORT BOOL WINAPI EnumDisplayDevicesA(const char *device, DWORD index, void *info, DWORD flags);
IMPORT BOOL WINAPI EnumDisplayDevicesW(const WCHAR *device, DWORD index, void *info, DWORD flags);

typedef unsigned char BYTE;

#define MARK 1234u
#define FILL 0xEEu
#define ROOM 1024u
#define PAGE 4096u

static BYTE info[ROOM];
static DWORD error;

/* 欄の終わりの位置: cb・DeviceName・DeviceString・StateFlags・DeviceID・DeviceKey・構造体の後ろ。 */
static const DWORD ENDS_A[] = {4, 36, 164, 168, 296, 424, ROOM};
static const DWORD ENDS_W[] = {4, 68, 324, 328, 584, 840, ROOM};

static void call(int wide, const void *device, DWORD index, DWORD cb, DWORD flags) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        info[i] = (BYTE)FILL;
    }
    *(DWORD *)info = cb;
    SetLastError(MARK);
    answer = (DWORD)(wide ? EnumDisplayDevicesW(device, index, info, flags) : EnumDisplayDevicesA(device, index, info, flags));
    error = GetLastError();
}

/* 欄の文字 (書かれていない所まで)。 {…} の中は `*`、書かれていない欄は `-`。 */
static void field(const char *name, int wide, DWORD from) {
    char text[2];
    DWORD i;
    DWORD unit = wide ? 2 : 1;
    int inside = 0;
    text[1] = 0;
    put(name);
    put("=");
    if (info[from] == FILL) {
        put("-");
        return;
    }
    for (i = from; info[i] != 0 && info[i] != FILL && i < from + 128 * unit; i += unit) {
        if (info[i] == '}') {
            inside = 0;
        }
        text[0] = (char)info[i];
        if (!inside) {
            put(text);
        }
        if (info[i] == '{') {
            inside = 1;
            put("*");
        }
    }
}

/* 欄ごとの、書かれたバイトの数 (0xEE でないバイト)。 */
static void sizes(int wide) {
    const DWORD *ends = wide ? ENDS_W : ENDS_A;
    DWORD i = 4;
    int column;
    for (column = 1; column < 7; column++) {
        DWORD count = 0;
        for (; i < ends[column]; i++) {
            count += info[i] != FILL;
        }
        put(".");
        put_hex(count);
    }
}

static void label(const char *name, int wide, DWORD index) {
    put(name);
    put(wide ? ".w." : ".a.");
    put_hex(index);
    put(" answer=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put(" cb=");
    put_hex(*(DWORD *)info);
    put(" written=");
    sizes(wide);
}

static void show(const char *name, int wide, DWORD index) {
    const DWORD *ends = wide ? ENDS_W : ENDS_A;
    label(name, wide, index);
    put(" state=");
    put_hex(*(DWORD *)(info + ends[2]));
    field(" name", wide, ends[0]);
    field(" string", wide, ends[1]);
    field(" id", wide, ends[3]);
    field(" key", wide, ends[4]);
    put("\r\n");
}

static DWORD full(int wide) {
    return wide ? 840 : 424;
}

static void devices(const char *name, int wide, const void *device, DWORD flags) {
    DWORD i;
    answer = 1;
    for (i = 0; answer != 0 && i < 64; i++) {
        call(wide, device, i, full(wide), flags);
        show(name, wide, i);
    }
}

/* 欄の終わりの前後と、構造体より大きい cb。 */
static void lengths(const char *name, int wide, const void *device) {
    const DWORD *ends = wide ? ENDS_W : ENDS_A;
    int column;
    int near;
    for (column = 0; column < 6; column++) {
        for (near = -1; near < 3; near++) {
            DWORD cb = ends[column] + (DWORD)near;
            call(wide, device, 0, cb, 0);
            show(name, wide, cb);
        }
    }
    call(wide, device, 0, 0, 0);
    show(name, wide, 0);
    if (!wide) {
        call(wide, device, 0, 1000, 0);
        show(name, wide, 1000);
    }
}

/* 読めないか書けない番地。装置の名が読めないものと、構造体の頭が無いもの、途中でページが尽きるもの、cb だけが大きいもの。 */
static const void *bad_device;
static BYTE *bad_info;
static DWORD bad_index;
static int bad_wide;

static void bad_call(void) {
    SetLastError(MARK);
    answer = (DWORD)(bad_wide ? EnumDisplayDevicesW(bad_device, bad_index, bad_info, 0) : EnumDisplayDevicesA(bad_device, bad_index, bad_info, 0));
    error = GetLastError();
}

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* ページの終わりまでの `room` バイトに構造体を置き、`cb` を入れて呼ぶ。 */
static void bad(const char *name, int wide, const void *device, BYTE *page, DWORD room, DWORD cb, DWORD index) {
    Registration frame;
    DWORD i;
    DWORD count = 0;
    DWORD last = 0;
    for (i = 0; i < PAGE; i++) {
        page[i] = (BYTE)FILL;
    }
    bad_wide = wide;
    bad_device = device;
    bad_index = index;
    bad_info = page + PAGE - room;
    if (room >= 4) {
        *(DWORD *)bad_info = cb;
    }
    answer = 0;
    error = 0;
    seen.code = 0;
    put(name);
    put(wide ? ".w" : ".a");
    if (attempt(&frame, on_fault, bad_call)) {
        put(" raised=");
        put_hex(seen.code);
        put(" write=");
        put_hex(seen.info[0]);
        put(" at=");
        /* 確保した所は構造体からの差、他 (低い番地) はそのままの番地。 */
        put_hex(seen.info[1] >= (DWORD)page ? seen.info[1] - (DWORD)bad_info : seen.info[1]);
    } else {
        put(" answer=");
        put_hex(answer);
        put(" error=");
        put_hex(error);
    }
    for (i = 4; i < room; i++) {
        if (bad_info[i] != FILL) {
            count++;
            last = i;
        }
    }
    put(" written=");
    put_hex(count);
    put(" last=");
    put_hex(last);
    put("\r\n");
}

static void faults(int wide, const void *display) {
    BYTE *page = VirtualAlloc(NULL, 3 * PAGE, MEM_RESERVE, PAGE_READWRITE);
    DWORD i;
    VirtualAlloc(page, PAGE, MEM_COMMIT, PAGE_READWRITE);
    bad("bad.info", wide, NULL, page, 0, 0, 0);
    bad("bad.info.none", wide, NULL, page, 0, 0, 9);
    bad("bad.info.device", wide, display, page, 0, 0, 0);
    bad("bad.half", wide, NULL, page, 100, full(wide), 0);
    bad("bad.half.none", wide, NULL, page, 100, full(wide), 9);
    bad("bad.half.monitor", wide, display, page, 100, full(wide), 0);
    bad("bad.exact", wide, NULL, page, full(wide), full(wide), 0);
    bad("bad.over", wide, NULL, page, full(wide), full(wide) + 1, 0);
    bad("bad.huge", wide, NULL, page, 2000, 0xFFFFFFFFu, 0);
    bad("bad.huge.none", wide, NULL, page, 2000, 0xFFFFFFFFu, 9);
    bad("bad.cb.top", wide, NULL, page, 2000, 0x80000000u, 0);
    bad("bad.device", wide, (const void *)(page + PAGE), page, 2000, full(wide), 0);
    bad("bad.device.low", wide, (const void *)16, page, 2000, full(wide), 0);
    bad("bad.device.info", wide, (const void *)(page + PAGE), page, 0, 0, 0);
    if (wide) {
        return;
    }
    /* 構造体が収まる大きな cb。 */
    VirtualAlloc(page + PAGE, PAGE, MEM_COMMIT, PAGE_READWRITE);
    for (i = 0; i < 2 * PAGE; i++) {
        page[i] = (BYTE)FILL;
    }
    *(DWORD *)page = 2 * PAGE;
    SetLastError(MARK);
    line("large.answer", (DWORD)EnumDisplayDevicesA(NULL, 0, page, 0));
    line("large.error", GetLastError());
    for (i = 2 * PAGE; i > 4 && page[i - 1] == FILL; i--) {
    }
    line("large.end", i);
    for (i = full(wide); i < 2 * PAGE && page[i] == 0; i++) {
    }
    line("large.zeros", i);
}

static const WCHAR DISPLAY1_W[] = {'\\', '\\', '.', '\\', 'D', 'I', 'S', 'P', 'L', 'A', 'Y', '1', 0};
static const WCHAR LOWER_W[] = {'\\', '\\', '.', '\\', 'd', 'i', 's', 'p', 'l', 'a', 'y', '1', 0};
static const WCHAR MONITOR_W[] = {'\\', '\\', '.', '\\', 'D', 'I', 'S', 'P', 'L', 'A', 'Y', '1', '\\', 'M', 'o', 'n', 'i', 't', 'o', 'r', '0', 0};
static const WCHAR NONE_W[] = {'n', 'o', 'n', 'e', 0};
static const WCHAR EMPTY_W[] = {0};

static void one(const char *name, int wide, const void *device, DWORD index, DWORD flags) {
    call(wide, device, index, full(wide), flags);
    show(name, wide, index);
}

static void all(int wide) {
    const void *display = wide ? (const void *)DISPLAY1_W : (const void *)"\\\\.\\DISPLAY1";
    devices("adapter", wide, NULL, 0);
    devices("adapter.interface", wide, NULL, 1);
    devices("monitor", wide, display, 0);
    devices("monitor.interface", wide, display, 1);
    one("lower", wide, wide ? (const void *)LOWER_W : (const void *)"\\\\.\\display1", 0, 0);
    one("child", wide, wide ? (const void *)MONITOR_W : (const void *)"\\\\.\\DISPLAY1\\Monitor0", 0, 0);
    one("none", wide, wide ? (const void *)NONE_W : (const void *)"none", 0, 0);
    one("empty", wide, wide ? (const void *)EMPTY_W : (const void *)"", 0, 0);
    one("far", wide, NULL, 0x7FFFFFFFu, 0);
    one("last", wide, NULL, 0xFFFFFFFFu, 0);
    one("far.monitor", wide, display, 0xFFFFFFFFu, 0);
    one("flags.2", wide, NULL, 0, 2);
    one("flags.all", wide, NULL, 0, 0xFFFFFFFFu);
    one("flags.monitor.2", wide, display, 0, 2);
    lengths("cb", wide, NULL);
    lengths("cb.monitor", wide, display);
    faults(wide, display);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("enumdev: start\r\n");
    all(0);
    all(1);
    put("enumdev: end\r\n");
    ExitProcess(42);
}
