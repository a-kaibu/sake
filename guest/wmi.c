#include "wmi.h"
/*
 * WMI の縦断シナリオ (体験版 35b2 の Unity が画面のアダプタと機械の番号を尋ねる順): 場所を探す物、root\cimv2 への接続、
 * CoSetProxyBlanket、クラスのインスタンスの列挙、項目の値。値は機械ごとに違うので書かず、種類と空でないことだけを書く。
 * 装置の数も機械ごとに違うので、一つ目のアダプタの後は数えずに終わりまで進める。
 */

#define KEPT ((void *)0xCCCCCCCCu)

static const GUID IID_SERVICES = {0x9556dc99u, 0x828c, 0x11cf, {0xa3, 0x7e, 0x00, 0xaa, 0x00, 0x32, 0x40, 0xc7}};
static const GUID IID_ROWS = {0x027947e1u, 0xd731, 0x11ce, {0xa3, 0x57, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01}};
static const GUID IID_ROW = {0xdc12a681u, 0x737f, 0x11cf, {0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24}};
static const GUID IID_UNKNOWN = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

static void answer(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static void pointer(const char *name, void *value) {
    put("  ");
    put(name);
    put(value == NULL ? "=null\r\n" : value == KEPT ? "=kept\r\n" : "=set\r\n");
}

/* 参照の数と、答える面。接続と列挙は別のプロセスの代理なので、IUnknown は別のポインタになる (ここでは尋ねない)。 */
static void faces(const char *name, void *object, BOOL proxy) {
    static const GUID *const WANTED[] = {&IID_UNKNOWN, &IID_LOCATOR, &IID_SERVICES, &IID_ROWS, &IID_ROW};
    static const char *const NAMES[] = {"unknown", "locator", "services", "rows", "row"};
    DWORD i;
    put(name);
    put(".faces\r\n");
    SetLastError(1234u);
    answer("  add", SLOT(COUNT, object, ADD_REF)(object));
    answer("  release", release(object));
    for (i = proxy ? 1 : 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *found = KEPT;
        put("  ");
        answer(NAMES[i], SLOT(QUERY, object, QUERY_INTERFACE)(object, WANTED[i], &found));
        pointer(found == object ? "itself" : "other", found);
        if (found != NULL && found != KEPT) {
            release(found);
        }
    }
}

static void *locate(const char *name, DWORD context) {
    void *made = KEPT;
    SetLastError(1234u);
    answer(name, CoCreateInstance(&LOCATOR, NULL, context, &IID_LOCATOR, &made));
    pointer("made", made);
    return made;
}

static void *connected(const char *name, void *locator, const unsigned short *path) {
    void *made = KEPT;
    answer(name, connect(locator, path, &made));
    pointer("made", made);
    return made;
}

static void get(const char *name, void *row, const unsigned short *property) {
    VARIANT value = {0xEEEE, {0xAAAA, 0xBBBB, 0xCCCC}, {0x1111u}, 0x2222u};
    SetLastError(1234u);
    answer(name, SLOT(GET, row, ROW_GET)(row, property, 0, &value, NULL, NULL));
    line("  type", value.type);
    line("  reserved", value.reserved[0] | value.reserved[1] | value.reserved[2]);
    line("  more", value.more);
    line("  filled", value.type == 8 && value.value.text != NULL && ((DWORD *)value.value.text)[-1] != 0);
    line("  clear", VariantClear(&value));
}

static void list(const char *name, void *services, const unsigned short *kind, LONG flags, const unsigned short *first, const unsigned short *second) {
    void *rows = KEPT, *row = KEPT;
    DWORD many = 0x55, result, turn;
    put(name);
    put("\r\n");
    answer(" create", instances(services, kind, flags, &rows));
    pointer("made", rows);
    if (rows == NULL || rows == KEPT) {
        return;
    }
    result = next(rows, &row, &many);
    answer(" next", result);
    line("  many", many);
    pointer("row", row);
    if (result == 0 && many == 1) {
        get(" first", row, first);
        if (second != NULL) {
            get(" second", row, second);
            faces(" row", row, 0);
        }
        answer(" row.release", release(row));
    }
    for (turn = 0; turn < 64; turn++) {
        row = KEPT;
        many = 0x55;
        result = next(rows, &row, &many);
        if (result != 0 || many == 0) {
            break;
        }
        release(row);
    }
    answer(" end", result);
    line("  many", many);
    pointer("row", row);
    if (second != NULL) {
        faces(" rows", rows, 1);
    }
    answer(" rows.release", release(rows));
}

void entry(void) {
    void *locator, *services, *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wmi: start\r\n");
    locate("cold", 1);
    line("initialize", CoInitialize(NULL));
    /* 初期化の後の最初の成功の最後のエラーは、初めて動かした実行ファイルかどうかで変わるので書かない。 */
    line("inprocess", CoCreateInstance(&LOCATOR, NULL, 1, &IID_LOCATOR, &locator));
    other = locate("all", 0x17);
    line("same", other == locator);
    answer("other.release", release(other));
    faces("locator", locator, 0);
    services = connected("connect.dot", locator, U("\\\\.\\root\\cimv2"));
    other = connected("connect.plain", locator, U("root\\cimv2"));
    line("same", other == services);
    answer("other.release", release(other));
    other = connected("connect.upper", locator, U("ROOT\\CIMV2"));
    answer("other.release", release(other));
    answer("blanket", blanket(services));
    answer("blanket.again", blanket(services));
    faces("services", services, 1);
    list("video", services, U("Win32_VideoController"), 0, U("PNPDeviceID"), U("DriverVersion"));
    list("board", services, U("Win32_BaseBoard"), 0x30, U("SerialNumber"), NULL);
    list("bios", services, U("Win32_BIOS"), 0x30, U("SerialNumber"), NULL);
    list("system", services, U("Win32_OperatingSystem"), 0x30, U("SerialNumber"), NULL);
    list("computer", services, U("win32_computersystem"), 0x30, U("Manufacturer"), U("model"));
    answer("services.release", release(services));
    answer("locator.release", release(locator));
    SetLastError(1234u);
    CoUninitialize();
    answer("uninitialize", 0);
    put("wmi: end\r\n");
    ExitProcess(42);
}
