#include "internal.h"

/* ---- 多バイトの文字の種類 (_setmbcp・_getmbcp・_ismbblead) -------------------------------------
 * 多バイトのコードページはプロセスに一つで、始まりに _setmbcp(_MB_CP_ANSI) で GetACP のコードページに
 * する。先行バイトは GetCPInfo の LeadByte の範囲。 */

typedef struct {
    DWORD max_char_size;
    unsigned char default_char[2];
    unsigned char lead_byte[12];
} CPINFO;

IMPORT DWORD WINAPI GetACP(void);
IMPORT BOOL WINAPI GetCPInfo(DWORD cp, CPINFO *info);

/* _setmbcp の名前 (msvcrt の mbctype.h)。 */
#define MB_CP_SBCS 0
#define MB_CP_OEM (-2)
#define MB_CP_ANSI (-3)
#define MB_CP_LOCALE (-4)
/* _mbctype の先行バイトの印 (_M1)。 */
#define LEAD_BIT 0x04

static int mb_code_page;
static unsigned char mb_lead[256];

int _setmbcp(int code_page) {
    CPINFO info;
    int i;
    int result = 0;
    if (code_page == MB_CP_OEM || code_page == MB_CP_LOCALE) {
        CrtUnsupported("_setmbcp", "_MB_CP_OEM・_MB_CP_LOCALE");
    }
    if (code_page == MB_CP_ANSI) {
        code_page = (int)GetACP();
    }
    lock_number(MB_CP_LOCK);
    if (code_page == MB_CP_SBCS) {
        memset(mb_lead, 0, sizeof mb_lead);
        mb_code_page = MB_CP_SBCS;
    } else if (!GetCPInfo((DWORD)code_page, &info)) {
        set_errno(EINVAL);
        result = -1;
    } else {
        memset(mb_lead, 0, sizeof mb_lead);
        for (i = 0; i + 1 < 12 && (info.lead_byte[i] != 0 || info.lead_byte[i + 1] != 0); i += 2) {
            int b;
            for (b = info.lead_byte[i]; b <= info.lead_byte[i + 1]; b++) {
                mb_lead[b] = LEAD_BIT;
            }
        }
        mb_code_page = code_page;
    }
    unlock_number(MB_CP_LOCK);
    return result;
}

int _getmbcp(void) {
    return mb_code_page;
}

int _ismbblead(unsigned int c) {
    return mb_lead[c & 0xFFu];
}

/* 始まりの多バイトのコードページ (GetACP)。 */
static void mbctype_start(void) {
    _setmbcp(MB_CP_ANSI);
}
