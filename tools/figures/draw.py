"""Pictures of a mesh, to look at while it is laid out."""
import numpy as np, numba as nb
from PIL import Image
@nb.njit(cache=True)
def ras(P,N,C,T,W,H):
    img=np.full((H,W,3),0.94,np.float32); z=np.full((H,W),-1e9,np.float32)
    L=np.array([-0.55,0.62,0.56]); L/=np.sqrt((L*L).sum())
    for t in range(T.shape[0]):
        a,b,c=T[t]; ax,ay=P[a,0],P[a,1]; bx,by=P[b,0],P[b,1]; cx,cy=P[c,0],P[c,1]
        d=(bx-ax)*(cy-ay)-(by-ay)*(cx-ax)
        if abs(d)<1e-9: continue
        x0=max(int(min(ax,bx,cx)),0); x1=min(int(max(ax,bx,cx))+1,W-1); y0=max(int(min(ay,by,cy)),0); y1=min(int(max(ay,by,cy))+1,H-1)
        for y in range(y0,y1+1):
            for x in range(x0,x1+1):
                u=((bx-x)*(cy-y)-(by-y)*(cx-x))/d; v=((cx-x)*(ay-y)-(cy-y)*(ax-x))/d; w=1-u-v
                if u<0 or v<0 or w<0: continue
                zz=u*P[a,2]+v*P[b,2]+w*P[c,2]
                if zz>z[y,x]:
                    z[y,x]=zz; n=u*N[a]+v*N[b]+w*N[c]; l=np.sqrt((n*n).sum())+1e-12; n=n/l
                    if n[2]<0: n=-n
                    lit=max((n[0]*L[0]+n[1]*L[1]+n[2]*L[2]+.12)/1.12,0.); s=0.86*lit+0.1+0.1*(.5+.5*n[1]); s*=0.62+0.38*min(n[2]/.55,1)
                    for k in range(3): img[y,x,k]=min(C[t,k]*s,1.)**(1/2.2)
    return img
def normals(P,T):
    n=np.cross(P[T[:,1]]-P[T[:,0]],P[T[:,2]]-P[T[:,0]]); o=np.zeros_like(P)
    for k in range(3): np.add.at(o,T[:,k],n)
    return o/(np.linalg.norm(o,axis=1,keepdims=True)+1e-12)
def view(P,T,mid,size,yaw,W=600,H=600,N=None,C=None,pitch=0):
    P=P-np.array(mid); N=normals(P,T) if N is None else N
    a=np.radians(yaw); R=np.array([[np.cos(a),0,-np.sin(a)],[0,1,0],[np.sin(a),0,np.cos(a)]])
    b=np.radians(pitch); R=np.array([[1,0,0],[0,np.cos(b),-np.sin(b)],[0,np.sin(b),np.cos(b)]])@R
    Q=P@R.T; M=N@R.T; k=H/size*2
    S=np.stack([Q[:,0]*k+W,-Q[:,1]*k+H,Q[:,2]*k],1)
    C=np.tile(np.array([[.62,.57,.52]]),(len(T),1)) if C is None else C
    im=ras(S.astype(np.float64),M.astype(np.float64),C.astype(np.float64),T.astype(np.int64),W*2,H*2)
    return Image.fromarray((im*255).astype(np.uint8)).resize((W,H),Image.BOX)
def sheet(ims,n,path):
    w,h=ims[0].size; o=Image.new('RGB',(w*n,h*((len(ims)+n-1)//n)))
    for i,x in enumerate(ims): o.paste(x,(i%n*w,i//n*h))
    o.save(path)
