"""Writes crates/engine/src/figure/real.bin: both bodies, what each slider moves, and each figure's cut and
skin. See README.md."""
from planar_body import *
import struct, sys, zlib
O=[('Weight',1),('Muscle',2),('Shoulders',3),('Chest',4),('Waist',5),('Belly',6),('Hips',7),('ArmLength',8),('LegLength',9),('Head',10),('Breasts',12),('Butt',13),('Thighs',14),('Calves',15),('UpperArms',16),('Forearms',17),('Back',18),('Neck',19),('Hands',20),('Feet',21),('Face',22)]
bi=[tuple(int(x) for x in i) for i in idx]; bw=[tuple(float(x) for x in w) for w in wt]
R0=al(b); G0=al(g)
pos=[list(p) for p in R0]; gos=[list(p) for p in G0]; made={}
def lerp(i,j,t):
    k=(min(i,j),max(i,j)); t=t if i<j else 1-t; k3=k+(round(t,6),)
    if k3 not in made:
        made[k3]=NX+len(bi); bi.append((k[0],k[1],k[1])); bw.append((1-t,t,0.)); pos.append(list((1-t)*np.array(pos[k[0]])+t*np.array(pos[k[1]]))); gos.append(list((1-t)*np.array(gos[k[0]])+t*np.array(gos[k[1]])))
    return made[k3]
def clip(tris,polys,n,d):
    """what of it lies where n.p>d, the cut closed by a flat cap"""
    s=lambda i: float(np.dot(n,pos[i])-d); edges=[]; o=[[],[]]
    for w,l in enumerate((tris,polys)):
        for q in l:
            h=[s(i) for i in q]
            if min(h)>=0: o[w].append(tuple(q)); continue
            if max(h)<=0: continue
            r=[]; c=[]
            for i,j,a,b_ in zip(q,list(q[1:])+[q[0]],h,h[1:]+[h[0]]):
                if a>=0: r.append(i)
                if (a>=0)!=(b_>=0): v=lerp(i,j,a/(a-b_)); r.append(v); c.append((v,a>=0))
            if w==0: o[0]+=[(r[0],r[k],r[k+1]) for k in range(1,len(r)-1)]
            else: o[1].append(tuple(r))
            if len(c)==2: x,y=(c[0][0],c[1][0]) if c[0][1] else (c[1][0],c[0][0]); edges.append((y,x))
    nx=dict(edges); 
    while nx:
        a,b_=nx.popitem(); q=[a]
        while b_!=a and b_ in nx: q.append(b_); b_=nx.pop(b_)
        if len(q)>2: o[1].append(tuple(q))
    return o
def fixed(polys): return [tuple(q) for q in polys]
alive={a for q in BP for a in q}
planar=[tuple(i+NX for i in q if i<2*nh or i+NX in alive) for q in P]+fixed(BP); planar=[q for q in planar if len(q)>2]
eyet=[tuple(t) for t in TR[eyes_&(GR!='body')]]
smooth=[tuple(t) for t in TR]
headp=[tuple(t) for t in TR[body&~gone&~part]]+[tuple(k if k<E0 else k-E0+NX for k in t) for t in keep]
S=[(eyet,planar),(headp+eyet,[tuple(i+NX for i in q) for q in P]),(smooth,[])]
jn=lambda k,s: al_T[JI[(k,s)]]
al_T=b.of()[0]
def bust(m):
    c=jn('neck',0); t,p=m
    for n,d in(((0,1,0),c[1]-.11),((1,0,0),-.165),((-1,0,0),-.165)): t,p=clip(t,p,np.array(n,float),d)
    # no arms' ends below: only the piece with the head
    return t,p
def handcut(m,s):
    c=jn('hand',s); t,p=clip(m[0],m[1],np.array((s,0,0),float),s*c[0]-.075); return t,p
M=[[m,handcut(m,1),handcut(m,-1),bust(m)] for m in S]
# whose corners go by which joints
w4=W4[USED]; allw=np.zeros((len(bi)+NX,w4.shape[1])); allw[:NX]=w4
for k,(i,w) in enumerate(zip(bi,bw)): allw[NX+k]=sum(allw[a]*c for a,c in zip(i,w))
# the mouth's planes: lips whole to the skull or the jaw, done by where they are laid
o4=np.argsort(-allw,1)[:,:4]; v4=np.take_along_axis(allw,o4,1); v4/=v4.sum(1,keepdims=True); q4=np.floor(v4*255+.5).astype(int); q4[:,0]+=255-q4.sum(1)
used=sorted({i for f in M for t,p in f for q in list(t)+list(p) for i in q})
# corners only the bound ones are laid by are kept too
st=list(used); us=set(used)
while st:
    i=st.pop()
    if i>=NX:
        for a in bi[i-NX]:
            if a not in us: us.add(a); st.append(a)
used=sorted(us); nv=sum(1 for i in used if i<NX); re={a:i for i,a in enumerate(used)}
print('corners',nv,'bound',len(used)-nv)
out=bytearray(); u8=lambda a: out.extend(np.asarray(a,np.uint8).tobytes()); u16=lambda a: out.extend(np.asarray(a,'<u2').tobytes()); u32=lambda a: out.extend(np.asarray(a,'<u4').tobytes()); f32=lambda a: out.extend(np.asarray(a,'<f4').tobytes())
def i16(a,ax=True):   # each axis by itself, each as the step from the one before, low bytes then high
    a=np.asarray(a).astype(np.int32); a=a.T.reshape(-1); d=np.diff(a,prepend=0).astype('<i2').tobytes(); out.extend(d[0::2]); out.extend(d[1::2])
UNIT=16000.
u32([nv,len(used)-nv,NJ,len(TW),len(O)]); u8([k for _,k in O])
for t in TW: u8([JI[(t[0],t[1])],JI[(t[2],t[3])]]); f32([t[4]])
u8(o4[used]); u8(q4[used])
u16([[re[a] for a in bi[i-NX]] for i in used if i>=NX]); f32([bw[i-NX] for i in used if i>=NX])
Pm=np.array(pos)
class YY: pass
nx=0
for f in M:
    for t,p in f:
        u32([len(t),len(p)]); u16([[re[i] for i in q] for q in t])
        for q in p:
            tt=tri(list(q),Pm); u8([len(q)]); u16([re[i] for i in q]); loc={a:i for i,a in enumerate(q)}
            if len(loc)!=len(q): print('twice',q)
            u8([[loc[i] for i in k] for k in tt])
        print('mesh',len(t),len(p),sum(len(q)-2 for q in p)+len(t))
ui=[i for i in used if i<NX]
for bb in(b,g):
    f32(bb.T); i16(np.rint(bb.X[ui]*UNIT))
    for k,_ in O:
        for s in(1,-1):
            t,x=bb.m.get((k,s),(np.zeros_like(bb.T),np.zeros_like(bb.X))); f32(t); i16(np.rint(x[ui]*UNIT))
z=zlib.compress(bytes(out),9); print('raw',len(out),'packed',len(z)); 
open(sys.argv[1],'wb').write(struct.pack('<I',len(out))+z)
