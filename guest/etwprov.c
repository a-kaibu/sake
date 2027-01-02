/*
 * ETW の提供者の関数 (advapi32 の EventRegister・EventUnregister・EventSetInformation・EventEnabled・
 * EventProviderEnabled・EventWrite・EventWriteTransfer・EventWriteEx・EventWriteString・EventActivityIdControl)。
 * 追跡のセッションが無いときの答えと、出力の値を書く。
 */
#include "out.h"

typedef unsigned long long REGHANDLE;
typedef unsigned short WCHAR;

typedef struct {
    unsigned long first;
    unsigned short second;
    unsigned short third;
    unsigned char rest[8];
} PROVIDER;

typedef struct {
    unsigned short id;
    unsigned char version;
    unsigned char channel;
    unsigned char level;
    unsigned char opcode;
    unsigned short task;
    unsigned long long keyword;
} DESCRIPTOR;

typedef unsigned char UCHAR;

IMPORT DWORD WINAPI EventRegister(const void *provider, void *callback, void *context, REGHANDLE *handle);
IMPORT DWORD WINAPI EventUnregister(REGHANDLE handle);
IMPORT DWORD WINAPI EventSetInformation(REGHANDLE handle, DWORD class, void *information, DWORD length);
IMPORT UCHAR WINAPI EventEnabled(REGHANDLE handle, const void *descriptor);
IMPORT UCHAR WINAPI EventProviderEnabled(REGHANDLE handle, UCHAR level, unsigned long long keyword);
IMPORT DWORD WINAPI EventWrite(REGHANDLE handle, const void *descriptor, DWORD count, void *data);
IMPORT DWORD WINAPI EventWriteTransfer(REGHANDLE handle, const void *descriptor, const void *activity, const void *related, DWORD count, void *data);
IMPORT DWORD WINAPI EventWriteEx(REGHANDLE handle, const void *descriptor, unsigned long long filter, DWORD flags, const void *activity, const void *related, DWORD count, void *data);
IMPORT DWORD WINAPI EventWriteString(REGHANDLE handle, UCHAR level, unsigned long long keyword, const WCHAR *text);
IMPORT DWORD WINAPI EventActivityIdControl(DWORD code, void *activity);

#define MARK 1234

static const PROVIDER probe = {0x5a1c0de5, 0x1111, 0x2222, {1, 2, 3, 4, 5, 6, 7, 8}};
static const DESCRIPTOR event = {1, 0, 0, 4, 0, 0, 0};
static PROVIDER activity;
static unsigned char traits[8] = {8, 0, 's', 'a', 'k', 'e', 0, 0};

static void status(const char *label, unsigned long answer) {
    unsigned long error = GetLastError();
    put(label);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void handle_value(const char *label, REGHANDLE handle) {
    put(label);
    put(" set=");
    put_hex(handle != 0);
    put(" all=");
    put_hex(handle == ~0ULL);
    put("\r\n");
}

#define CALL(label, expression) do { SetLastError(MARK); status(label, (unsigned long)(expression)); } while (0)

void entry(void) {
    static const WCHAR text[] = {'h', 'i', 0};
    REGHANDLE first = 5;
    REGHANDLE second = 5;
    REGHANDLE third = 5;
    unsigned long i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CALL("null_guid", EventRegister(NULL, NULL, NULL, &third));
    handle_value("null_guid_handle", third);
    CALL("register", EventRegister(&probe, NULL, NULL, &first));
    handle_value("first", first);
    CALL("register_again", EventRegister(&probe, NULL, NULL, &second));
    put("distinct=");
    put_hex(first != second);
    put("\r\n");
    CALL("set_traits", EventSetInformation(first, 2, traits, sizeof(traits)));
    CALL("set_traits_again", EventSetInformation(first, 2, traits, sizeof(traits)));
    for (i = 0; i < 8; i++) {
        put("set.");
        put_hex(i);
        CALL("", EventSetInformation(second, i, NULL, 0));
    }
    CALL("enabled", EventEnabled(first, &event));
    CALL("provider_enabled", EventProviderEnabled(first, 4, 0));
    CALL("write", EventWrite(first, &event, 0, NULL));
    CALL("write_transfer", EventWriteTransfer(first, &event, NULL, NULL, 0, NULL));
    CALL("write_ex", EventWriteEx(first, &event, 0, 0, NULL, NULL, 0, NULL));
    CALL("write_string", EventWriteString(first, 4, 0, text));
    CALL("write_null_descriptor", EventWrite(first, NULL, 0, NULL));
    CALL("write_many", EventWrite(first, &event, 129, NULL));
    CALL("write_null_data", EventWrite(first, &event, 1, NULL));
    CALL("write_zero", EventWrite(0, &event, 0, NULL));
    CALL("write_bad", EventWrite(0x123456789ULL, &event, 0, NULL));
    CALL("enabled_zero", EventEnabled(0, &event));
    CALL("set_zero", EventSetInformation(0, 2, traits, sizeof(traits)));
    CALL("activity_create", EventActivityIdControl(3, &activity));
    put("activity_set=");
    put_hex(activity.first != 0 || activity.second != 0);
    put("\r\n");
    CALL("activity_get", EventActivityIdControl(1, &activity));
    put("activity_current=");
    put_hex(activity.first);
    put("\r\n");
    CALL("activity_code0", EventActivityIdControl(0, &activity));
    CALL("activity_code6", EventActivityIdControl(6, &activity));
    CALL("activity_null", EventActivityIdControl(1, NULL));
    CALL("unregister", EventUnregister(first));
    CALL("unregister_again", EventUnregister(first));
    CALL("write_closed", EventWrite(first, &event, 0, NULL));
    CALL("unregister_zero", EventUnregister(0));
    CALL("unregister_second", EventUnregister(second));
    put("etwprov: exit\r\n");
    ExitProcess(42);
}
