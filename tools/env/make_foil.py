"""Makes foil.hdr, the light a 3D card starts in: soft slanting bands of light in front of it, so
that metal anywhere on a flat card catches one and lets it go as the card is tilted, whichever way.
Ours, drawn here (the other environments are photographs: see make_env.py)."""

import os

import numpy as np

from make_env import OUT, brightest_irradiance, write_hdr

WIDTH, HEIGHT = 512, 256
# from one band to the next (radians across), and how much of that is lit
APART, LIT = 0.62, 0.2
# how far the bands lean: across for each radian up
LEAN = 0.7
DARK, BRIGHT = 0.16, 1.7
# the line of hard light down each band's middle: how wide, how bright
CORE, HARD = 0.055, 5.0


def main():
    up = (0.5 - (np.arange(HEIGHT) + 0.5) / HEIGHT) * np.pi
    round_ = ((np.arange(WIDTH) + 0.5) / WIDTH - 0.5) * 2 * np.pi
    e, a = np.meshgrid(up, round_, indexing="ij")
    x, y, z = np.cos(e) * np.sin(a), np.sin(e), -np.cos(e) * np.cos(a)
    # angles about the way from the card to the eye (+z), so that the bands have no seam there
    across, above = np.arctan2(x, np.abs(z) + 0.15), np.arcsin(np.clip(y, -1, 1))
    phase = (across + LEAN * above) / APART + 0.5
    off = phase - np.round(phase)
    band = BRIGHT * np.exp(-((off / LIT) ** 2)) + HARD * np.exp(-((off / CORE) ** 2))
    # each band a little warmer or cooler than the next
    warm = np.cos(np.pi * np.round(phase))[..., None] * np.array([0.07, 0.0, -0.09])
    rgb = DARK + band[..., None] * (1 + warm)
    # dimmer behind the card
    rgb *= np.where(z < 0, 0.6 + 0.4 * np.exp(z * 3), 1.0)[..., None]
    rgb /= brightest_irradiance(rgb)
    path = os.path.join(OUT, "foil.hdr")
    with open(path, "wb") as f:
        f.write(write_hdr(rgb))
    print(path, round(float(rgb.max()), 2), round(float(rgb.min()), 3))


if __name__ == "__main__":
    main()
