/*
 * 生の入力の装置の情報 (user32 の GetRawInputDeviceInfoA・W) と、GetRawInputBuffer。装置の名前と数値は機械で違うので、
 * 返り値・大きさの関係・最後のエラーだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct { HANDLE device; DWORD type; } DEVICE;

IMPORT UINT WINAPI GetRawInputDeviceList(DEVICE *list, UINT *count, UINT size);
IMPORT UINT WINAPI GetRawInputDeviceInfoA(HANDLE device, UINT command, void *data, UINT *size);
IMPORT UINT WINAPI GetRawInputDeviceInfoW(HANDLE device, UINT command, void *data, UINT *size);
IMPORT UINT WINAPI GetRawInputBuffer(void *data, UINT *size, UINT header);

#define MARK 1234u
/* RAWINPUTHEADER の大きさ (32 ビットは 16、x64 は 24)。 */
#define HEADER ((UINT)(8 + 2 * sizeof(void *)))
#define NAME 0x20000007u
#define INFO 0x2000000Bu
#define PREPARSED 0x20000005u

static DEVICE devices[256];
static DWORD room[1024];
static UINT size;

static void answered(const char *name, UINT returned, DWORD was) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex(returned);
    put(" error=");
    put_hex(error);
    /* 大きさは、問い合わせた値と同じかと、0 かだけ。 */
    put(" kept=");
    put_hex(size == was);
    put(" zero=");
    put_hex(size == 0);
    put("\r\n");
}

static void ask(const char *name, int wide, HANDLE device, UINT command, void *data, UINT given) {
    UINT returned;
    size = given;
    SetLastError(MARK);
    returned = wide ? GetRawInputDeviceInfoW(device, command, data, &size) : GetRawInputDeviceInfoA(device, command, data, &size);
    answered(name, returned, given);
}

static void named(int wide, HANDLE device) {
    UINT needed, i;
    char *narrow = (char *)room;
    unsigned short *units = (unsigned short *)room;
    ask("name.size", wide, device, NAME, NULL, 0);
    needed = size;
    line("name.positive", needed > 1 && needed < 512);
    ask("name.short", wide, device, NAME, room, 1);
    line("name.short.needed", size == needed);
    for (i = 0; i < 1024; i++) {
        room[i] = 0x55555555u;
    }
    size = 2048;
    SetLastError(MARK);
    i = wide ? GetRawInputDeviceInfoW(device, NAME, room, &size) : GetRawInputDeviceInfoA(device, NAME, room, &size);
    {
        UINT length = 0;
        while (length < 2047 && (wide ? units[length] != 0 : narrow[length] != 0)) {
            length++;
        }
        line("name.got.is_length", i == length);
        line("name.got.is_length_and_end", i == length + 1);
        line("name.needed.is_length_and_end", needed == length + 1);
        line("name.needed.is_twice", needed == 2 * (length + 1));
        line("name.end", wide ? units[length] : (DWORD)(unsigned char)narrow[length]);
        ask("name.exact", wide, device, NAME, room, length + 1);
        ask("name.one_less", wide, device, NAME, room, length);
        line("name.one_less.size", size == needed);
    }
    line("name.got.is_needed", i == needed);
    line("name.got.size_is_given", size == 2048);
    line("name.got.error", GetLastError());
    line("name.got.device_path", wide ? units[0] == '\\' && units[1] == '\\' && units[2] == '?' && units[3] == '\\'
                                      : narrow[0] == '\\' && narrow[1] == '\\' && narrow[2] == '?' && narrow[3] == '\\');
}

static void info(int wide, HANDLE device, DWORD type) {
    UINT i;
    ask("info.size", wide, device, INFO, NULL, 0);
    line("info.size.is_32", size == 32);
    ask("info.short", wide, device, INFO, room, 31);
    line("info.short.needed", size == 32);
    for (i = 0; i < 8; i++) {
        room[i] = 0;
    }
    room[0] = 32;
    ask("info.got", wide, device, INFO, room, 32);
    line("info.cb", room[0]);
    line("info.type_matches", room[1] == type);
    room[0] = 0;
    ask("info.no_cb", wide, device, INFO, room, 32);
    ask("preparsed", wide, device, PREPARSED, NULL, 0);
    ask("command", wide, device, 5, NULL, 0);
    ask("command.buffer", wide, device, 5, room, 512);
}

void entry(void) {
    UINT count = 256, held, i, wide;
    int seen[3] = {0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    held = GetRawInputDeviceList(devices, &count, sizeof(DEVICE));
    line("list.ok", held != 0xFFFFFFFFu);
    for (i = 0; i < held && held != 0xFFFFFFFFu; i++) {
        DWORD type = devices[i].type;
        if (type > 1 || seen[type]) {
            continue;
        }
        seen[type] = 1;
        for (wide = 0; wide < 2; wide++) {
            put(type == 0 ? "[mouse" : "[keyboard");
            put(wide ? " W]\r\n" : " A]\r\n");
            named((int)wide, devices[i].device);
            info((int)wide, devices[i].device, type);
        }
    }
    put("[bad]\r\n");
    ask("no_device", 0, NULL, NAME, NULL, 0);
    ask("bad_device", 0, (HANDLE)0x7FFF1234, NAME, NULL, 0);
    ask("bad_device.info", 1, (HANDLE)0x7FFF1234, INFO, room, 32);
    ask("bad_command", 0, (HANDLE)0x7FFF1234, 5, NULL, 0);
    put("[buffer]\r\n");
    size = 77;
    SetLastError(MARK);
    answered("size", GetRawInputBuffer(NULL, &size, HEADER), 77);
    line("size.value", size);
    size = 4096;
    SetLastError(MARK);
    answered("read", GetRawInputBuffer(room, &size, HEADER), 4096);
    size = 77;
    SetLastError(MARK);
    answered("header", GetRawInputBuffer(NULL, &size, HEADER + 1), 77);
    size = 0;
    SetLastError(MARK);
    answered("zero_room", GetRawInputBuffer(room, &size, HEADER), 0);
    ExitProcess(42);
}
