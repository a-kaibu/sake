/*
 * 自分のプロセスと機械を調べる関数: GetProcessWorkingSetSize・SetProcessWorkingSetSize・GetThreadUILanguage・
 * GetSystemPowerStatus・QueryFullProcessImageNameA・W・CheckRemoteDebuggerPresent・GetProcessIdOfThread・
 * VerifyVersionInfoA。
 *
 * 一行は `名前.番号=答え error=最後のエラー (前に 1234)` と書かれた値。実行した場所で変わる道筋は、GetModuleFileNameW との
 * 関係だけを出す。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT BOOL WINAPI GetProcessWorkingSetSize(HANDLE process, SIZE_T *least, SIZE_T *most);
IMPORT BOOL WINAPI SetProcessWorkingSetSize(HANDLE process, SIZE_T least, SIZE_T most);
IMPORT unsigned short WINAPI GetThreadUILanguage(void);
IMPORT BOOL WINAPI SetThreadPreferredUILanguages(DWORD flags, const WCHAR16 *list, DWORD *count);
IMPORT BOOL WINAPI SetThreadLocale(DWORD locale);
IMPORT BOOL WINAPI GetSystemPowerStatus(unsigned char *status);
IMPORT BOOL WINAPI QueryFullProcessImageNameW(HANDLE process, DWORD flags, WCHAR16 *name, DWORD *size);
IMPORT BOOL WINAPI QueryFullProcessImageNameA(HANDLE process, DWORD flags, char *name, DWORD *size);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR16 *name, DWORD size);
IMPORT BOOL WINAPI CheckRemoteDebuggerPresent(HANDLE process, BOOL *present);
IMPORT DWORD WINAPI GetProcessIdOfThread(HANDLE thread);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT BOOL WINAPI VerifyVersionInfoA(void *info, DWORD type, unsigned long long condition);
IMPORT unsigned long long WINAPI VerSetConditionMask(unsigned long long mask, DWORD type, unsigned char condition);

#define MARK 1234u
#define ROOM 600

static WCHAR16 wide[ROOM], module[ROOM];
static char narrow[ROOM];

static void head(const char *name, DWORD index, DWORD got, DWORD error) {
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void working(DWORD index, HANDLE process) {
    SIZE_T least = 0xCCCCCCCCu, most = 0xCCCCCCCCu;
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = GetProcessWorkingSetSize(process, &least, &most);
    error = GetLastError();
    head("get", index, (DWORD)got, error);
    field("least", (DWORD)least);
    field("most", (DWORD)most);
    put("\r\n");
}

static void resize(DWORD index, HANDLE process, SIZE_T least, SIZE_T most) {
    BOOL got;
    SetLastError(MARK);
    got = SetProcessWorkingSetSize(process, least, most);
    head("set", index, (DWORD)got, GetLastError());
    put("\r\n");
    working(index, GetCurrentProcess());
}

static void sizes(void) {
    HANDLE self = GetCurrentProcess();
    working(0, self);
    resize(1, self, 0x100000u, 0x400000u);
    resize(2, self, (SIZE_T)-1, (SIZE_T)-1);
    resize(3, self, 0x400000u, 0x100000u);
    resize(4, self, 0, 0x400000u);
    resize(5, self, 0x100000u, 0);
    resize(6, self, 1u, 2u);
    resize(7, self, 0x1000u, 0x100000u);
    resize(8, self, 0x100000u, 0x100000u);
    resize(9, self, 0x100000u, 0x100fffu);
    resize(10, self, 0x100001u, 0x500001u);
    resize(11, self, 0x100000u, 0x7fffffffu);
    resize(12, self, 0x7fff0000u, 0x7fff8000u);
    resize(13, self, (SIZE_T)-1, 0x400000u);
    resize(14, self, 0x32000u, 0x159000u);
    resize(15, (HANDLE)0x1234, 0x100000u, 0x400000u);
    working(16, (HANDLE)0x1234);
    working(17, GetCurrentThread());
}

static void languages(void) {
    DWORD count = 0;
    SetLastError(MARK);
    head("ui", 0, GetThreadUILanguage(), GetLastError());
    put("\r\n");
    SetThreadPreferredUILanguages(8u, (const WCHAR16 *)u"fr-FR\0", &count);
    head("ui", 1, GetThreadUILanguage(), GetLastError());
    put("\r\n");
    SetThreadPreferredUILanguages(8u, (const WCHAR16 *)u"xx-XX\0", &count);
    head("ui", 2, GetThreadUILanguage(), GetLastError());
    put("\r\n");
    SetThreadPreferredUILanguages(8u, NULL, &count);
    SetThreadLocale(0x040c);
    head("ui", 3, GetThreadUILanguage(), GetLastError());
    put("\r\n");
    SetThreadLocale(0x0409);
}

static void image(const char *name, DWORD index, HANDLE process, DWORD flags, DWORD room, BOOL ascii) {
    DWORD size = room, error, length_ = GetModuleFileNameW(NULL, module, ROOM), i, same = 1;
    BOOL got;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
        narrow[i] = (char)0xCC;
    }
    SetLastError(MARK);
    got = ascii ? QueryFullProcessImageNameA(process, flags, narrow, &size)
                : QueryFullProcessImageNameW(process, flags, wide, &size);
    error = GetLastError();
    head(name, index, (DWORD)got, error);
    field("size_minus_length", size - length_);
    field("size_is_room", size == room);
    for (i = 0; i <= length_; i++) {
        if ((ascii ? (WCHAR16)(unsigned char)narrow[i] : wide[i]) != module[i]) {
            same = 0;
        }
    }
    field("same", same);
    field("first", ascii ? (unsigned char)narrow[0] == module[0] ? 1u : (unsigned char)narrow[0] : wide[0] == module[0] ? 1u : wide[0]);
    put("\r\n");
}

static void images(void) {
    HANDLE self = GetCurrentProcess();
    DWORD length_ = GetModuleFileNameW(NULL, module, ROOM), size;
    int ascii;
    for (ascii = 0; ascii < 2; ascii++) {
        const char *name = ascii ? "a" : "w";
        image(name, 0, self, 0, ROOM, ascii);
        image(name, 1, self, 0, length_ + 1, ascii);
        image(name, 2, self, 0, length_, ascii);
        image(name, 3, self, 0, 1, ascii);
        image(name, 4, self, 0, 0, ascii);
        image(name, 5, self, 2, ROOM, ascii);
        image(name, 6, (HANDLE)0x1234, 0, ROOM, ascii);
        image(name, 7, GetCurrentThread(), 0, ROOM, ascii);
    }
    size = ROOM;
    SetLastError(MARK);
    head("native", 0, (DWORD)QueryFullProcessImageNameW(self, 1, wide, &size), GetLastError());
    field("device", wide[0] == '\\' && wide[1] == 'D' && wide[2] == 'e' && wide[3] == 'v' && wide[4] == 'i' && wide[5] == 'c' && wide[6] == 'e' && wide[7] == '\\');
    field("same_tail", size > 5 && wide[size - 1] == module[length_ - 1] && wide[size - 5] == module[length_ - 5]);
    field("terminated", wide[size] == 0);
    put("\r\n");
}

static void debugger(DWORD index, HANDLE process, BOOL *present) {
    BOOL got;
    if (present != NULL) {
        *present = 77;
    }
    SetLastError(MARK);
    got = CheckRemoteDebuggerPresent(process, present);
    head("debugger", index, (DWORD)got, GetLastError());
    if (present != NULL) {
        field("present", (DWORD)*present);
    }
    put("\r\n");
}

static void owner(DWORD index, HANDLE thread) {
    DWORD got, error;
    SetLastError(MARK);
    got = GetProcessIdOfThread(thread);
    error = GetLastError();
    head("owner", index, got != 0 && got == GetCurrentProcessId() ? 1u : got, error);
    put("\r\n");
}

static void version(DWORD index, DWORD bytes_, DWORD major, DWORD minor, DWORD build, DWORD type, unsigned char condition) {
    static unsigned char info[156];
    unsigned long long mask = 0;
    DWORD bit;
    for (bit = 0; bit < 156; bit++) {
        info[bit] = 0;
    }
    *(DWORD *)&info[0] = bytes_;
    *(DWORD *)&info[4] = major;
    *(DWORD *)&info[8] = minor;
    *(DWORD *)&info[12] = build;
    for (bit = 1; bit <= 0x80; bit <<= 1) {
        if (type & bit) {
            mask = VerSetConditionMask(mask, bit, condition);
        }
    }
    SetLastError(MARK);
    head("version", index, (DWORD)VerifyVersionInfoA(info, type, mask), GetLastError());
    put("\r\n");
}

static void power(void) {
    unsigned char status[12];
    int i;
    BOOL got;
    for (i = 0; i < 12; i++) {
        status[i] = 0xCC;
    }
    SetLastError(MARK);
    got = GetSystemPowerStatus(status);
    head("power", 0, (DWORD)got, GetLastError());
    field("line", status[0]);
    field("flag", status[1]);
    field("percent", status[2]);
    field("saver", status[3]);
    field("life", *(DWORD *)&status[4]);
    field("full", *(DWORD *)&status[8]);
    put("\r\n");
}

void entry(void) {
    BOOL present;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("procinfo: start\r\n");
    sizes();
    languages();
    images();
    debugger(0, GetCurrentProcess(), &present);
    debugger(1, (HANDLE)0x1234, &present);
    debugger(2, NULL, &present);
    debugger(3, GetCurrentThread(), &present);
    debugger(4, GetCurrentProcess(), NULL);
    owner(0, GetCurrentThread());
    owner(1, GetCurrentProcess());
    owner(2, (HANDLE)0x1234);
    owner(3, NULL);
    version(0, 156, 6, 0, 0, 2, 3);
    version(1, 156, 99, 0, 0, 2, 3);
    version(2, 156, 6, 2, 9200, 7, 1);
    version(3, 156, 6, 2, 0, 0, 3);
    version(4, 148, 6, 0, 0, 2, 3);
    version(5, 276, 6, 0, 0, 2, 3);
    version(6, 0, 6, 0, 0, 2, 3);
    power();
    SetLastError(MARK);
    head("power", 1, (DWORD)GetSystemPowerStatus(NULL), GetLastError());
    put("\r\n");
    ExitProcess(42);
}
