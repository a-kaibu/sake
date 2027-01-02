/*
 * 一時の計測: Windows が元から持つ HKLM\Software\Classes のキーの中身を下まで全部書く。
 */
#include "win.h"
#include "out.h"

IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *size, DWORD *reserved, char *class_name, DWORD *class_size, void *time);
IMPORT LONG WINAPI RegEnumValueA(HANDLE key, DWORD index, char *name, DWORD *size, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *data_size);

#define HKLM ((HANDLE)(__INTPTR_TYPE__)(int)0x80000002u)

static char path[1024];
static unsigned char data[4096];

static void hex_byte(unsigned char byte) {
    char two[3];
    two[0] = "0123456789abcdef"[byte >> 4];
    two[1] = "0123456789abcdef"[byte & 15];
    two[2] = 0;
    put(two);
}

static void dumped(HANDLE key, int length, int depth) {
    char name[256];
    DWORD i;
    for (i = 0; i < 64; i++) {
        DWORD size = sizeof(name), type = 0, bytes = sizeof(data) - 1, k;
        LONG result = RegEnumValueA(key, i, name, &size, 0, &type, data, &bytes);
        if (result != 0) {
            break;
        }
        data[bytes] = 0;
        put("V|");
        put(path);
        put("|");
        put(name);
        put("|");
        put_hex(type);
        put("|");
        if (type == 1 || type == 2) {
            put((const char *)data);
        } else {
            for (k = 0; k < bytes && k < 128; k++) {
                hex_byte(data[k]);
            }
        }
        put("\r\n");
    }
    for (i = 0; i < 48 && depth < 6; i++) {
        DWORD size = sizeof(name);
        HANDLE sub = 0;
        int at = length, k = 0;
        if (RegEnumKeyExA(key, i, name, &size, 0, 0, 0, 0) != 0) {
            break;
        }
        path[at++] = '\\';
        while (name[k] != 0 && at < 1000) {
            path[at++] = name[k++];
        }
        path[at] = 0;
        put("K|");
        put(path);
        put("\r\n");
        if (RegOpenKeyExA(key, name, 0, 0x20019, &sub) == 0) {
            dumped(sub, at, depth + 1);
            RegCloseKey(sub);
        }
        path[length] = 0;
    }
}

static const char *const roots[] = {
    ".txt", ".exe", ".lnk", ".bat", ".cmd", ".com", ".dll", ".ini", ".log", ".inf", ".xml", ".htm", ".html", ".jpg", ".jpeg", ".png",
    ".bmp", ".gif", ".ico", ".zip", ".wav", ".mp3", ".mp4", ".avi", ".pdf", ".rtf", ".url", ".chm", ".hlp", ".msi", ".reg", ".sys",
    "txtfile", "exefile", "lnkfile", "batfile", "cmdfile", "comfile", "dllfile", "inifile", "inffile", "xmlfile", "htmlfile",
    "jpegfile", "pngfile", "giffile", "Paint.Picture", "icofile", "regfile", "InternetShortcut", "Msi.Package", "chm.file",
    "*", "AllFilesystemObjects", "Directory", "Folder", "Drive", "Unknown", "SystemFileAssociations\\text", "SystemFileAssociations\\image",
    "MIME\\Database\\Content Type\\text/plain", "MIME\\Database\\Content Type\\image/png", "MIME\\Database\\Content Type\\text/html",
    "CLSID\\{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "CLSID\\{645FF040-5081-101B-9F08-00AA002F954E}",
    "CLSID\\{00021401-0000-0000-C000-000000000046}", "CLSID\\{0000002F-0000-0000-C000-000000000046}",
};

void entry(void) {
    DWORD r;
    out = GetStdHandle((DWORD)-11);
    for (r = 0; r < sizeof(roots) / sizeof(roots[0]); r++) {
        HANDLE key = 0;
        int n = 0, k;
        const char *classes = "Software\\Classes\\";
        char full[256];
        LONG result;
        for (k = 0; classes[k] != 0; k++) {
            full[n++] = classes[k];
        }
        for (k = 0; roots[r][k] != 0; k++) {
            full[n++] = roots[r][k];
            path[k] = roots[r][k];
        }
        full[n] = 0;
        path[k] = 0;
        result = RegOpenKeyExA(HKLM, full, 0, 0x20019, &key);
        put("R|");
        put(path);
        put("|");
        put_hex((DWORD)result);
        put("\r\n");
        if (result == 0) {
            dumped(key, k, 0);
            RegCloseKey(key);
        }
    }
    put("classdefaults: end\r\n");
    ExitProcess(42);
}
