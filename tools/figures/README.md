# The Poser's realistic figures

`crates/engine/src/figure/real.bin` holds the realistic man and woman. These scripts make it from
MakeHuman's base mesh, targets, rig and weights, which its makers give under CC0 1.0. (MakeHuman's
own code is AGPL: none of it is used here.)

    pip install numpy scipy numba pillow
    curl -L https://codeload.github.com/makehumancommunity/makehuman/tar.gz/refs/heads/master | tar xz
    MAKEHUMAN=makehuman-master/makehuman python3 tools/figures/bake.py crates/engine/src/figure/real.bin

- `makehuman.py` reads its files.
- `rig.py` puts the skin on the Poser's joints. `joints.txt` is a copy of the body's joints in
  `figure/build.rs`: after changing those, write it again (index, key, side, parent, place, axes,
  limits).
- `shapes.py` is the two bodies and their sliders, each a sum of targets; what a mannequin has no
  need of is filled in smooth.
- `planar_head.py` is the head in planes, our own: its corners are named and placed there by hand.
- `planar_body.py` finds the planes of the rest.
- `bake.py` cuts out the hands and the head, and writes the file.
