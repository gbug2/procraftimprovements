"""Writes the face mesh FacePaint maps the canvas over (android/app/src/main/assets/face/mesh.txt)
from MediaPipe's canonical face model (Apache License 2.0):

    python tools/face_mesh.py canonical_face_model.obj

https://github.com/google-ai-edge/mediapipe/blob/master/mediapipe/modules/face_geometry/data/canonical_face_model.obj
A line "v <u> <v>" for each of its 468 points, where it lies on the canvas (0 to 1, right and
down), then a line "f <a> <b> <c>" for each triangle; those over the open eyes and mouth are left out."""

import os
import sys

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                   'android', 'app', 'src', 'main', 'assets', 'face', 'mesh.txt')
HOLES = [
    {33, 7, 163, 144, 145, 153, 154, 155, 133, 173, 157, 158, 159, 160, 161, 246},
    {263, 249, 390, 373, 374, 380, 381, 382, 362, 398, 384, 385, 386, 387, 388, 466},
    {78, 95, 88, 178, 87, 14, 317, 402, 318, 324, 308, 415, 310, 311, 312, 13, 82, 81, 80, 191},
]


def main(path):
    lines = [line.split() for line in open(path, encoding='utf-8')]
    places = [(float(p[1]), 1 - float(p[2])) for p in lines if p and p[0] == 'vt']
    faces = [[tuple(int(n) - 1 for n in c.split('/')[:2]) for c in p[1:]] for p in lines if p and p[0] == 'f']
    at = {point: places[place] for face in faces for point, place in face}
    out = [f'v {at[i][0]:.6f} {at[i][1]:.6f}' for i in range(len(at))]
    for face in faces:
        points = [point for point, _ in face]
        if not any(set(points) <= hole for hole in HOLES):
            out.append('f ' + ' '.join(map(str, points)))
    with open(OUT, 'w', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(out) + '\n')


if __name__ == '__main__':
    main(sys.argv[1])
