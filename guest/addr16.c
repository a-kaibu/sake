/*
 * 16 ビットの番地 (接頭辞 0x67) の縦断シナリオ。32 ビットのコードでも 0x67 を付けた命令は 16 ビットの番地の
 * 形で読まれる (Borland の C++ の実行時の部品は TLS の表を `mov edx, fs:[2Ch]` を 0x67 つきで読む)。
 * 命令のバイト列を実行できるメモリへ置き、決めたレジスタで一つ実行して、後のレジスタか、アクセス違反の
 * 番地と読み書きの別を書く:
 *
 * - ModRM の 24 の形 (r/m 0 から 7 と mode 0・1・2): 基底と指標と変位の和は 2^16 で回り、上位の 16 ビットは
 *   使わない。0x10000 より下は Windows では確保されないので、どれもアクセス違反の番地として見える。
 * - FS の基底に足す形 (変位だけ・BX・moffs の A1) は TEB を読む (TEB の自分を指す欄 FS:[18h] と比べる)。
 * - moffs (A1・A3) の 16 ビットの変位、LEA (32 ビットと 16 ビットの宛先)。
 * - 文字列命令は SI・DI・CX を使い、上位の 16 ビットは変えずに残す (DF の向き、REP の CX が 0)。
 * - LOOP は CX を数え、JCXZ は CX を見る。XLAT は BX + AL を 2^16 で回す。
 * - BT のレジスタのビット番号が指す語の番地。
 * - 読み出しの失敗の報せ方: 読んで書き戻す命令 (ADD・INC・NOT・SHL・SHLD・XCHG・XADD・CMPXCHG・BTS) は
 *   書き込みの失敗、比べるだけの命令 (CMP・TEST・BT) は読み出しの失敗。
 *
 * 各行は、例外 (無ければ 0)、読み書きの別、番地、EAX・ECX・ESI・EDI。TEB を読む行の EAX は TEB の番地
 * (または最下位のバイト) を引いた値で、実行ごとに変わる値を出さない。
 */
#include "seh.h"

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);

#define PAGE_EXECUTE_READWRITE 0x40u

/* 命令の前後のレジスタ (PUSHAD の順、ESP の欄は使わない) と EFLAGS。 */
typedef struct {
    DWORD eax, ecx, edx, ebx, esp, ebp, esi, edi, eflags;
} Regs;

/* 命令の前のレジスタの組。 */
enum Setup { FORMS, POINTERS, TEB_POINTERS, TEB_WRAP, COUNT1, COUNT0, BITS_FAR, BITS_WRAP, BITS_BACK, XLAT_LOW, XLAT_WRAP, REP_CX0, REP_WRAP, BACKWARD };
/* EAX の書き方。 */
enum Show { PLAIN, TEB, TEB_LOW, NO_EAX };

typedef struct {
    const char *name;
    enum Setup setup;
    enum Show show;
    DWORD len;
    unsigned char code[16];
} Case;

static const Case cases[] = {
    {"mov.bx_si", FORMS, PLAIN, 3, {0x67, 0x8b, 0x00}},
    {"mov.bx_di", FORMS, PLAIN, 3, {0x67, 0x8b, 0x01}},
    {"mov.bp_si", FORMS, PLAIN, 3, {0x67, 0x8b, 0x02}},
    {"mov.bp_di", FORMS, PLAIN, 3, {0x67, 0x8b, 0x03}},
    {"mov.si", FORMS, PLAIN, 3, {0x67, 0x8b, 0x04}},
    {"mov.di", FORMS, PLAIN, 3, {0x67, 0x8b, 0x05}},
    {"mov.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x06, 0x40, 0x00}},
    {"mov.bx", FORMS, PLAIN, 3, {0x67, 0x8b, 0x07}},
    {"mov.bx_si.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x40, 0x80}},
    {"mov.bx_di.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x41, 0x80}},
    {"mov.bp_si.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x42, 0x80}},
    {"mov.bp_di.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x43, 0x80}},
    {"mov.si.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x44, 0x80}},
    {"mov.di.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x45, 0x80}},
    {"mov.bp.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x46, 0x80}},
    {"mov.bx.disp8", FORMS, PLAIN, 4, {0x67, 0x8b, 0x47, 0x80}},
    {"mov.bx_si.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x80, 0x00, 0xf0}},
    {"mov.bx_di.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x81, 0x00, 0xf0}},
    {"mov.bp_si.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x82, 0x00, 0xf0}},
    {"mov.bp_di.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x83, 0x00, 0xf0}},
    {"mov.si.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x84, 0x00, 0xf0}},
    {"mov.di.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x85, 0x00, 0xf0}},
    {"mov.bp.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x86, 0x00, 0xf0}},
    {"mov.bx.disp16", FORMS, PLAIN, 5, {0x67, 0x8b, 0x87, 0x00, 0xf0}},
    {"moffs.read", FORMS, PLAIN, 4, {0x67, 0xA1, 0x34, 0x12}},
    {"moffs.write", FORMS, PLAIN, 4, {0x67, 0xA3, 0x78, 0x56}},
    {"moffs.fs", FORMS, TEB, 5, {0x64, 0x67, 0xA1, 0x18, 0x00}},
    {"fs.disp16", FORMS, TEB, 6, {0x64, 0x67, 0x8B, 0x06, 0x18, 0x00}},
    {"fs.bx", TEB_POINTERS, TEB, 4, {0x64, 0x67, 0x8B, 0x07}},
    {"fs.bx_si.disp8", TEB_WRAP, TEB, 5, {0x64, 0x67, 0x8B, 0x40, 0x08}},
    {"lea", FORMS, PLAIN, 3, {0x67, 0x8D, 0x00}},
    {"lea.disp16", FORMS, PLAIN, 5, {0x67, 0x8D, 0x87, 0x20, 0x00}},
    {"lea.narrow", FORMS, PLAIN, 4, {0x66, 0x67, 0x8D, 0x00}},
    {"lodsb", POINTERS, PLAIN, 2, {0x67, 0xAC}},
    {"stosb", POINTERS, PLAIN, 2, {0x67, 0xAA}},
    {"movsd", POINTERS, PLAIN, 2, {0x67, 0xA5}},
    {"lodsb.fs", TEB_POINTERS, TEB_LOW, 3, {0x64, 0x67, 0xAC}},
    {"lodsd.fs.back", BACKWARD, NO_EAX, 3, {0x64, 0x67, 0xAD}},
    {"rep.lodsb.fs", TEB_POINTERS, NO_EAX, 4, {0x67, 0xF3, 0x64, 0xAC}},
    {"rep.movsb.cx0", REP_CX0, PLAIN, 3, {0x67, 0xF3, 0xA4}},
    {"rep.stosb.wrap", REP_WRAP, PLAIN, 3, {0x67, 0xF3, 0xAA}},
    /* 両方の側が読めないときの失敗の番地は CPU によって違う (CI の実機で ESI の側と EDI の側の両方が出た)。
     * FS の側 (スレッド環境) を読めるようにして、ES:[DI] の側だけで失敗させる。 */
    {"repe.cmpsb.fs", TEB_POINTERS, PLAIN, 4, {0x64, 0x67, 0xF3, 0xA6}},
    {"loop.cx1", COUNT1, PLAIN, 14, {0x67, 0xE2, 0x06, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3, 0xB8, 0x02, 0x00, 0x00, 0x00}},
    {"loop.cx0", COUNT0, PLAIN, 14, {0x67, 0xE2, 0x06, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3, 0xB8, 0x02, 0x00, 0x00, 0x00}},
    {"loopne.cx0", COUNT0, PLAIN, 14, {0x67, 0xE0, 0x06, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3, 0xB8, 0x02, 0x00, 0x00, 0x00}},
    {"jcxz.cx0", COUNT0, PLAIN, 14, {0x67, 0xE3, 0x06, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3, 0xB8, 0x02, 0x00, 0x00, 0x00}},
    {"jcxz.cx1", COUNT1, PLAIN, 14, {0x67, 0xE3, 0x06, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3, 0xB8, 0x02, 0x00, 0x00, 0x00}},
    {"xlat.fs", XLAT_LOW, TEB_LOW, 3, {0x64, 0x67, 0xD7}},
    {"xlat.fs.wrap", XLAT_WRAP, TEB_LOW, 3, {0x64, 0x67, 0xD7}},
    {"bt.far", BITS_FAR, PLAIN, 4, {0x67, 0x0F, 0xA3, 0x00}},
    {"bt.wrap", BITS_WRAP, PLAIN, 4, {0x67, 0x0F, 0xA3, 0x00}},
    {"bt.back", BITS_BACK, PLAIN, 4, {0x67, 0x0F, 0xA3, 0x00}},
    {"bts.far", BITS_FAR, PLAIN, 4, {0x67, 0x0F, 0xAB, 0x00}},
    {"rmw.add", FORMS, PLAIN, 3, {0x67, 0x01, 0x00}},
    {"read.cmp", FORMS, PLAIN, 3, {0x67, 0x39, 0x00}},
    {"read.test", FORMS, PLAIN, 3, {0x67, 0x85, 0x00}},
    {"read.bt", FORMS, PLAIN, 4, {0x67, 0x0F, 0xA3, 0x00}},
    {"rmw.inc", FORMS, PLAIN, 3, {0x67, 0xFF, 0x00}},
    {"rmw.not", FORMS, PLAIN, 3, {0x67, 0xF7, 0x10}},
    {"rmw.shl", FORMS, PLAIN, 3, {0x67, 0xD1, 0x20}},
    {"rmw.shld", FORMS, PLAIN, 5, {0x67, 0x0F, 0xA4, 0x00, 0x01}},
    {"rmw.xchg", FORMS, PLAIN, 3, {0x67, 0x87, 0x00}},
    {"rmw.xadd", FORMS, PLAIN, 4, {0x67, 0x0F, 0xC1, 0x00}},
    {"rmw.cmpxchg", FORMS, PLAIN, 4, {0x67, 0x0F, 0xB1, 0x00}},
    {"write.mov", FORMS, PLAIN, 3, {0x67, 0x89, 0x00}},
    {"write.setz", FORMS, PLAIN, 4, {0x67, 0x0F, 0x94, 0x00}},
};

/* run_code が呼ぶ命令の場所。 */
LPVOID code_at;

/*
 * Regs のレジスタを入れて code_at を呼び、戻った (または例外のハンドラが続きを最後の RET にした) ときの
 * レジスタを Regs へ戻す。EBX・ESI・EDI・EBP は保つ。
 */
void __cdecl run_code(Regs *regs);
__asm__(".text\n"
        ".globl _run_code\n"
        "_run_code:\n\t"
        "pushal\n\t"
        "movl 36(%esp), %eax\n\t"
        "pushl %eax\n\t"
        "pushl 32(%eax)\n\t"
        "popfl\n\t"
        "movl 4(%eax), %ecx\n\t"
        "movl 8(%eax), %edx\n\t"
        "movl 12(%eax), %ebx\n\t"
        "movl 20(%eax), %ebp\n\t"
        "movl 24(%eax), %esi\n\t"
        "movl 28(%eax), %edi\n\t"
        "movl 0(%eax), %eax\n\t"
        "call *_code_at\n\t"
        "cld\n\t"
        "xchgl %eax, (%esp)\n\t"
        "movl %ecx, 4(%eax)\n\t"
        "movl %edx, 8(%eax)\n\t"
        "movl %ebx, 12(%eax)\n\t"
        "movl %ebp, 20(%eax)\n\t"
        "movl %esi, 24(%eax)\n\t"
        "movl %edi, 28(%eax)\n\t"
        "popl 0(%eax)\n\t"
        "popal\n\t"
        "ret\n");

/* 例外が起きたか、その番号と引数 (読み書きの別、番地)、続ける番地 (命令の後の RET)。 */
static DWORD faulted, fault_code, fault_kind, fault_addr, resume;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)dispatcher;
    faulted = 1;
    fault_code = record->code;
    fault_kind = record->params > 0 ? record->info[0] : 0;
    fault_addr = record->params > 1 ? record->info[1] : 0;
    ctx->eip = resume;
    return CONTINUE_EXECUTION;
}

static DWORD teb(void) {
    DWORD self;
    __asm__ volatile("movl %%fs:0x18, %0" : "=r"(self));
    return self;
}

static void prepare(Regs *regs, enum Setup setup) {
    Regs zero = {0, 0, 0, 0, 0, 0, 0, 0, 0x202u};
    *regs = zero;
    regs->eax = 0xAAAAAAAAu;
    regs->edx = 0xDDDDDDDDu;
    switch (setup) {
    case FORMS:
        regs->ebx = 0x1234FFF0u;
        regs->esi = 0x00010020u;
        regs->edi = 0x00020030u;
        regs->ebp = 0x00030100u;
        regs->ecx = 0xCCCCCCCCu;
        break;
    case POINTERS:
        regs->esi = 0x12340010u;
        regs->edi = 0xABCD0020u;
        regs->ecx = 0x55550003u;
        break;
    case TEB_POINTERS:
        regs->eax = 0;
        regs->ebx = 0xABCD0018u;
        regs->esi = 0x77770018u;
        regs->edi = 0x88880000u;
        regs->ecx = 0x55550003u;
        break;
    case TEB_WRAP:
        regs->eax = 0;
        regs->ebx = 0xABCD0018u;
        regs->esi = 0x7777FFF8u;
        break;
    case BACKWARD:
        regs->esi = 0x77770000u;
        regs->eflags = 0x602u;
        break;
    case COUNT1:
        regs->ecx = 0x00010001u;
        break;
    case COUNT0:
        regs->ecx = 0x00010000u;
        break;
    case REP_CX0:
        regs->ecx = 0x00010000u;
        regs->esi = 0x00000010u;
        regs->edi = 0x00000020u;
        break;
    case REP_WRAP:
        regs->ecx = 0x00010002u;
        regs->edi = 0x9999FFFFu;
        regs->eax = 0x11u;
        break;
    case BITS_FAR:
        regs->ebx = 0x00000010u;
        regs->eax = 0x00008000u;
        break;
    case BITS_WRAP:
        regs->ebx = 0x0000FFF0u;
        regs->eax = 0x00000800u;
        break;
    case BITS_BACK:
        regs->ebx = 0x00000010u;
        regs->eax = 0xFFFFFF00u;
        break;
    case XLAT_LOW:
        regs->ebx = 0xFFFF0010u;
        regs->eax = 0x00000008u;
        break;
    case XLAT_WRAP:
        regs->ebx = 0x0000FFF8u;
        regs->eax = 0x00000020u;
        break;
    }
}

static void show(const Case *c, const Regs *regs) {
    DWORD eax = regs->eax;
    put(c->name);
    put(" fault=");
    put_hex(faulted ? fault_code : 0);
    put(" kind=");
    put_hex(fault_kind);
    put(" addr=");
    put_hex(fault_addr);
    switch (c->show) {
    case PLAIN:
        put(" eax=");
        put_hex(eax);
        break;
    case TEB:
        put(" eax-teb=");
        put_hex(eax - teb());
        break;
    case TEB_LOW:
        put(" al-teb=");
        put_hex((eax & 0xFFu) - (teb() & 0xFFu));
        put(" upper=");
        put_hex(eax & 0xFFFFFF00u);
        break;
    case NO_EAX:
        break;
    }
    put(" ecx=");
    put_hex(regs->ecx);
    put(" esi=");
    put_hex(regs->esi);
    put(" edi=");
    put_hex(regs->edi);
    put("\r\n");
}

void entry(void) {
    Registration frame;
    unsigned char *code;
    DWORD at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("addr16: start\r\n");
    code = (unsigned char *)VirtualAlloc(NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    code_at = code;
    frame.next = head();
    frame.handler = (void *)on_fault;
    set_head(&frame);
    for (at = 0; at < sizeof cases / sizeof cases[0]; at++) {
        const Case *c = &cases[at];
        Regs regs;
        DWORD i;
        for (i = 0; i < c->len; i++) {
            code[i] = c->code[i];
        }
        code[c->len] = 0xC3;
        resume = (DWORD)code + c->len;
        faulted = 0;
        fault_code = 0;
        fault_kind = 0;
        fault_addr = 0;
        prepare(&regs, c->setup);
        run_code(&regs);
        show(c, &regs);
    }
    set_head(frame.next);
    put("addr16: exit\r\n");
    ExitProcess(42);
}
