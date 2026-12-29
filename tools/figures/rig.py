"""MakeHuman's skin on the Poser's own joints (joints.txt, as crates/engine/src/figure/build.rs has them):
its A-stance turned to the figure's T, and which joints each corner goes by."""
from makehuman import *
import scipy.sparse as sp, scipy.sparse.linalg as sl
SK=json.load(open(D+'rigs/default.mhskel')); WT=json.load(open(D+'rigs/default_weights.mhw'))['weights']
# ---- faces: skin, eyes, teeth
KEEP=('body','helper-l-eye','helper-r-eye','helper-upper-teeth','helper-lower-teeth','helper-tongue')
FQ=[(F[i],G[i]) for i in range(len(F)) if G[i] in KEEP]
# ---- the figure's own joints (as build.rs has them), read from the engine
J=[]
for l in open(os.path.join(HERE, 'joints.txt')):
    if l.startswith('J body'):
        m=re.match(r'J body (\d+) (\S+) (-?\d) (-?\d+) (\[.*?\]) (\[\[.*?\]\]) (\[\[.*?\]\])',l)
        J.append(dict(key=m[2].replace('_',' '),side=int(m[3]),parent=int(m[4]),at=np.array(json.loads(m[5])),axes=np.array(json.loads(m[6])),lim=np.array(json.loads(m[7]))))
NJ=len(J); JI={(j['key'],j['side']):i for i,j in enumerate(J)}
FN=dict(thumb=1,index=2,middle=3,ring=4,little=5)
HEAD={'hips':'root','waist':'spine04','chest':'spine02','neck':'neck01','head':'head','jaw':'jaw','eye':'eye','shoulder':'clavicle','upper-arm':'upperarm01','forearm':'lowerarm01','hand':'wrist','thigh':'upperleg01','shin':'lowerleg01','foot':'foot','toes':'toe2-1'}
def bone_of(j):
    k=j['key']; s={1:'.L',-1:'.R',0:''}[j['side']]
    if k[-1].isdigit(): n,d=k.split(); return f'finger{FN[n]}-{d}{s}'
    return HEAD[k]+s
JV=[SK['joints'][bone_of(j)+'____head'] for j in J]
def jat(P): return np.array([P[v].mean(0) for v in JV])
# the half-turned joints between: (of, about what its twist, share kept)
TW=[]
for s in (1,-1):
    TW+= [('upper-arm',s,'upper-arm',s,-.6),('forearm',s,'hand',s,.5),('thigh',s,'thigh',s,-.6)]
NB=NJ+len(TW); TI={(t[0],t[1]):NJ+i for i,t in enumerate(TW)}
def mapped(b):
    s=1 if b.endswith('.L') else -1 if b.endswith('.R') else 0; n=b[:-2] if s else b
    q=lambda k,s=s:JI[(k,s)]
    if n in('root','spine05','pelvis'): return [(q('hips',0),1)]
    if n=='spine04': return [(q('waist',0),1)]
    if n=='spine03': return [(q('waist',0),.5),(q('chest',0),.5)]
    if n in('spine02','spine01','breast'): return [(q('chest',0),1)]
    if n=='neck01': return [(q('neck',0),1)]
    if n=='neck02': return [(q('neck',0),1)]
    if n=='neck03': return [(q('neck',0),.6),(q('head',0),.4)]
    if n=='clavicle': return [(q('shoulder'),1)]
    if n=='shoulder01': return [(q('shoulder'),.75),(TI[('upper-arm',s)],.25)]
    if n=='upperarm01': return [(TI[('upper-arm',s)],1)]
    if n=='upperarm02': return [(q('upper-arm'),1)]
    if n=='lowerarm01': return [(q('forearm'),1)]
    if n=='lowerarm02': return [(TI[('forearm',s)],1)]
    if n=='wrist' or n.startswith('metacarpal'): return [(q('hand'),1)]
    if n.startswith('finger'):
        a,b2=n[6:].split('-'); return [(q({v:k for k,v in FN.items()}[int(a)]+' '+b2),1)]
    if n=='upperleg01': return [(TI[('thigh',s)],1)]
    if n=='upperleg02': return [(q('thigh'),1)]
    if n.startswith('lowerleg'): return [(q('shin'),1)]
    if n=='foot': return [(q('foot'),1)]
    if n.startswith('toe'): return [(q('toes'),1)]
    if n=='eye': return [(q('eye'),1)]
    if n=='jaw' or n.startswith('tongue') or n in('special04','oris01','oris02','oris06','oris07') and not(n=='oris06' and s==0): return [(q('jaw',0),1)]
    return [(q('head',0),1)]
W=np.zeros((len(V),NB))
for b,l in WT.items():
    for v,w in l:
        for j,k in mapped(b): W[v,j]+=w*k
for f,g in FQ:
    if g=='helper-l-eye': W[f]=0; W[f,JI[('eye',1)]]=1
    if g=='helper-r-eye': W[f]=0; W[f,JI[('eye',-1)]]=1
    if g=='helper-upper-teeth': W[f]=0; W[f,JI[('head',0)]]=1
    if g in('helper-lower-teeth','helper-tongue'): W[f]=0; W[f,JI[('jaw',0)]]=1
USED=np.unique(np.concatenate([np.array(f) for f,_ in FQ]))
assert (W[USED].sum(1)>.5).all()
# (an arm raised draws up only its own shoulder, not the chest and the back beside it)
def tidy(P):
    A=jat(P); E=np.array([(a,b) for f,_ in FQ for a,b in zip(f,f[1:]+f[:1])]); n=len(V)
    adj=sp.coo_matrix((np.ones(2*len(E)),(np.r_[E[:,0],E[:,1]],np.r_[E[:,1],E[:,0]])),(n,n)).tocsr(); adj.data[:]=1
    deg=np.asarray(adj.sum(1)).ravel()+1e-9
    for s in (1,-1):
        S,E1=A[JI[('upper-arm',s)]],A[JI[('forearm',s)]]; d=(E1-S)/np.linalg.norm(E1-S)
        q=P-S; t=q@d; r=np.linalg.norm(q-t[:,None]*d,axis=1)
        k=np.clip((r-.062)/(.105-.062),0,1); k=k*k*(3-2*k); low=np.clip((S[1]+.01-P[:,1])/.05,0,1); k*=low
        arm=[TI[('upper-arm',s)],JI[('upper-arm',s)]]; mv=W[:,arm]*k[:,None]; W[:,arm]-=mv; W[:,JI[('chest',0)]]+=mv.sum(1)
        near=(np.linalg.norm(q,axis=1)<.20)&(t<.16)
        for _ in range(6):
            m=(adj@W)/deg[:,None]; W[near]=.5*W[near]+.5*m[near]
def plain(sex):
    # (a plain one, to tell what is arm and what is chest by)
    P=V.copy()
    for e in ('african','asian','caucasian'): P+=target(f'macrodetails/{e}-{sex}-young')/3
    P+=target(f'macrodetails/universal-{sex}-young-averagemuscle-averageweight')
    P+=target(f'macrodetails/proportions/{sex}-young-averagemuscle-averageweight-idealproportions')*.6
    return P*.1
tidy(plain('male'))
# the four that count most
o=np.argsort(-W,1)[:,:4]; w4=np.take_along_axis(W,o,1); w4/=w4.sum(1,keepdims=True)+1e-12
w4=np.round(w4*255); w4[:,0]+=255-w4.sum(1); w4/=255
W4=np.zeros_like(W); np.put_along_axis(W4,o,w4,1)
u=lambda a:a/np.linalg.norm(a)
def frame(d,b):
    d=u(d); b=u(b-d*(b@d)); return np.stack([d,b,np.cross(d,b)],1)
def swing(a,b):
    a,b=u(a),u(b); c=np.cross(a,b); K=np.array([[0,-c[2],c[1]],[c[2],0,-c[0]],[-c[1],c[0],0]]); return np.eye(3)+K+K@K/(1+a@b)
def about(ax,an):
    K=np.array([[0,-ax[2],ax[1]],[ax[2],0,-ax[0]],[-ax[1],ax[0],0]]); return np.eye(3)+np.sin(an)*K+(1-np.cos(an))*K@K
def rotvec(R):
    an=np.arccos(np.clip((np.trace(R)-1)/2,-1,1)); return an,(np.array([R[2,1]-R[1,2],R[0,2]-R[2,0],R[1,0]-R[0,1]])/(2*np.sin(an)+1e-12))
def turns(P):
    """each joint's turn from how the body stands in the file to how the Poser's figures rest"""
    A=jat(P); R=[np.eye(3)]*NB
    for s in (1,-1):
        g=lambda k:A[JI[(k,s)]]; X=np.array([s,0,0.]); m=np.array([1,s,s])  # (an axis on the right mirrored)
        up,fo=g('forearm')-g('upper-arm'),g('hand')-g('forearm'); b=np.cross(up,fo)
        bT=J[JI[('forearm',s)]]['axes'][0]
        R[JI[('upper-arm',s)]]=frame(X,bT)@frame(up,b).T; R[JI[('forearm',s)]]=frame(X,bT)@frame(fo,b).T
        ha=g('middle 1')-g('hand'); z=g('index 1')-g('little 1'); Z=np.array([0,0,1.])
        R[JI[('hand',s)]]=frame(X,Z)@frame(ha,z).T
        hz=R[JI[('hand',s)]].T@Z
        for n in ('index','middle','ring','little'):
            for d in '123':
                i=JI[(f'{n} {d}',s)]
                tip=np.array(P[SK['joints'][f'finger{FN[n]}-3'+{1:'.L',-1:'.R'}[s]+'____tail']].mean(0))
                dr=(A[JI[(f'{n} {int(d)+1}',s)]] if d!='3' else tip)-A[i]
                R[i]=frame(X,Z)@frame(dr,hz).T
        al=np.array([.66*s,-.28,.70]); 
        tip=np.array(P[SK['joints']['finger1-3'+{1:'.L',-1:'.R'}[s]+'____tail']].mean(0))
        t=[g('thumb 1'),g('thumb 2'),g('thumb 3'),tip]; bn=np.cross(t[2]-t[1],t[3]-t[2]); 
        if s==1 and False: print('thumb bend',np.degrees(np.arcsin(np.linalg.norm(np.cross(u(t[2]-t[1]),u(t[3]-t[2]))))))
        bt=J[JI[('thumb 1',s)]]['axes'][0]
        for d in range(3): R[JI[(f'thumb {d+1}',s)]]=frame(al,bt)@frame(t[d+1]-t[d],bn).T
        # the legs brought in under the hips, the feet still flat
        hi,an_=g('thigh'),g('foot'); a0=np.arctan2(s*(an_-hi)[0]-.022,-(an_-hi)[1]); L=about(Z,-s*a0)
        for k in('thigh','shin'): R[JI[(k,s)]]=L
        R[TI[('thigh',s)]]=L
        # twists between: R_child relative to parent split into swing and twist
        Ru=R[JI[('upper-arm',s)]]; sw=swing(up,X); q=Ru@sw.T; an,ax=rotvec(q)   # q twists about X
        R[TI[('upper-arm',s)]]=about(ax,an*.4)@sw
        Rf,Rh=R[JI[('forearm',s)]],R[JI[('hand',s)]]; r=Rh@Rf.T; an,ax=rotvec(r); tw=an*(ax@X)
        R[TI[('forearm',s)]]=about(X,tw*.5)@Rf
        if s==1: print('forearm to hand twist',np.degrees(tw))
    return np.array(R)
class Fit:
    def __init__(f,P):
        f.R=turns(P); Rt=f.R.transpose(0,2,1); f.Rt=Rt
        f.M=np.linalg.inv(np.einsum('vj,jab->vab',W4[USED],Rt))
    def __call__(f,P):
        """P (whole mesh, as the file stands) at the Poser's rest: joints, corners. Linear in P."""
        A=jat(P); T=np.zeros((NJ,3))
        for i,j in enumerate(J): T[i]=A[i] if j['parent']<0 else T[j['parent']]+f.R[j['parent']]@(A[i]-A[j['parent']])
        A=np.vstack([A]+[A[JI[(t[0],t[1])]] for t in TW]); TT=np.vstack([T]+[T[JI[(t[0],t[1])]] for t in TW])
        t=A-np.einsum('jab,jb->ja',f.Rt,TT)
        return T,np.einsum('vab,vb->va',f.M,P[USED]-W4[USED]@t)
def pose(T,X,ang,j=J):
    """corners at rest X bent by {(key,side):(bend,side,twist) degrees}, as the engine does"""
    Q=[None]*NB; At=[None]*NB
    for i,b in enumerate(J):
        a=np.radians(ang.get((b['key'],b['side']),(0,0,0))); v=b['axes'][0]*a[0]+b['axes'][1]*a[1]; n=np.linalg.norm(v)
        r=(about(v/n,n) if n>1e-9 else np.eye(3))@about(b['axes'][2],a[2]); p=b['parent']
        Q[i]=r if p<0 else Q[p]@r; At[i]=T[i] if p<0 else At[p]+Q[p]@(T[i]-T[p])
    for k,t in enumerate(TW):
        i=JI[(t[0],t[1])]; a=np.radians(ang.get((t[2],t[3]),(0,0,0))[2]); Q[NJ+k]=Q[i]@about(J[JI[(t[2],t[3])]]['axes'][2],a*t[4]); At[NJ+k]=At[i]
    T2=np.vstack([T]+[T[JI[(t[0],t[1])]] for t in TW]); Q=np.array(Q); At=np.array(At)
    t=At-np.einsum('jab,jb->ja',Q,T2)
    return np.einsum('vj,jab,vb->va',W4[USED],Q,X)+W4[USED]@t
remap=-np.ones(len(V),int); remap[USED]=np.arange(len(USED))
TR=remap[np.array([t for f,_ in FQ for t in ([f[:3]]+([[f[0],f[2],f[3]]] if len(f)==4 else []))])]
GR=np.array([g for f,g in FQ for _ in range(len(f)-2)])
