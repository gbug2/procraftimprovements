"""MakeHuman's body as its files have it: its corners and faces, and what each target moves."""
import json, os, re
import numpy as np

MAKEHUMAN = os.environ['MAKEHUMAN']
HERE = os.path.dirname(os.path.abspath(__file__))
D = os.path.join(MAKEHUMAN, 'data') + '/'
def load_obj(p):
    v=[];f=[];g=[];cur=None
    for l in open(p):
        if l.startswith('v '): v.append([float(x) for x in l.split()[1:4]])
        elif l.startswith('g '): cur=l.split()[1]
        elif l.startswith('f '): f.append([int(x.split('/')[0])-1 for x in l.split()[1:]]); g.append(cur)
    return np.array(v),f,np.array(g)
V,F,G=load_obj(D+'3dobjs/base.obj')
_c={}
def target(n):
    if n not in _c:
        o=np.zeros_like(V)
        a=[l.split() for l in open(D+'targets/'+n+'.target') if l.strip() and l[0]!='#']
        if not a: _c[n]=o; print("empty",n); return o
        i=np.array([int(x[0]) for x in a]); d=np.array([[float(y) for y in x[1:4]] for x in a])
        o=np.zeros_like(V); o[i]=d; _c[n]=o
    return _c[n]
