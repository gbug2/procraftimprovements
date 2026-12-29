"""The head in planes, as a sculptor blocks one in: ProCraft's own, its corners (V, centimetres from where
the head turns) laid on the smooth head, left half, and the planes between them (CP across the middle, SP beside it).
Its neck ends in a cut through the smooth body's."""
from shapes import *
from draw import *
# mirror of each corner and triangle
def mirrors():
    from scipy.spatial import cKDTree
    B=V[USED]; t=cKDTree(B); d,m=t.query(B*[-1,1,1]); print('mirror off',d.max()); return m
MI=mirrors()
KEY=np.sort(TR,1); look={tuple(k):i for i,k in enumerate(KEY)}
TM=np.array([look.get(tuple(sorted(MI[t])),-1) for t in TR]); print('no mirror',(TM<0).sum())
@nb.njit(cache=True)
def idras(P,T,W,H):
    z=np.full((H,W),-1e9); o=np.full((H,W),-1)
    for t in range(len(T)):
        a,b,c=T[t]; ax,ay=P[a,0],P[a,1]; bx,by=P[b,0],P[b,1]; cx,cy=P[c,0],P[c,1]; d=(bx-ax)*(cy-ay)-(by-ay)*(cx-ax)
        if abs(d)<1e-9: continue
        for y in range(max(int(min(ay,by,cy)),0),min(int(max(ay,by,cy))+1,H-1)+1):
            for x in range(max(int(min(ax,bx,cx)),0),min(int(max(ax,bx,cx))+1,W-1)+1):
                u=((bx-x)*(cy-y)-(by-y)*(cx-x))/d; v=((cx-x)*(ay-y)-(cy-y)*(ax-x))/d; w=1-u-v
                if u<0 or v<0 or w<0: continue
                zz=u*P[a,2]+v*P[b,2]+w*P[c,2]
                if zz>z[y,x]: z[y,x]=zz; o[y,x]=t
    return o
def seen(X,T,mid,size,n=1400):
    s=np.zeros(len(T),bool)
    for yaw in range(0,360,30):
        for pt in(-50,-20,0,30,60):
            a,b=np.radians(yaw),np.radians(pt); R=np.array([[np.cos(a),0,-np.sin(a)],[0,1,0],[np.sin(a),0,np.cos(a)]]); R=np.array([[1,0,0],[0,np.cos(b),-np.sin(b)],[0,np.sin(b),np.cos(b)]])@R
            Q=(X-mid)@R.T; k=n/size; o=idras(np.stack([Q[:,0]*k+n/2,-Q[:,1]*k+n/2,Q[:,2]*k],1),T,n,n); s[np.unique(o[o>=0])]=True
    return s
hw=W4[USED][:,[JI[('head',0)],JI[('jaw',0)]]].sum(1)

b=Body('male'); T,X=b.of(); H=T[JI[('head',0)]]; C=(X-H)*100
body=(GR=='body'); hv=body
VIS=seen(X,TR,H+[0,.0,.0],.6)
def ray(ax,p,sgn,allow,D=C):
    """first hit going against sgn*axis at the two other co-ordinates p"""
    o=[i for i in range(3) if i!=ax]; t=TR[allow]; q=D[t][:,:,o]; a,b_,c=q[:,0],q[:,1],q[:,2]
    d=(b_[:,0]-a[:,0])*(c[:,1]-a[:,1])-(b_[:,1]-a[:,1])*(c[:,0]-a[:,0]); d=np.where(abs(d)<1e-12,1e-12,d)
    u=((b_[:,0]-p[0])*(c[:,1]-p[1])-(b_[:,1]-p[1])*(c[:,0]-p[0]))/d; v=((c[:,0]-p[0])*(a[:,1]-p[1])-(c[:,1]-p[1])*(a[:,0]-p[0]))/d; w=1-u-v
    ok=(u>=-1e-6)&(v>=-1e-6)&(w>=-1e-6)
    if not ok.any(): return None
    h=u*D[t[:,0],ax]+v*D[t[:,1],ax]+w*D[t[:,2],ax]; k=np.where(ok,h*sgn,-1e9).argmax()
    return t[k],np.array([u[k],v[k],w[k]]),(np.array([u[k],v[k],w[k]])@D[t[k]])
jw=W4[USED][:,JI[('jaw',0)]]
V=dict(
h1=('F',2.6,10.6),h2=('S',6.5,9.6),b1=('F',1.5,6.0),bm=('F',3.2,6.3),b2=('F',4.75,5.95),r1=('F',.75,4.4),
c1=('F',1.6,4.3),c2=('F',2.7,4.95),c3=('F',4.1,4.85),c4=('F',4.95,4.1),
e1=('E',1.95,3.6),e2=('E',2.7,4.15),e3=('E',3.7,4.2),e4=('E',4.45,3.75),e5=('E',3.8,3.4),e6=('E',2.7,3.35),
q1=('F',1.5,2.9),q2=('F',2.7,2.45),q3=('F',4.0,2.55),q4=('F',5.05,3.2),
n1=('F',.8,1.0),t1=('F',.7,-.05),u1=('F',.45,-1.1),w1=('F',1.15,1.25),w2=('F',1.8,.25),w3=('F',1.6,-.75),
a1=('F',5.35,2.2),ck=('F',3.6,.6),p1=('F',.55,-2.15),p2=('F',2.45,-3.1),p4=('F',3.5,-3.1),
mu=('V',.95,-3.1,11.2,0),ml=('V',.95,-3.2,11.2,1),iu=('V',1.0,-2.9,8.5,0),il=('V',1.0,-3.6,8.5,1),
lb=('F',.95,-4.3),cf=('F',1.3,-5.1),ch=('F',1.5,-6.5),j1=('F',3.0,-5.6),jm=('S',4.8,-3.4),
cb=('B',1.6,9.0),ds=('B',3.3,7.0),d2=('B',4.3,4.3),th=('B',1.5,4.9),ja=('S',1.2,-4.0),
b3=('S',5.8,5.9),z1=('S',4.9,3.4),a3=('S',5.0,1.2),
s1=('S',1.,8.6),s2=('S',-4.,8.6),s3=('S',2.0,4.8),s4=('S',-2.6,5.2),s5=('S',-2.2,.0),s6=('S',2.0,-1.0),
k1=('T',2.6,3.0),k2=('T',5.0,1.0),k3=('T',2.8,-5.),k4=('T',5.0,-4.),K1=('K',2.8,7.6),K2=('S',-6.5,7.6),K3=('K',2.6,1.0),K4=('S',-5.2,1.0),N1=('K',2.5,-4.2),N2=('S',-3.6,-2.4),
nt=('S',1.0,-7.2),nb=('S',-2.6,-6.6),
R1=('S',1.2,3.7),R2=('S',.4,4.5),R3=('S',-.8,4.1),R4=('S',-1.1,2.4),R5=('S',-.1,.2),R6=('S',.9,-.6),R7=('S',1.5,1.4),E1=('S',.7,1.9),E2=('S',.3,3.3))
CP='h1 b1|b1 r1|r1 n1|n1 t1|t1 u1|u1 p1|p1 mu|ml lb|lb cf|cf ch|ch cb|cb th|h1 k1|k1 k3|k3 K1|K1 K3|K3 N1|mu iu|iu il|il ml'
SP='''b1 bm b2 h2 h1|b2 b3 h2|b1 bm c2 c1 r1|bm b2 c3 c2|b2 b3 c4 c3|c1 c2 e2 e1|c2 c3 e3 e2|c3 c4 e4 e3|e1 e6 q2 q1|e6 e5 q3 q2|e5 e4 q4 q3|c4 q4 e4|c1 e1 q1|
r1 c1 q1 w1 n1|n1 w1 w2 w3 t1|t1 w3 u1|q1 q2 ck w2 w1|q2 q3 ck|q3 q4 a1 ck|u1 w3 p2 p1|w3 w2 p2|w2 ck p4 p2|p1 p2 mu|ml p2 lb|lb p2 j1 cf|p2 p4 j1|
ck a1 jm p4|p4 jm j1|jm d2 ds j1|jm ja d2|cf j1 ds ch|ch ds cb|cb ds d2 th|b3 z1 q4 c4|q4 z1 a3 a1|b3 s3 z1|z1 s3 s6 a3|a1 a3 jm|a3 s6 jm|s6 ja jm|
b3 s3 s1 h2|s3 s4 s2 s1|h2 s1 k2|k2 s1 s2 k4|k4 s2 K2|h1 h2 k2 k1|k1 k2 k4 k3|k3 k4 K2 K1|K1 K2 K4 K3|K3 K4 N2 N1|s4 s5 K4 K2 s2|s5 N2 K4|
d2 ja nt|ja s6 s5 nb nt|s5 N2 nb|mu p2 iu|iu p2 il|il p2 ml|
R1 R2 R3 E2|R3 R4 E2|R4 R5 E1 E2|R5 R6 R7 E1|R7 R1 E2 E1|s3 R2 R1|s3 s4 R3 R2|s4 s5 R5 R4 R3|s5 s6 R6 R5|s6 s3 R1 R7 R6'''.replace('\n','')
allow=body&VIS; Vn=normals(X,TR); bv=np.zeros(len(X),bool); bv[np.unique(TR[body])]=True
rim=np.zeros(len(X),bool); vv=np.unique(TR[body&VIS]); rim[vv]=True
def place(d):
    k=d[0]
    if k=='V':
        g=np.where(bv&(jw>.6 if d[4] else jw<.1)&(hw>.5)&(C[:,0]>.3))[0]; i=g[((C[g]-np.array(d[1:4]))**2).sum(1).argmin()]; return np.array([i,i,i]),np.array([1.,0,0])
    if k=='E':
        g=np.where(rim&(C[:,2]>7)&(np.hypot(C[:,0]-d[1],C[:,1]-d[2])<.8))[0]; i=g[(np.hypot(C[g,0]-d[1],C[g,1]-d[2])-0.02*C[g,2]).argmin()]; return np.array([i,i,i]),np.array([1.,0,0])
    ax,s,p={'F':(2,1,(d[1],d[2])),'K':(2,-1,(d[1],d[2])),'S':(0,1,(d[2],d[1])),'T':(1,1,(d[1],d[2])),'B':(1,-1,(d[1],d[2]))}[k]
    if k=='B': al=allow&(C[TR][:,:,1].max(1)<-4)&(C[TR][:,:,1].min(1)>-9.5)
    else: al=allow
    r=ray(ax,p,s,al); return r[0],r[1]
names=list(V); idx=[]; wt=[]
for n in names:
    i,w=place(V[n]); idx.append(i); wt.append(np.clip(w,0,1)/np.clip(w,0,1).sum())
nid={n:i for i,n in enumerate(names)}; nh=len(names)
for i in range(nh): idx.append(MI[idx[i]]); wt.append(wt[i])   # the right half
# the cut through the neck
cut=lambda P:(P-H)@np.array([0,1.,.42])*100+11.2   # above: goes
D=cut(X); hd=np.zeros(len(X),bool); hd[np.unique(TR[body&(np.linalg.norm(C[TR].mean(1),axis=1)<30)&(np.abs(C[TR][:,:,0]).max(1)<12)])]=True
gone=body&hd[TR].all(1)&(D[TR]>0).all(1); part=body&hd[TR].all(1)&(D[TR]>0).any(1)&~gone
cv={}; keep=[]; loop=[]
def cv_(a,b):
    k=(min(a,b),max(a,b))
    if k not in cv:
        a,b=k; t=D[a]/(D[a]-D[b]); cv[k]=len(idx); idx.append(np.array([a,b,b])); wt.append(np.array([1-t,t,0]))
    return cv[k]
E0=1<<20   # corners from here on are bound ones
for t in np.where(part)[0]:
    q=[]; c=[]
    for a,b in zip(TR[t],np.roll(TR[t],-1)):
        if D[a]<=0: q.append(a)
        if (D[a]<=0)!=(D[b]<=0): v=cv_(a,b)+E0; q.append(v); c.append(v-E0)
    for i in range(1,len(q)-1): keep.append((q[0],q[i],q[i+1]))
    loop.append(c)
idx=np.array(idx); wt=np.array(wt); Q0=(X[idx]*wt[:,:,None]).sum(1); Cq=(Q0-H)*100
# loop in order by angle
lv=sorted(cv.values(),key=lambda i:np.arctan2(Cq[i,0],Cq[i,2]+2)); lv=np.array(lv); an=np.arctan2(Cq[lv,0],Cq[lv,2]+2)
mir=lambda i: i+nh if i<nh else i-nh
P=[]
for q in CP.split('|'):
    a=[nid[n] for n in q.split()]; P.append(a+[mir(i) for i in a[::-1]])
for q in SP.split('|'):
    a=[nid[n] for n in q.split()]; P.append(a); P.append([mir(i) for i in a[::-1]])
def between(a,b): return list(lv[(an>=a-1e-6)&(an<=b+1e-6)])
near=lambda a: an[np.abs(an-a).argmin()]
A=[near(x) for x in(.28,1.0,1.95,2.75)]; N=lambda s:[nid[n] for n in s.split()]
def neck(top,a,b): 
    P.append(top+between(a,b)[::-1] if 0 else top+between(a,b))
    m=[mir(i) for i in top]; P.append(m+between(-b,-a)[::-1])
neck(N('nt d2 th'),A[0],A[1]); neck(N('nb nt'),A[1],A[2]); neck(N('N1 N2 nb'),A[2],A[3])
P.append([nid['th']+nh,nid['th']]+between(-A[0],A[0])[::-1])
P.append([nid['N1'],nid['N1']+nh]+list(lv[an<=-A[3]+1e-6][::-1])+list(lv[an>=A[3]-1e-6][::-1]))
def nrm(q,Y): p=Y[q]; r=np.cross(p,np.roll(p,-1,0)).sum(0); return r/np.linalg.norm(r)
from collections import Counter
def orient():
    # two planes sharing an edge must run along it in opposite ways; start from the forehead
    ed={}
    for i,q in enumerate(P):
        for a,b in zip(q,q[1:]+q[:1]): ed.setdefault((min(a,b),max(a,b)),[]).append((i,a<b))
    if nrm(P[0],Q0)[2]<0: P[0].reverse()
    flip={0:False}; st=[0]
    # note edges by present order
    ed={}
    for i,q in enumerate(P):
        for a,b in zip(q,q[1:]+q[:1]): ed.setdefault((min(a,b),max(a,b)),[]).append((i,a<b))
    while st:
        i=st.pop()
        for a,b in zip(P[i],P[i][1:]+P[i][:1]):
            d=(a<b)^flip[i]
            for j,e in ed[(min(a,b),max(a,b))]:
                if j==i: continue
                f=(e==d)
                if j in flip:
                    if flip[j]!=f: print('twist',[names[k%nh] if k<2*nh else k for k in P[j]])
                else: flip[j]=f; st.append(j)
    for i,q in enumerate(P):
        if i not in flip: print('loose',[names[k%nh] if k<2*nh else k for k in q])
        elif flip[i]: q.reverse()
    for k,v in ed.items():
        if len(v)!=2 and not(k[0]>=2*nh): print('edge',len(v),[names[j%nh]+('r' if j>=nh else '') if j<2*nh else j for j in k])
orient()
def tri(q,Y):
    """ears off a plane's outline, seen along its own normal"""
    n=nrm(q,Y); q=list(q); o=[]
    while len(q)>3:
        best=None
        for i in range(len(q)):
            a,b,c=q[i-1],q[i],q[(i+1)%len(q)]; A_,B_,C_=Y[a],Y[b],Y[c]; ar=np.cross(B_-A_,C_-B_)@n
            if ar<=1e-12: continue
            if any(all(np.cross(v-u,Y[k]-u)@n>-1e-12 for u,v in((A_,B_),(B_,C_),(C_,A_))) for k in q if k not in(a,b,c)): continue
            l=[np.linalg.norm(A_-B_),np.linalg.norm(B_-C_),np.linalg.norm(C_-A_)]; g=ar/max(l)**2
            if best is None or g>best[0]: best=(g,i)
        i=best[1] if best else 1
        o.append((q[i-1],q[i],q[(i+1)%len(q)])); q.pop(i)
    return o+[tuple(q)]
eyes_=np.isin(GR,['body','helper-l-eye','helper-r-eye'])
b, g = Body('male'), Body('female')
