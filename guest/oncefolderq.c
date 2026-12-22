/* プロセスで初めの特別なフォルダーの問い合わせ: 版の情報の名前をたどる UTF-16 の問い合わせの後の文書 (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

IMPORT BOOL WINAPI VerQueryValueW(const void *block, const WCHAR *sub, void **value, DWORD *len);

/* 子の無い VS_VERSIONINFO。 */
static const struct {
    unsigned short size, value_size, kind;
    WCHAR key[17];
    DWORD fixed[13];
    DWORD room[64];
} block = {92, 52, 0, L"VS_VERSION_INFO", {0xFEEF04BDu, 0x00010000u}, {0}};

static void calls(void) {
    void *value;
    DWORD len;
    answer("version.root", (DWORD)VerQueryValueW(&block, L"\\", &value, &len));
    answer("version.missing", (DWORD)VerQueryValueW(&block, L"\\VarFileInfo\\Translation", &value, &len));
    folder("folder.personal", 5);
    folder("folder.personal", 5);
    local_low();
}
