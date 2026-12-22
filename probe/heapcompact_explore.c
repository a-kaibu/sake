#include <windows.h>
#include <stdio.h>
static void c(const char*n,HANDLE h,DWORD f){SIZE_T r;SetLastError(1234);r=HeapCompact(h,f);printf("%s=%lu err=%lu\n",n,(unsigned long)r,GetLastError());}
static void made(const char*n,DWORD o,SIZE_T i,SIZE_T m){char b[64];HANDLE h=HeapCreate(o,i,m);void*p[40];int k;printf("--- %s\n",n);
 c("fresh",h,0);c("again",h,0);c("noserialize",h,1);p[0]=HeapAlloc(h,0,100);c("one.100",h,0);HeapFree(h,0,p[0]);c("one.freed",h,0);
 for(k=0;k<40;k++)p[k]=HeapAlloc(h,0,1000);c("forty.1000",h,0);for(k=0;k<40;k+=2)HeapFree(h,0,p[k]);c("even.freed",h,0);for(k=1;k<40;k+=2)HeapFree(h,0,p[k]);c("all.freed",h,0);
 p[0]=HeapAlloc(h,0,60000);c("big.60000",h,0);HeapFree(h,0,p[0]);c("big.freed",h,0);p[0]=HeapAlloc(h,0,2000000);c("huge",h,0);HeapFree(h,0,p[0]);c("huge.freed",h,0);
 for(k=0;k<6;k++){DWORD fl[]={2,4,8,16,0x40000,0x80000000};sprintf(b,"flags.%lx",fl[k]);c(b,h,fl[k]);}
 for(k=0;;k++){if(!HeapAlloc(h,0,24)||k>4000)break;}printf("filled=%d\n",k);c("full",h,0);HeapDestroy(h);}
int main(void){c("process",GetProcessHeap(),0);c("process.again",GetProcessHeap(),0);made("grow 0",0,0,0);made("grow 0x1000",0,0x1000,0);made("grow noserialize",1,0x1000,0);made("grow 0x10000",0,0x10000,0);made("fixed 0x10000",0,0x1000,0x10000);made("fixed full",0,0x10000,0x10000);
 return 0;}
