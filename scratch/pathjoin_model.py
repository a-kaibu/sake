# pathjoin の予測。python pj.py <out.bin> A|W → 予測と違う行を書く。
import sys,re
W=None
BS,DOT,COL,STAR=92,46,58,42
def lead(b): return 0x81<=b<=0x9f or 0xe0<=b<=0xfc
def heads(s):
    i=0;r=[]
    while i<len(s):
        r.append(i); i+=2 if (not W and lead(s[i]) and i+1<len(s)) else 1
    return r
def seps(s): return [i for i in heads(s) if s[i]==BS]
class Buf:
    def __init__(s,init=()):
        s.b=[None]*400
        for i,c in enumerate(init): s.b[i]=c
def alpha(c): return 65<=c<=90 or 97<=c<=122
def canon(src,buf):
    b=buf.b
    if W and len(src)>=6 and src[:4]==[92,92,63,92] and alpha(src[4]) and src[5]==COL: src=src[4:]
    elif W and src[:8]==[ord(c) for c in '\\\\?\\UNC\\']: src=[92,92]+src[8:]
    n=0;i=0
    S=seps(src)
    while i<len(src):
        e=min([k for k in S if k>=i],default=len(src))
        comp=src[i:e]; more=e<len(src)
        if comp==[DOT]:
            if more: i=e+1
            else:
                if n and b[n-1]==BS: n-=1
                i=e
            continue
        if comp==[DOT,DOT]:
            cur=b[:n]
            if n==0 or (n==3 and b[1]==COL and b[2]==BS) or (not W and cur==[BS,BS]):
                i=e+1 if more else e; continue
            q=seps(cur)
            if q and q[-1]==n-1: q=q[:-1]; cur=cur[:-1]
            if q:
                n=q[-1]
                if not W and n==1 and cur[0]==BS: n=2
            else: n=0
            if not W and n==2 and b[0]==b[1]==BS and more: i=e+1
            else: i=e
            # 続く \ は次の (空の) 成分として写す
            if i==e and more:
                b[n]=BS; n+=1; b[n]=0; i=e+1
            continue
        if len(comp)>256: b[0]=0; return False
        t=comp+([BS] if more else [])
        if n+len(t)>=260: b[0]=0; return False
        for c in t: b[n]=c; n+=1
        b[n]=0
        i=e+(1 if more else 0)
    b[n]=0
    if n==0: b[0]=BS; n=1; b[1]=0
    h=heads(b[:n])
    while n>1 and h[-1]==n-1 and b[n-1]==DOT and b[n-2]!=STAR:
        n-=1; b[n]=0; h.pop()
    if n==2 and b[1]==COL and b[2]==0: b[2]=BS; b[3]=0
    return True
def isrel(p): return not (p[:1]==[BS] or p[1:2]==[COL])
def rootlen(p):
    if p[1:2]==[COL]: return 3 if p[2:3]==[BS] else 2
    if p[:2]==[BS,BS]:
        q=[k for k in seps(p) if k>=2]
        return q[1] if len(q)>1 else len(p)
    if p[:1]==[BS]: return 1
    return 0
def combine(buf,d,f):
    if not f: t=list(d)
    elif not d: t=list(f)
    elif isrel(f): t=list(d)+([] if (d and seps(d)[-1:]==[len(d)-1]) else [BS])+list(f)
    elif f[0]==BS and f[1:2]!=[BS]:
        r=list(d[:rootlen(d)])
        t=r+([] if seps(r)[-1:]==[len(r)-1] else [BS])+list(f[1:])
    else: t=list(f)
    if len(t)>=260: buf.b[0]=0; return False
    return canon(t,buf)
def append(buf,l,m):
    if not m[:2]==[BS,BS]:
        while m[:1]==[BS]: m=m[1:]
    return combine(buf,l,m)
LEAD=0x83
def unit(c):
    if c==0: return '~'
    if c==LEAD: return 'L'
    if 32<c<127 and chr(c) not in '%~|L': return chr(c)
    return '%'+format(c,'x')
def show(u):
    o='';i=0
    while i<len(u):
        r=0
        while i+r<len(u) and u[i+r]==97: r+=1
        if r>8: o+='#%d#'%r; i+=r
        else: o+=unit(u[i]); i+=1
    return o
def bshow(buf):
    b=buf.b; e=400
    b=[120 if c is None else c for c in b]
    e=399
    while e and b[e-1]==120: e-=1
    return show(b[:e]) if e else '='
def parse(t):
    u=[];i=0
    while i<len(t):
        c=t[i]
        if c=='#':
            j=t.index('#',i+1); u+=[97]*int(t[i+1:j]); i=j+1
        elif c=='L': u.append(LEAD); i+=1
        elif c=='%':
            m=re.match(r'[0-9a-f]+',t[i+1:]); h=m[0][:2]; u.append(int(h,16)); i+=1+len(h)
        else: u.append(ord(c)); i+=1
    return u
def predict(line):
    m=re.match(r'([cj]\d+)=(.*)$',line)
    if not m: return line
    if m[1][0]=='c':
        t=m[2].split(' ')[0]; p=parse(t); b=Buf(); ok=canon(p,b)
        return '%s=%s %d,%s%s'%(m[1],t,ok,bshow(b),'' if ok else '!ce')
    t=m[2].split(' ')[0]; l,r=t.split('|'); L,R=parse(l),parse(r)
    b=Buf(); ok=combine(b,L,R); s='%s=%s %s,%s%s'%(m[1],t,'p' if ok else 'N',bshow(b),'' if ok else '!ce')
    b=Buf(L+[0]); ok=append(b,L,R)
    return s+' %d,%s%s'%(ok,bshow(b),'' if ok else '!ce')
if __name__=='__main__':
    W=sys.argv[2]=='W'; LEAD=0x30bd if W else 0x83
    lines=open(sys.argv[1],'rb').read().decode('ascii').split('\r\n')
    bad=[(l,predict(l)) for l in lines if predict(l)!=l]
    print('differ',len(bad))
    for l,p in bad[:int(sys.argv[3]) if len(sys.argv)>3 else 60]: print(l,'   ##',p.split(' ',1)[1])
