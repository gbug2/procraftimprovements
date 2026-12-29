"""The man and the woman, and what each of their sliders moves."""
from rig import *
def lr(n,w): return [(n.replace('*/','%s/'%n.split('/')[0]) if 0 else n.replace('?',s),w) for s in 'lr']
A_='armslegs/'
M='measure/measure-'
def uni(s,m,w): return f'macrodetails/universal-{s}-young-{m}muscle-{w}weight'
def cup(m,w,c,f): return f'breast/female-young-{m}muscle-{w}weight-{c}cup-{f}firmness'
BASE={
 'male':[('cut-male',.55),(uni('male','max','average'),.80),('torso/torso-muscle-pectoral-incr',.45),('torso/torso-vshape-incr',.35),('stomach/stomach-tone-incr',.9),
   *lr('armslegs/?-upperarm-shoulder-muscle-incr',.4),*lr('armslegs/?-upperarm-muscle-incr',.25),*lr('armslegs/?-lowerarm-muscle-incr',.3),*lr('armslegs/?-upperleg-muscle-incr',.35),*lr('armslegs/?-lowerleg-muscle-incr',.35)],
 'female':[('cut-female',.3),(uni('female','max','average'),.38),('stomach/stomach-tone-incr',.6),(cup('average','average','max','average'),.22),(M+'waist-circ-decr',.25),
   *lr('armslegs/?-upperleg-muscle-incr',.2),*lr('armslegs/?-lowerleg-muscle-incr',.2)]}
FACE={ # the angular face the figures have, on what an average one is
 'male':[('head/head-square',.45),*lr('cheek/?-cheek-bones-incr',.7),*lr('cheek/?-cheek-volume-decr',.6),('chin/chin-bones-incr',.7),('chin/chin-prominent-incr',.45),('chin/chin-width-incr',.25),('head/head-fat-decr',.5),('nose/nose-hump-incr',.15),('nose/nose-scale-vert-incr',.25),('nose/nose-scale-horiz-decr',.25),('eyebrows/eyebrows-trans-forward',.4),('eyebrows/eyebrows-trans-down',.25),('mouth/mouth-scale-vert-decr',.2)],
 'female':[*lr('cheek/?-cheek-bones-incr',.6),*lr('cheek/?-cheek-volume-decr',.45),('chin/chin-bones-incr',.35),('head/head-fat-decr',.4),('nose/nose-scale-horiz-decr',.3),('nose/nose-scale-vert-incr',.15),('chin/chin-triangle',.25),('eyebrows/eyebrows-trans-forward',.2)]}
def sc(l,k): return [(n,w*k) for n,w in l]
def sliders(s):
    m=s=='male'
    d={
    'Weight':([(uni(s,'average','max'),1.35),('cut-'+s,-.3 if m else -.25)],[(uni(s,'average','min'),1.)]),
    'Muscle':([('cut-'+s,.35),(uni(s,'max','average'),.75 if m else .8),('torso/torso-muscle-pectoral-incr',.35 if m else .2),('torso/torso-muscle-dorsi-incr',.5),*lr('armslegs/?-upperarm-muscle-incr',.6),*lr('armslegs/?-upperarm-shoulder-muscle-incr',.6),*lr('armslegs/?-lowerarm-muscle-incr',.5),*lr('armslegs/?-upperleg-muscle-incr',.5),*lr('armslegs/?-lowerleg-muscle-incr',.4),(M+'neck-circ-incr',.3)],
              [('cut-'+s,-.55 if m else -.3),(uni(s,'max','average'),-.80 if m else -.38),(uni(s,'min','average'),.55)]),
    'Shoulders':([(M+'shoulder-dist-incr',1.),(M+'neck-circ-incr',.12)],[(M+'shoulder-dist-decr',1.),(M+'neck-circ-decr',.1)]),
    'Chest':([('torso/torso-scale-depth-incr',.35),('torso/torso-scale-horiz-incr',.25),('torso/torso-muscle-pectoral-incr',.9 if m else .4)],[('torso/torso-scale-depth-decr',.35),('torso/torso-scale-horiz-decr',.25),('torso/torso-muscle-pectoral-decr',.6 if m else .2)]),
    'Back':([('torso/torso-muscle-dorsi-incr',1.),('torso/torso-vshape-incr',.5)],[('torso/torso-muscle-dorsi-decr',.8),('torso/torso-vshape-decr',.4)]),
    'Waist':([(M+'waist-circ-incr',1.),(M+'underbust-circ-incr',.2)],[(M+'waist-circ-decr',.85),(M+'underbust-circ-decr',.15)]),
    'Belly':([('stomach/stomach-pregnant-incr',.5),(M+'waist-circ-incr',.35),('stomach/stomach-tone-decr',.4)],[('stomach/stomach-pregnant-decr',.6),('stomach/stomach-tone-incr',.3)]),
    'Hips':([('hip/hip-scale-horiz-incr',.65),(M+'hips-circ-incr',.35),(M+'thigh-circ-incr',.12)],[('hip/hip-scale-horiz-decr',.6),(M+'hips-circ-decr',.3),(M+'thigh-circ-decr',.12)]),
    'Butt':([('buttocks/buttocks-volume-incr',1.75),(M+'hips-circ-incr',.25),(M+'thigh-circ-incr',.2)],[('buttocks/buttocks-volume-decr',1.3),(M+'hips-circ-decr',.15)]),
    'UpperArms':([(M+'upperarm-circ-incr',.6),*lr('armslegs/?-upperarm-muscle-incr',.6),*lr('armslegs/?-upperarm-shoulder-muscle-incr',.4),*lr('armslegs/?-lowerarm-muscle-incr',.25)],[(M+'upperarm-circ-decr',.9),*lr('armslegs/?-upperarm-shoulder-muscle-decr',.3)]),
    'Forearms':([*lr('armslegs/?-lowerarm-scale-depth-incr',.35),*lr('armslegs/?-lowerarm-muscle-incr',1.),*lr('armslegs/?-lowerarm-fat-incr',.3)],[*lr('armslegs/?-lowerarm-fat-decr',.8),*lr('armslegs/?-lowerarm-muscle-decr',.8)]),
    'ArmLength':([(M+'upperarm-length-incr',.5),(M+'lowerarm-length-incr',.5)],[(M+'upperarm-length-decr',.5),(M+'lowerarm-length-decr',.5)]),
    'Thighs':([(M+'thigh-circ-incr',.75),*lr('armslegs/?-upperleg-muscle-incr',.5),(M+'hips-circ-incr',.2),(M+'knee-circ-incr',.35)],[(M+'thigh-circ-decr',.9),(M+'hips-circ-decr',.15),(M+'knee-circ-decr',.3)]),
    'Calves':([(M+'calf-circ-incr',.8),*lr('armslegs/?-lowerleg-muscle-incr',.3),(M+'knee-circ-incr',.25),(M+'ankle-circ-incr',.3)],[(M+'calf-circ-decr',.9),(M+'knee-circ-decr',.2),(M+'ankle-circ-decr',.25)]),
    'LegLength':([(M+'upperleg-height-incr',.5),(M+'lowerleg-height-incr',.5)],[(M+'upperleg-height-decr',.5),(M+'lowerleg-height-decr',.5)]),
    'Neck':([(M+'neck-circ-incr',1.5)],[(M+'neck-circ-decr',1.1)]),
    'Hands':([*lr('armslegs/?-hand-scale-incr',.5)],[*lr('armslegs/?-hand-scale-decr',.5)]),
    'Feet':([*lr('armslegs/?-foot-scale-incr',.5)],[*lr('armslegs/?-foot-scale-decr',.5)]),
    'Face':(sc(FACE[s],.8),sc(FACE[s],-1.)),
    }
    if not m: d['Breasts']=([(cup('average','average','max','max'),.62),(cup('average','average','max','average'),.12)],[(cup('average','average','max','average'),-.22),(cup('average','average','min','average'),.9)])
    return d
_cut={}
def cut(s):
    """what of the muscles is only their edges: the strong body's change without its smooth part"""
    if s not in _cut:
        D=target(uni(s,'max','average')); n=len(V); E=np.array([(a,b) for f,g in FQ if g=='body' for a,b in zip(f,f[1:]+f[:1])])
        adj=sp.coo_matrix((np.ones(2*len(E)),(np.r_[E[:,0],E[:,1]],np.r_[E[:,1],E[:,0]])),(n,n)).tocsr(); adj.data[:]=1
        deg=np.asarray(adj.sum(1)).ravel(); q=sp.diags(1/np.maximum(deg,1))@adj; S=D.copy()
        for _ in range(26): S[deg>0]=(.4*S+.6*(q@S))[deg>0]
        own=W4[:,[JI[k] for k in(('hips',0),('waist',0),('chest',0),('shoulder',1),('shoulder',-1),('upper-arm',1),('upper-arm',-1),('forearm',1),('forearm',-1),('thigh',1),('thigh',-1),('shin',1),('shin',-1))]+[TI[(k,z)] for k in('upper-arm','forearm','thigh') for z in(1,-1)]].sum(1)
        _cut[s]=(D-S)*own[:,None]
    return _cut[s]
def total(l): return .1*sum(((cut(n[4:]) if n.startswith('cut-') else target(n))*w for n,w in l),np.zeros_like(V))
def base(s):
    P=.1*V.copy()
    for e in ('african','asian','caucasian'): P+=.1*target(f'macrodetails/{e}-{s}-young')*({'caucasian':.5,'african':.25,'asian':.25}[e])
    return P+total([(f'macrodetails/proportions/{s}-young-averagemuscle-averageweight-idealproportions',.7)]+BASE[s]+FACE[s])
# ---- what a mannequin leaves plain: filled in smoothly from what is round it (the same linear step on every shape)
STIFF=4e2
def filler():
    P=base('female'); body=np.unique(np.concatenate([np.array(f) for f,g in FQ if g=='body'])); n=len(V)
    E=np.array([(a,b) for f,g in FQ if g=='body' for a,b in zip(f,f[1:]+f[:1])])
    adj=sp.coo_matrix((np.ones(2*len(E)),(np.r_[E[:,0],E[:,1]],np.r_[E[:,1],E[:,0]])),(n,n)).tocsr(); adj.data[:]=1
    # by how far apart the corners are, so that the close rings round a tip do not hold it up
    e=adj.tocoo(); l=np.maximum(np.linalg.norm(P[e.row]-P[e.col],axis=1),2e-4); w=sp.coo_matrix((1/l,(e.row,e.col)),(n,n)).tocsr(); m=np.bincount(e.row,l,n)/4
    L=sp.diags(np.asarray(w.sum(1)).ravel())-w; B=(L@sp.diags(1/np.maximum(m,1e-6))@L+STIFF*L).tocsr()
    hole=np.zeros(n,bool)
    hole|=(np.abs(target('breast/nipple-size-incr')).sum(1)+np.abs(target('breast/nipple-point-incr')).sum(1))>1e-6
    print('tips',hole.sum())
    for _ in range(3): hole|=np.asarray(adj@hole.astype(float)).ravel()>0
    root=P[JV[0]].mean(0)
    c=P[body]; mid=c[(abs(c[:,0])<.006)&(abs(c[:,2]-root[2])<.05)]; crotch=mid[mid[:,1]<root[1]+.05]
    print('crotch y',crotch[:,1].min(),'root',root)
    lo=crotch[:,1].min(); global LOW; LOW=lo
    hole|=(abs(P[:,0])<.030)&(P[:,1]<lo+.075)&(P[:,1]>lo-.03)&(P[:,2]>root[2]-.075)
    ok=np.zeros(n,bool); ok[body]=True; hole&=ok
    h=np.where(hole)[0]; k=np.where(~hole&ok)[0]; print('filled',len(h))
    lu=sl.splu(B[h][:,h].tocsc()); Bk=B[h][:,k]
    def fill(P): P=P.copy(); P[h]=lu.solve(-(Bk@P[k])); return P
    return fill
fill=filler()
class Body:
    def __init__(b,s):
        P=fill(base(s)); b.fit=Fit(P); b.T,b.X=b.fit(P); floor=b.X[:,1].min(); b.T[:,1]-=floor*(np.array([j['parent']<0 for j in J]).any()); b.X[:,1]-=floor
        T0,X0=b.fit(fill(np.zeros_like(P))); b.m={}
        for k,pm in sliders(s).items():
            for sg,l in zip((1,-1),pm):
                t,x=b.fit(fill(total(l))); b.m[k,sg]=(t,x)
        # the head by itself
        i=JI[('head',0)]; hw=W4[USED][:,[i,JI[('jaw',0)],JI[('eye',1)],JI[('eye',-1)]]].sum(1); own=[i for i,j in enumerate(J) if j['key'] in('jaw','eye')]
        for sg,k in((1,.22),(-1,.18)):
            x=(b.X-b.T[i])*hw[:,None]*k*sg; t=np.zeros_like(b.T); t[own]=(b.T[own]-b.T[i])*k*sg; b.m['Head',sg]=(t,x)
        # the feet stay on the ground
        for k,(t,x) in list(b.m.items()):
            Y=b.X+x; f=Y[:,1].min()
            if k[0] in('LegLength','Feet','Weight','Muscle','Calves'): x=x-[0,f,0]; t=t-[0,f,0]
            b.m[k]=(t,x)
    def of(b,**c):
        T,X=b.T.copy(),b.X.copy()
        for k,v in c.items():
            if v and k!='Height': t,x=b.m[k,1 if v>0 else -1]; T+=abs(v)*t; X+=abs(v)*x
        h=1+.14*c.get('Height',0); return T*h,X*h
