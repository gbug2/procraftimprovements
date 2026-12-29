"""The body in planes: the smooth body's corners left out one at a time, the least missed first, in both
bodies, a few of their sliders and poses at once, so that what is left keeps every form."""
from planar_head import *
import heapq
# ---- poses it has to keep its shape in
D=lambda d:{(k,s):v for k,v in d.items() for s in (1,-1)}
down=D({'upper-arm':(-72,8,0),'forearm':(12,0,0),'index 1':(12,0,0),'middle 1':(14,0,0),'ring 1':(16,0,0),'little 1':(18,0,0),'index 2':(15,0,0),'middle 2':(15,0,0),'ring 2':(18,0,0),'little 2':(18,0,0)})
sit={**down,**D({'thigh':(88,8,0),'shin':(85,0,0),'forearm':(80,0,0),'upper-arm':(-65,20,0)})}
up={**D({'upper-arm':(60,20,40),'forearm':(60,0,0),'hand':(0,0,70),'thigh':(20,20,0),'shin':(40,0,0)}),('waist',0):(15,15,20),('chest',0):(10,10,20)}
fist={**down,**D({f'{n} {d}':(a,0,0) for n in('index','middle','ring','little') for d,a in((1,75),(2,95),(3,55))}),**D({'thumb 1':(20,20,0),'thumb 2':(40,0,0),'thumb 3':(40,0,0),'forearm':(95,0,0)})}
NX=len(b.X)
# corners: the body's, then the bound ones
mb=lambda i: MI[i] if i<NX else None
allT=[tuple(t) for t in TR[body&~gone&~part]]+[tuple(k if k<E0 else k-E0+NX for k in t) for t in keep]
def al(bb,**c):
    T,X=bb.of(**c); return np.concatenate([X,(X[idx]*wt[:,:,None]).sum(1)])
def bent(bb,ang):
    T,X=bb.of(); X=pose(T,X,ang); return np.concatenate([X,(X[idx]*wt[:,:,None]).sum(1)])
SH=[al(b),al(b,Muscle=.7),al(g),al(g,Muscle=.7),al(g,Weight=.6),bent(b,sit),bent(g,{**up,**fist})]; A0=SH[0]; SHW=[1,1,1,1,.4,.5,.6]
from scipy.spatial import cKDTree
lvs=set(int(v)+NX for v in lv)
tree=cKDTree(A0[sorted(lvs)]); ls=sorted(lvs); d,m=tree.query(A0[ls]*[-1,1,1]); print('loop',len(ls),'mirror off',d.max()); LM={a:ls[j] for a,j in zip(ls,m)}
mirv=lambda i: LM[i] if i in LM else int(MI[i])
visb=seen(X,TR,np.array([0,.87,0]),1.9)
left=[t for t in allT if A0[list(t)].mean(0)[0]>0]
# only the piece joined to the neck's cut: no inner bits
par={}
def f_(a):
    while par.setdefault(a,a)!=a: a=par[a]
    return a
for t in left:
    for a in t[1:]: par[f_(a)]=f_(t[0])
root_=f_(next(iter(lvs&{a for t in left for a in t}))); left=[t for t in left if f_(t[0])==root_]
print('left',len(left))
mid={a for t in left for a in t if mirv(a)==a}; print('mid',len(mid), 'cross',sum(1 for t in left for a in t if A0[a][0]<-1e-5))
FN=('index','middle','ring','little','thumb')
fing=W4[USED][:,[i for i,j in enumerate(J) if j['key'].split(' ')[0] in FN]].sum(1)>.5
hand=W4[USED][:,[i for i,j in enumerate(J) if j['key']=='hand' or j['key'].split(' ')[0] in FN]].sum(1)>.5
foot=W4[USED][:,[i for i,j in enumerate(J) if j['key'] in('foot','toes')]].sum(1)>.5
lock={int(lv[np.abs(an-a).argmin()])+NX for a in A}|{int(lv[np.abs(an-s*np.pi).argmin()])+NX for s in(0,)}
def simplify(count,hk=120,fk=8,hmin=430):
    F={i:t for i,t in enumerate(left)}; V2F={}
    for i,t in F.items():
        for a in t: V2F.setdefault(a,set()).add(i)
    Q={a:np.zeros((len(SH),4,4)) for a in V2F}
    def pl(t,k): p=SH[k][list(t)]; n=np.cross(p[1]-p[0],p[2]-p[0]); l=np.linalg.norm(n); return n/(l+1e-15),l/2,p[0]
    for t in left:
        kf=np.mean([fk*220 if a<NX and fing[a] else hk if a<NX and hand[a] else fk if a<NX and foot[a] else 1 for a in t])
        for k in range(len(SH)):
            n,ar,p=pl(t,k); v=np.r_[n,-n@p]; M=np.outer(v,v)*ar*kf*SHW[k]
            for a in t: Q[a][k]+=M
    # the borders hold: a plane standing up from each open edge
    ec={}
    for t in left:
        for x,y in zip(t,t[1:]+t[:1]): ec.setdefault((min(x,y),max(x,y)),[]).append(t)
    for (x,y),ts in ec.items():
        if len(ts)==1:
            for k in range(len(SH)):
                n,ar,p=pl(ts[0],k); e=SH[k][y]-SH[k][x]; m=np.cross(e,n); m/=np.linalg.norm(m)+1e-15; v=np.r_[m,-m@SH[k][x]]; M=np.outer(v,v)*(e@e)*(3 if x in mid else 1)
                Q[x][k]+=M; Q[y][k]+=M
    HV=np.array([np.r_[s.T,np.ones((1,len(s)))].T for s in SH])
    def cost(u,v):
        if u in lock or (u in mid and v not in mid) or (u in lvs and v not in lvs): return None
        q=Q[u]+Q[v]; h=HV[:,v]; c=np.einsum('ki,kij,kj->',h,q,h); l=np.linalg.norm(A0[u]-A0[v]); return c+1e-9*l*l*(hk if u<NX and hand[u] else 1)
    hp=[]; ver={a:0 for a in V2F}
    def nb(u): return {a for i in V2F[u] for a in F[i]}-{u}
    def push(u):
        for v in nb(u):
            for a,c in((u,v),(v,u)):
                k=cost(a,c)
                if k is not None: heapq.heappush(hp,(k,a,c,ver[a],ver[c]))
    for u in V2F:
        for v in nb(u):
            k=cost(u,v)
            if k is not None: heapq.heappush(hp,(k,u,v,0,0))
    while len(F)>count and hp:
        k,u,v,a,c=heapq.heappop(hp)
        if u not in V2F or v not in V2F or ver[u]!=a or ver[v]!=c: continue
        com=nb(u)&nb(v); sh=V2F[u]&V2F[v]
        if len(com)!=len(sh): continue
        if u in mid and v in mid and len(sh)!=1: continue
        bad=False
        for i in V2F[u]-sh:
            t=F[i]; s=tuple(v if x==u else x for x in t)
            for kk in range(5):
                n0,a0,_=pl(t,kk); n1,a1,p=pl(s,kk); P3=SH[kk][list(s)]; lm=max(((P3[0]-P3[1])**2).sum(),((P3[1]-P3[2])**2).sum(),((P3[2]-P3[0])**2).sum())
                if n0@n1<.3 or a1/lm<.06: bad=True; break
            if bad: break
        if bad: continue
        for i in sh:
            for x in F[i]: V2F[x].discard(i)
            del F[i]
        for i in V2F.pop(u):
            F[i]=tuple(v if x==u else x for x in F[i]); V2F[v].add(i)
        Q[v]=Q[v]+Q[u]; ver[v]+=1; push(v)
    return list(F.values())
def quads(F,most=16):
    """pairs of triangles that nearly lie in one plane made one plane"""
    ed={}
    for i,t in enumerate(F):
        for x,y in zip(t,t[1:]+t[:1]): ed.setdefault((min(x,y),max(x,y)),[]).append(i)
    N=lambda i,k:(lambda n:n/np.linalg.norm(n))(np.cross(SH[k][F[i][1]]-SH[k][F[i][0]],SH[k][F[i][2]]-SH[k][F[i][0]]))
    c=[]
    for (x,y),w in ed.items():
        if len(w)!=2: continue
        i,j=w; w_=max(np.degrees(np.arccos(np.clip(N(i,k)@N(j,k),-1,1))) for k in(0,2)); 
        if w_<most: c.append((w_-60*np.linalg.norm(A0[x]-A0[y]),i,j,x,y))
    used=set(); o=[]
    for _,i,j,x,y in sorted(c):
        if i in used or j in used: continue
        t=F[i]; k=[a for a in t if a not in(x,y)][0]; r=t.index(k); z=[a for a in F[j] if a not in(x,y)][0]
        o.append([k,t[(r+1)%3],z,t[(r+2)%3]]); used|={i,j}
    return o+[list(t) for i,t in enumerate(F) if i not in used]
def both(o): return o+[[mirv(a) for a in q[::-1]] for q in o]
F = simplify(2000)
BP = both(quads(F))
