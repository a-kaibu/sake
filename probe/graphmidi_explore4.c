/* Exploratory probe: DirectShow FilterGraph playing a silent MIDI file. No notes: makes no sound. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
typedef unsigned char u8;
static const GUID CLSID_GRAPH={0xe436ebb3,0x524f,0x11ce,{0x9f,0x53,0,0x20,0xaf,0x0b,0xa7,0x70}};
#define DS(n) {0x56a80000u|n,0x0ad4,0x11ce,{0xb0,0x3a,0,0x20,0xaf,0x0b,0xa7,0x70}}
static const GUID IGB=DS(0x68a9),IMC=DS(0x68b1),IME=DS(0x68b6),IMEX=DS(0x68c0),IBA=DS(0x68b3),IVW=DS(0x68b4),IMP=DS(0x68b2),IBV=DS(0x68b5);
static const GUID IMS={0x36b73880,0xc2c8,0x11cf,{0x8b,0x46,0,0x80,0x5f,0x6c,0xef,0x60}};
static const GUID IUNK={0,0,0,{0xc0,0,0,0,0,0,0,0x46}};
static const GUID IDISP={0x20400,0,0,{0xc0,0,0,0,0,0,0,0x46}};
#define C(o,i,T) ((T)(*(void***)(o))[i])
typedef HRESULT(WINAPI*F1)(void*);typedef HRESULT(WINAPI*F2)(void*,void*);typedef HRESULT(WINAPI*F2L)(void*,long);
typedef HRESULT(WINAPI*F3)(void*,const void*,void*);typedef HRESULT(WINAPI*FW)(void*,long,long*);
typedef HRESULT(WINAPI*FE)(void*,long*,LONG_PTR*,LONG_PTR*,long);typedef HRESULT(WINAPI*FF)(void*,long,LONG_PTR,LONG_PTR);
#define R(name,expr) do{SetLastError(1234);HRESULT h_=(expr);DWORD e_=GetLastError();printf("%s=%08lx err=%lu\n",name,(unsigned long)h_,e_);}while(0)
static LARGE_INTEGER fq;static double now(void){LARGE_INTEGER t;QueryPerformanceCounter(&t);return 1000.0*t.QuadPart/fq.QuadPart;}
static void *qi(void*o,const GUID*g,const char*n){void*p=(void*)0xCCCCCCCC;SetLastError(1234);HRESULT h=C(o,0,F3)(o,g,&p);DWORD e=GetLastError();unsigned long r=C(o,1,F1)(o);C(o,2,F1)(o);printf("qi.%s=%08lx null=%d refs=%lu err=%lu\n",n,h,p==0,h?0:r-1,e);return h?0:p;}
static void rel(void*o,const char*n){SetLastError(1234);unsigned long r=C(o,2,F1)(o);printf("release.%s=%lu err=%lu\n",n,r,GetLastError());}
static void wfile(const char*n,const u8*d,int l){FILE*f=fopen(n,"wb");fwrite(d,1,l,f);fclose(f);}
static void full(const char*n,WCHAR*w){WCHAR r[64];MultiByteToWideChar(CP_ACP,0,n,-1,r,64);GetFullPathNameW(r,MAX_PATH,w,NULL);}
#define WC(name,ev,ms) do{long c=0x7777;double a=now();SetLastError(1234);HRESULT h=C(ev,9,FW)(ev,ms,&c);DWORD e=GetLastError();printf("%s wait(%ld)=%08lx code=%lx err=%lu took=%.1f\n",name,(long)(ms),h,c,e,now()-a);}while(0)
static void state(void*mc,const char*n){long s=0x7777;SetLastError(1234);HRESULT h=C(mc,10,FW)(mc,0,&s);printf("%s state=%08lx s=%lx err=%lu\n",n,h,s,GetLastError());}
static void length_of(void*g,const char*n){void*p,*s;double d=-1;LONGLONG t=-1;if(!C(g,0,F3)(g,&IMP,&p)){HRESULT h=C(p,7,F2)(p,&d);printf("%s position.duration=%08lx %.7f\n",n,h,d);C(p,2,F1)(p);}
 if(!C(g,0,F3)(g,&IMS,&s)){HRESULT h=C(s,10,F2)(s,&t);printf("%s seeking.duration=%08lx %lld\n",n,h,t);C(s,2,F1)(s);}}
static void vol(void*g,const char*n){void*a;long v=0x7777;static const long vs[]={0,-1,-600,-2500,-9999,-10000,-10001,1,(long)0x80000000};int i;if(C(g,0,F3)(g,&IBA,&a)){puts("no basic audio");return;}
 long first=0;HRESULT h=C(a,8,F2)(a,&v);printf("%s get_Volume=%08lx %ld\n",n,h,v);first=v;
 for(i=0;i<9;i++){SetLastError(1234);h=C(a,7,F2L)(a,vs[i]);DWORD e=GetLastError();v=0x7777;HRESULT k=C(a,8,F2)(a,&v);printf("%s put_Volume(%ld)=%08lx err=%lu get=%08lx %ld\n",n,vs[i],h,e,k,v);}
 v=0x7777;h=C(a,10,F2)(a,&v);printf("%s get_Balance=%08lx %ld\n",n,h,v);h=C(a,9,F2L)(a,0);printf("%s put_Balance(0)=%08lx\n",n,h);
 if(first!=0x7777)C(a,7,F2L)(a,first);C(a,2,F1)(a);}
static void play(const char*label,const char*file){void*g=0,*mc=0,*ev=0;WCHAR w[MAX_PATH];double a,b;long c;int i;printf("--- %s\n",label);full(file,w);
 if(CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g))return;mc=qi(g,&IMC,"control");ev=qi(g,&IME,"event");
 a=now();R("renderfile",C(g,13,F3)(g,w,NULL));printf("render took=%.1f\n",now()-a);length_of(g,label);state(mc,"before");WC("before",ev,4);
 a=now();SetLastError(1234);HRESULT h=C(mc,7,F1)(mc);DWORD e=GetLastError();b=now();printf("run=%08lx err=%lu took=%.1f\n",h,e,b-a);state(mc,"running");WC("running",ev,0);WC("running",ev,4);
 for(i=0;i<2000;i++){c=0x7777;HRESULT k=C(ev,9,FW)(ev,4,&c);if(k!=(HRESULT)0x80004004){printf("completed=%08lx code=%lx since_run_start=%.1f since_run_end=%.1f polls=%d\n",k,c,now()-a,now()-b,i);break;}}
 WC("after",ev,4);state(mc,"after");R("run.again",C(mc,7,F1)(mc));WC("again",ev,4);state(mc,"again");
 R("stop",C(mc,9,F1)(mc));state(mc,"stopped");WC("stopped",ev,4);R("stop.again",C(mc,9,F1)(mc));
 R("run.third",C(mc,7,F1)(mc));Sleep(50);R("pause",C(mc,8,F1)(mc));state(mc,"paused");WC("paused",ev,4);R("run.resume",C(mc,7,F1)(mc));a=now();c=0x7777;h=C(ev,9,FW)(ev,-1,&c);printf("infinite=%08lx code=%lx took=%.1f\n",h,c,now()-a);
 R("stop",C(mc,9,F1)(mc));rel(mc,"control");rel(ev,"event");printf("delete.while.open=%d\n",DeleteFileA(file)?0:(int)GetLastError());rel(g,"graph");printf("delete=%d\n",DeleteFileA(file)?0:(int)GetLastError());}

/* a builder that computes every length */
static u8 fb[4096];static int fl;
static void raw(const void*p,int n){memcpy(fb+fl,p,n);fl+=n;}
static void b16(int v){u8 b[2]={v>>8,v};raw(b,2);}static void b32(unsigned v){u8 b[4]={v>>24,v>>16,v>>8,v};raw(b,4);}
static void head_(int f,int n,int d){fl=0;raw("MThd",4);b32(6);b16(f);b16(n);b16(d);}
static u8 tb[2048];static int tl;
static void d(unsigned t){u8 b[5];int n=0;b[4-n++]=t&127;while(t>>=7)b[4-n++]=128|(t&127);memcpy(tb+tl,b+5-n,n);tl+=n;}
static void ev(unsigned t,const void*p,int n){d(t);memcpy(tb+tl,p,n);tl+=n;}
static void track(int id_ok){raw(id_ok?"MTrk":"XFIH",4);b32(tl);raw(tb,tl);tl=0;}
static void end_(unsigned t){ev(t,"\xff\x2f\0",3);}
static void tempo(unsigned t,unsigned us){u8 b[6]={0xff,0x51,3,us>>16,us>>8,us};ev(t,b,6);}
#define CC(t) ev(t,"\xb0\x07\x64",3)
static void dur(const char*n){void*g=0,*p,*s;WCHAR w[MAX_PATH];double x=-1;LONGLONG t=-1,c=-1;HRESULT r,h=-1,k=-1;wfile("pq.mid",fb,fl);full("pq.mid",w);CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g);r=C(g,13,F3)(g,w,NULL);
 if(!C(g,0,F3)(g,&IMP,&p)){h=C(p,7,F2)(p,&x);C(p,2,F1)(p);}if(!C(g,0,F3)(g,&IMS,&s)){k=C(s,10,F2)(s,&t);C(s,2,F1)(s);}C(g,2,F1)(g);printf("%-28s render=%08lx pos=%08lx %.7f seek=%08lx %lld\n",n,r,h,x,k,t);DeleteFileA("pq.mid");(void)c;}
static void one(const char*n,int f,int div,const void*e,int el){char b[80];(void)f;head_(0,1,div);ev(480,e,el);end_(480);track(1);dur(n);head_(0,1,div);CC(240);ev(240,e,el);end_(480);track(1);sprintf(b,"cc then %s",n);dur(b);}
static double pos(void*g){void*p;double x=-1;if(!C(g,0,F3)(g,&IMP,&p)){C(p,9,F2)(p,&x);C(p,2,F1)(p);}return x;}
static void *g,*mc,*me;
static void open_(void){WCHAR w[MAX_PATH];head_(0,1,480);CC(0);CC(576);end_(480);track(1);wfile("pl.mid",fb,fl);full("pl.mid",w);CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g);C(g,0,F3)(g,&IMC,&mc);C(g,0,F3)(g,&IME,&me);R("render",C(g,13,F3)(g,w,NULL));}
static void close_(void){C(me,2,F1)(me);C(mc,2,F1)(mc);C(g,2,F1)(g);DeleteFileA("pl.mid");}
static void until(const char*n,double a){int i,ab=0;long c;for(i=0;i<3000;i++){c=0x7777;HRESULT k=C(me,9,FW)(me,4,&c);if(k==(HRESULT)0x80004004){ab++;continue;}printf("%s=%08lx code=%lx after=%.1f aborts=%d pos=%.7f\n",n,k,c,now()-a,ab,pos(g));return;}printf("%s never\n",n);}


static int seen;static DWORD seen_at;static LRESULT CALLBACK proc(HWND h,UINT m,WPARAM w,LPARAM l){if(m>=WM_APP&&m<WM_APP+9||m==WM_TIMER||m==WM_PAINT){seen++;printf("  proc message=%x w=%lx insend=%d\n",m,(long)w,InSendMessage());}return DefWindowProcA(h,m,w,l);}
static HWND hw;static DWORD WINAPI sender(void*p){Sleep(30);printf("  sender got %ld\n",(long)SendMessageA(hw,WM_APP+2,7,0));PostMessageA(hw,WM_APP+3,8,0);return 0;}
int main(void){WNDCLASSA c={0};MSG m;HANDLE t;double a;int i;setvbuf(stdout,0,_IONBF,0);QueryPerformanceFrequency(&fq);CoInitialize(0);c.lpfnWndProc=proc;c.lpszClassName="probe";RegisterClassA(&c);hw=CreateWindowA("probe","",WS_POPUP,0,0,10,10,0,0,0,0);while(PeekMessageA(&m,0,0,0,1))DispatchMessageA(&m);
 open_();R("run",C(mc,7,F1)(mc));while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 WC("empty queue 20",me,20);WC("empty queue 0",me,0);
 PostMessageA(hw,WM_APP,1,0);WC("window message, 0",me,0);WC("window message, 20",me,20);printf("seen=%d status=%lx\n",seen,GetQueueStatus(QS_ALLINPUT));while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 PostThreadMessageA(GetCurrentThreadId(),WM_APP+1,2,0);WC("thread message, 20",me,20);WC("thread message again, 20",me,20);while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 t=CreateThread(0,0,sender,0,0,0);WC("other thread sends, 100",me,100);WaitForSingleObject(t,1000);while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 WC("end",me,2000);PostMessageA(hw,WM_APP,3,0);WC("after the end with a message",me,20);while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 C(mc,9,F1)(mc);PostMessageA(hw,WM_APP,4,0);WC("stopped with a message",me,20);while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 close_();puts("timer");open_();C(mc,7,F1)(mc);SetTimer(hw,1,10,0);WC("timer, 100",me,100);printf("seen=%d\n",seen);KillTimer(hw,1);while(PeekMessageA(&m,0,0,0,1)){printf("queued %x\n",m.message);DispatchMessageA(&m);}
 a=now();for(i=0;i<20;i++){long z;C(me,9,FW)(me,1,&z);}printf("twenty waits of 1 took=%.1f\n",now()-a);a=now();for(i=0;i<10;i++){long z;C(me,9,FW)(me,4,&z);}printf("ten waits of 4 took=%.1f\n",now()-a);
 {IMalloc*x=0;(void)x;}DestroyWindow(hw);close_();puts("end");return 0;}
