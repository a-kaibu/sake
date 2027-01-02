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
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI VerifyVersionInfoA(void *info, DWORD type, unsigned long long condition);
IMPORT BOOL WINAPI VerifyVersionInfoW(void *info, DWORD type, unsigned long long condition);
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
    resize(18, self, 0x100800u, 0x100400u);
    resize(19, self, 0x200000u, 0x1fffffu);
    resize(20, self, 0x100000u, (SIZE_T)-1);
    resize(21, self, 0x13000u, 0x13000u);
    resize(22, self, 0x80000000u, 0x90000000u);
    resize(23, self, 0xffffe000u, 0xfffff000u);
    resize(24, self, 0x32000u, 0x159000u);
    resize(15, (HANDLE)0x1234, 0x100000u, 0x400000u);
    working(16, (HANDLE)0x1234);
    working(17, GetCurrentThread());
}

static void ui(DWORD index, DWORD got) {
    DWORD error = GetLastError();
    head("ui", index, got, error);
    put("\r\n");
}

static void changed(DWORD index, const WCHAR16 *list) {
    DWORD count = 0, error;
    BOOL got;
    SetLastError(MARK);
    got = SetThreadPreferredUILanguages(8u, list, &count);
    error = GetLastError();
    head("ui.set", index, (DWORD)got, error);
    field("count", count);
    put("\r\n");
    SetLastError(MARK);
    ui(index, GetThreadUILanguage());
}

static void languages(void) {
    SetLastError(MARK);
    ui(0, GetThreadUILanguage());
    changed(1, (const WCHAR16 *)u"fr-FR\0");
    changed(2, (const WCHAR16 *)u"xx-XX\0");
    changed(3, NULL);
    changed(4, (const WCHAR16 *)u"en-GB\0fr-FR\0");
    changed(5, NULL);
    SetThreadLocale(0x040c);
    SetLastError(MARK);
    ui(6, GetThreadUILanguage());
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
    /* 3 番からは入れ物の大きさが道筋の長さによらない場面で、大きさの所に残った値をそのまま出す。 */
    if (index < 3) {
        field("size_minus_length", size - length_);
    } else {
        field("size", size);
    }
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
    {
        BOOL got = QueryFullProcessImageNameW(self, 1, wide, &size);
        DWORD error = GetLastError();
        head("native", 0, (DWORD)got, error);
    }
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
    {
        BOOL got;
        DWORD error;
        SetLastError(MARK);
        got = VerifyVersionInfoA(info, type, mask);
        error = GetLastError();
        head("version", index, (DWORD)got, error);
        put("\r\n");
    }
}

static void rights(void) {
    static const DWORD access[] = {0x100u, 0x200u, 0x400u, 0x1000u, 0x500u, 0x600u, 0x1100u, 0x00100000u, 0x0001u};
    DWORD i, size, error;
    BOOL got, present;
    for (i = 0; i < 9; i++) {
        HANDLE process = OpenProcess(access[i], 0, GetCurrentProcessId());
        working(100 + i, process);
        SetLastError(MARK);
        got = SetProcessWorkingSetSize(process, 0x32000u, 0x159000u);
        error = GetLastError();
        head("set", 100 + i, (DWORD)got, error);
        put("\r\n");
        size = ROOM;
        SetLastError(MARK);
        got = QueryFullProcessImageNameW(process, 0, wide, &size);
        error = GetLastError();
        head("image", 100 + i, (DWORD)got, error);
        put("\r\n");
        present = 77;
        SetLastError(MARK);
        got = CheckRemoteDebuggerPresent(process, &present);
        error = GetLastError();
        head("debugger", 100 + i, (DWORD)got, error);
        field("present", (DWORD)present);
        put("\r\n");
        CloseHandle(process);
    }
}

/* major・minor・build・platform・サービスパックの major を `value` にして、条件 `condition` で A と W の両方を聞く。 */
static void both(DWORD index, DWORD type, DWORD value, unsigned char condition) {
    static unsigned char info[284];
    unsigned long long mask = 0;
    DWORD bit, wide_, error;
    BOOL got;
    for (wide_ = 0; wide_ < 2; wide_++) {
        for (bit = 0; bit < 284; bit++) {
            info[bit] = 0;
        }
        *(DWORD *)&info[0] = wide_ ? 284u : 156u;
        *(DWORD *)&info[4] = value;
        *(DWORD *)&info[8] = value;
        *(DWORD *)&info[12] = value;
        *(DWORD *)&info[16] = value;
        *(unsigned short *)&info[wide_ ? 276 : 148] = (unsigned short)value;
        mask = 0;
        for (bit = 1; bit <= 0x80; bit <<= 1) {
            if (type & bit) {
                mask = VerSetConditionMask(mask, bit, condition);
            }
        }
        SetLastError(MARK);
        got = wide_ ? VerifyVersionInfoW(info, type, mask) : VerifyVersionInfoA(info, type, mask);
        error = GetLastError();
        head(wide_ ? "bothw" : "botha", index, (DWORD)got, error);
        put("\r\n");
    }
}

static void conditions(void) {
    static const DWORD types[] = {1u, 2u, 4u, 8u, 0x20u};
    static const DWORD values[] = {0u, 2u, 5u, 6u, 99u, 9200u};
    DWORD i, j;
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 6; j++) {
            both(100 * i + j, types[i], values[j], 0);
        }
    }
    both(900, 0x20u, 0, 3);
    both(901, 0x20u, 1, 3);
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
    version(3, 156, 6, 2, 0, 0, 3);
    version(4, 148, 6, 0, 0, 2, 3);
    version(5, 276, 6, 0, 0, 2, 3);
    version(6, 0, 6, 0, 0, 2, 3);
    version(7, 156, 99, 0, 0, 0, 3);
    version(8, 156, 99, 0, 0, 2, 0);
    version(9, 156, 6, 2, 9200, 4, 3);
    version(10, 156, 0, 0, 0, 8, 1);
    conditions();
    rights();
    power();
    ExitProcess(42);
}
