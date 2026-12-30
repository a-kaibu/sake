/*
 * フォルダーのアイコンの場所と特別なフォルダーの縦断シナリオ (shell32 の SHGetFileInfoA・SHGetFolderPathW、kernel32 の IsBadWritePtr)。
 * 体験版 c02c の Inno Setup の子 trial.tmp は、フォルダーを選ぶ画面の絵のために SHGetFileInfoA ("c:\directory"、FILE_ATTRIBUTE_DIRECTORY、
 * SHGFI_ICONLOCATION | SHGFI_USEFILEATTRIBUTES) を呼び、IsBadWritePtr と SHGetFolderPathW を続ける。
 *
 * 各行の前に最後のエラーを 0x1234 にする。利用者ごとのフォルダーの道筋は、形だけを書く。
 */
#include "out.h"

typedef unsigned int UINT;

typedef struct {
    HANDLE icon;
    int index;
    DWORD attributes;
    char display[260];
    char type[80];
} FILEINFO;

IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, FILEINFO *info, UINT size, UINT flags);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD flags, unsigned short *path);
IMPORT BOOL WINAPI IsBadWritePtr(void *address, UINT size);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static FILEINFO info;
static unsigned short path[300];

static void note(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void icon(const char *name, LPCSTR file, DWORD attributes, UINT size, UINT flags) {
    int i;
    int touched = 0;
    unsigned char *bytes = (unsigned char *)&info;
    for (i = 0; i < (int)sizeof(info); i++) {
        bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    note(name, SHGetFileInfoA(file, attributes, &info, size, flags));
    put(" handle=");
    put_hex(info.icon == NULL ? 0u : (info.icon == (HANDLE)0xAAAAAAAAu ? 2u : 1u));
    put(" index=");
    put_hex((DWORD)info.index);
    put(" attributes=");
    put_hex(info.attributes);
    put(" display=");
    if ((unsigned char)info.display[0] == 0xAA) {
        put("(kept)");
    } else {
        put(info.display);
    }
    for (i = (int)length(info.display) + 1; i < 260 && (unsigned char)info.display[0] != 0xAA; i++) {
        if ((unsigned char)info.display[i] != 0xAA) {
            touched++;
        }
    }
    put(" tail=");
    put_hex((DWORD)touched);
    put(" type=");
    put_hex((unsigned char)info.type[0]);
    put(",");
    put_hex((unsigned char)info.type[79]);
    put("\r\n");
}

static void folder(const char *name, int id, DWORD flags, int shown) {
    int i;
    for (i = 0; i < 300; i++) {
        path[i] = 0xAAAA;
    }
    SetLastError(MARK);
    note(name, (DWORD)SHGetFolderPathW(NULL, id, NULL, flags, path));
    put(" path=");
    if (path[0] == 0xAAAA) {
        put("(kept)");
    } else {
        /* 利用者のフォルダの道筋は写さない。公開のものも、親のフォルダの名前を <users> と書く。 */
        static const char users[] = "C:\\Users\\";
        int skip = 0;
        int under = 1;
        for (i = 0; users[i] != 0; i++) {
            if (path[i] != (unsigned char)users[i]) {
                under = 0;
            }
        }
        if (under) {
            put("<users>\\");
        }
        for (i = under ? 9 : 0; i < 260 && path[i] != 0; i++) {
            char one[2];
            one[0] = path[i] < 0x80 ? (char)path[i] : '?';
            one[1] = 0;
            if (!shown && i >= 9 && !skip) {
                if (path[i] != '\\') {
                    continue;
                }
                skip = 1;
                put("<user>");
            }
            put(one);
        }
        if (!shown && !skip) {
            put("<user>");
        }
    }
    put("\r\n");
}

void entry(void) {
#ifndef _WIN64
    unsigned char *pages;
    static unsigned char buffer[64];
#endif
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shdir: start\r\n");
    icon("icon.trial", "c:\\directory", 0x10, 0x160, 0x1010);
    icon("icon.again", "c:\\directory", 0x10, 0x160, 0x1010);
    icon("icon.other", "x", 0x10, 0x160, 0x1010);
    icon("icon.empty", "", 0x10, 0x160, 0x1010);
    icon("icon.open", "c:\\directory", 0x10, 0x160, 0x1012);
    icon("icon.small", "c:\\directory", 0x10, 0x160, 0x1011);
    icon("icon.size_zero", "c:\\directory", 0x10, 0, 0x1010);
    icon("icon.missing", "c:\\sake no such directory", 0x10, 0x160, 0x1000);
    /* IsBadWritePtr は x64 の表にまだ無いので、32 ビットだけが続ける。 */
#ifndef _WIN64
    SetLastError(MARK);
    note("write.good", (DWORD)IsBadWritePtr(buffer, 64));
    note("write.null", (DWORD)IsBadWritePtr(NULL, 4));
    note("write.null_zero", (DWORD)IsBadWritePtr(NULL, 0));
    note("write.code", (DWORD)IsBadWritePtr((void *)entry, 4));
    note("write.code_zero", (DWORD)IsBadWritePtr((void *)entry, 0));
    note("write.wraps", (DWORD)IsBadWritePtr(buffer, 0xFFFFFFFFu));
    pages = (unsigned char *)VirtualAlloc(NULL, 0x2000, 0x2000, 4);
    VirtualAlloc(pages, 0x1000, 0x1000, 4);
    pages[0] = 0x5A;
    SetLastError(MARK);
    note("write.committed", (DWORD)IsBadWritePtr(pages, 0x1000));
    note("write.past", (DWORD)IsBadWritePtr(pages, 0x1001));
    note("write.reserved", (DWORD)IsBadWritePtr(pages + 0x1000, 1));
    note("write.kept", pages[0]);
#endif
    folder("folder.windows", 0x24, 0, 1);
    folder("folder.system", 0x25, 0, 1);
    folder("folder.system_x86", 0x29, 0, 1);
    folder("folder.program_files", 0x26, 0, 1);
    folder("folder.program_files_x86", 0x2A, 0, 1);
    folder("folder.common_files", 0x2B, 0, 1);
    folder("folder.common_files_x86", 0x2C, 0, 1);
    folder("folder.fonts", 0x14, 0, 1);
    folder("folder.common_appdata", 0x23, 0, 1);
    folder("folder.common_documents", 0x2E, 0, 1);
    folder("folder.common_programs", 0x17, 0, 1);
    folder("folder.common_start_menu", 0x16, 0, 1);
    folder("folder.common_startup", 0x18, 0, 1);
    folder("folder.common_desktop", 0x19, 0, 1);
    folder("folder.common_templates", 0x2D, 0, 1);
    folder("folder.personal", 0x05, 0, 0);
    folder("folder.appdata", 0x1A, 0, 0);
    folder("folder.local_appdata", 0x1C, 0, 0);
    folder("folder.desktop", 0x10, 0, 0);
    folder("folder.programs", 0x02, 0, 0);
    folder("folder.start_menu", 0x0B, 0, 0);
    folder("folder.profile", 0x28, 0, 0);
    folder("folder.create_appdata", 0x801A, 0, 0);
    folder("folder.windows_default", 0x24, 1, 1);
    folder("folder.windows_flags", 0x24, 2, 1);
    folder("folder.virtual", 0x11, 0, 1);
    folder("folder.unknown", 0x3F, 0, 1);
    put("shdir: end\r\n");
    ExitProcess(42);
}
