"""Draws the new tab page wallpapers. Everything here is original and drawn by this file.

    python tools/gen-wallpapers.py              every picture
    python tools/gen-wallpapers.py dunes        only the ones named
    python tools/gen-wallpapers.py --out DIR    somewhere other than src/web/static/walls
    python tools/gen-wallpapers.py --small      quarter size, for a quick look (not the pixel art)

Needs Python 3 with numpy and Pillow. Each picture has its own fixed seed, so making one gives
the same bytes as making them all.

Pixel art is drawn at 640x360 straight in palette colours and saved like that: the page scales it
up with image-rendering: pixelated. The rest is drawn at 3840x2160 in floating point.
"""
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "src", "web", "static", "walls")
SCALE = 1.0  # 1 is 3840x2160
F = np.float32


# ---------------------------------------------------------------- shared

def hexrgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def rgb(h):
    return np.array(hexrgb(h), F) / 255


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def mix(a, b, t):
    return a + (b - a) * t


BAYER = np.array([[0]])
for _ in range(3):
    BAYER = np.block([[4 * BAYER, 4 * BAYER + 2], [4 * BAYER + 3, 4 * BAYER + 1]])
BAYER8 = (BAYER + .5) / 64
BAYER4 = (np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) + .5) / 16


class Noise:
    """Gradient noise that can be read at any coordinates."""

    def __init__(self, seed):
        a = np.random.default_rng(seed).random((256, 256), F) * 2 * np.pi
        self.gx, self.gy = np.cos(a), np.sin(a)

    def __call__(self, x, y):
        x, y = np.broadcast_arrays(np.asarray(x, F), np.asarray(y, F))
        xi, yi = np.floor(x), np.floor(y)
        fx, fy = x - xi, y - yi
        xi, yi = xi.astype(np.int32) & 255, yi.astype(np.int32) & 255
        x1, y1 = (xi + 1) & 255, (yi + 1) & 255
        u = fx * fx * fx * (fx * (fx * 6 - 15) + 10)
        v = fy * fy * fy * (fy * (fy * 6 - 15) + 10)
        gx, gy = self.gx, self.gy
        a = gx[yi, xi] * fx + gy[yi, xi] * fy
        b = gx[yi, x1] * (fx - 1) + gy[yi, x1] * fy
        c = gx[y1, xi] * fx + gy[y1, xi] * (fy - 1)
        d = gx[y1, x1] * (fx - 1) + gy[y1, x1] * (fy - 1)
        return ((a + (b - a) * u) * (1 - v) + (c + (d - c) * u) * v) * 1.5

    def fbm(self, x, y, n=4, gain=.5):
        s, k, f = 0, 1, 1
        for i in range(n):
            s = s + self(x * f + i * 17.3, y * f + i * 9.1) * k
            k, f = k * gain, f * 2.03
        return s


# ---------------------------------------------------------------- full resolution pictures

def size():
    return int(3840 * SCALE), int(2160 * SCALE)


def grid():
    """Coordinates in units of the picture's height; x runs 0..1.778."""
    w, h = size()
    y, x = np.mgrid[0:h, 0:w].astype(F)
    return (x + .5) / h, (y + .5) / h


def blur(a, r):
    """Wide blur in float: done small, brought back up smoothly. r is in picture heights."""
    w, h = size()
    px = r * h
    k = max(1, int(px / 4))
    im = Image.fromarray(a.astype(F), "F")
    small = im.resize((max(8, w // k), max(8, h // k)), Image.BOX) if k > 1 else im
    b = np.asarray(small)
    s = max(px / k, .3)
    n = int(s * 3) + 1
    g = np.exp(-.5 * (np.arange(-n, n + 1) / s) ** 2)
    g = (g / g.sum()).astype(F)
    for ax in (0, 1):
        p = np.pad(b, [(n, n) if i == ax else (0, 0) for i in (0, 1)], "edge")
        b = sum(np.take(p, np.arange(i, i + b.shape[ax]), ax) * g[i] for i in range(2 * n + 1))
    return np.asarray(Image.fromarray(b.astype(F), "F").resize((w, h), Image.BICUBIC)) if k > 1 else b


def grain(seed, size_px, amount):
    """Soft film grain. Coarser than a pixel, because WebP throws away anything finer."""
    w, h = size()
    r = np.random.default_rng(seed)
    n = r.standard_normal((int(h / size_px) + 2, int(w / size_px) + 2)).astype(F)
    return np.asarray(Image.fromarray(n, "F").resize((w, h), Image.BICUBIC)) * amount


def save_big(name, img, q=88, lossless=False, lift=1.0):
    w, h = size()
    a = np.clip(img, 0, 1) * 255
    t = np.tile(BAYER8, (h // 8 + 1, w // 8 + 1))[:h, :w, None]
    a = np.floor(a + t).clip(0, 255).astype(np.uint8)
    im = Image.fromarray(a, "RGB")
    p = os.path.join(OUT, name + ".webp")
    if lossless:
        im.save(p, "WEBP", lossless=True, quality=100, method=6)
    else:
        im.save(p, "WEBP", quality=q, method=6)
    if lift != 1:  # fine lines vanish at thumbnail size unless they are helped along
        im = Image.fromarray((np.clip(img * lift, 0, 1) * 255 + .5).astype(np.uint8), "RGB")
    im.resize((192, 108), Image.LANCZOS).save(os.path.join(OUT, name + "-s.webp"), "WEBP", quality=86 if lift == 1 else 96, method=6)


class Shape:
    """Flat shapes in picture heights, drawn at twice the size and brought down, so edges are smooth."""

    def __init__(self, ss=2):
        self.w, self.h = size()
        self.k = self.h * ss
        self.im = Image.new("L", (self.w * ss, self.h * ss))
        self.d = ImageDraw.Draw(self.im)

    def pts(self, p):
        return [(float(a) * self.k, float(b) * self.k) for a, b in p]

    def poly(self, p, v=255):
        self.d.polygon(self.pts(p), fill=v)

    def disc(self, x, y, r, v=255):
        k = self.k
        self.d.ellipse(((x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k), fill=v)

    def line(self, p, w, v=255):
        self.d.line(self.pts(p), fill=v, width=max(1, int(round(w * self.k))), joint="curve")

    def mask(self):
        return np.asarray(self.im.resize((self.w, self.h), Image.BOX)).astype(F) / 255

    def part(self):
        """Only the piece that has been drawn on: where it is, and its mask."""
        n = self.im.size[1] // self.h
        b = self.im.getbbox() or (0, 0, n, n)
        x0, y0, x1, y1 = b[0] // n, b[1] // n, -(-b[2] // n), -(-b[3] // n)
        m = self.im.crop((x0 * n, y0 * n, x1 * n, y1 * n)).resize((x1 - x0, y1 - y0), Image.BOX)
        return np.s_[y0:y1, x0:x1], np.asarray(m).astype(F) / 255


# ---------------------------------------------------------------- ground seen in perspective

class Ground:
    """Looks out over a height field. Finds, for every pixel, the point of ground it shows."""

    def __init__(self, hfun, w, h, horizon, focal, cam, z0, z1, nz, step=3):
        self.w, self.h = w, h
        z = np.geomspace(z0, z1, nz).astype(F)
        u = (np.arange(w, dtype=F) + .5 - w / 2) / focal
        # depth needs fine steps for clean crests; across the picture every third column will do
        c = np.minimum(np.arange(0, w + step, step), w - 1)
        i0 = np.minimum(np.arange(w) // step, len(c) - 2)
        k = ((np.arange(w) - c[i0]) / np.maximum(c[i0 + 1] - c[i0], 1)).astype(F)
        ys = np.empty((nz, w), F)
        for i in range(0, nz, 64):
            zz = z[i:i + 64, None]
            v = horizon + focal * (cam - hfun(u[c][None] * zz, zz)) / zz
            ys[i:i + 64] = v[:, i0] * (1 - k) + v[:, i0 + 1] * k
        env = np.minimum.accumulate(ys, 0)
        Z = np.full((h, w), np.inf, F)
        edge = np.full((h, w), np.nan, F)
        rows = np.arange(h, dtype=F) + .5
        for c in range(w):
            i = np.searchsorted(-env[:, c], -rows, "left")
            ok = i < nz
            j = i[ok]
            p = np.maximum(j - 1, 0)
            a, b = ys[p, c], ys[j, c]
            f = np.clip((a - rows[ok]) / np.maximum(a - b, 1e-4), 0, 1)
            Z[ok, c] = z[p] + (z[j] - z[p]) * f
            edge[ok, c] = env[p, c]
        self.Z, self.u, self.edge = Z, u, edge
        self.sky = ~np.isfinite(Z)
        self.top = env[-1]

    def soften(self, img, jump=1.06):
        """Smooths outlines where near ground stops in front of something further off."""
        Z, w = self.Z, self.w
        zz = np.where(self.sky, 1e9, Z)
        r, c = np.nonzero(zz[:-1] > zz[1:] * jump)
        # near surface begins at pixel r+1; its true top edge lies between the two centres
        i = r + 1
        near, far = img[i, c].copy(), img[r, c].copy()
        e = self.edge[r, c]
        e = np.where(np.isfinite(e), e, self.top[c])
        e = np.clip(e, r + .5, r + 1.5)
        k = (r + 1 - e)[:, None]
        img[r, c] = far + (near - far) * np.clip(k, 0, 1)
        img[i, c] = near + (far - near) * np.clip(-k, 0, 1)
        return img


# ---------------------------------------------------------------- pixel art

PW, PH = 640, 360
YY, XX = np.mgrid[0:PH, 0:PW]
B4 = np.tile(BAYER4, (PH // 4, PW // 4))
CHECK = (XX + YY) % 2 == 0


class Pixels:
    """A 640x360 canvas that only holds colours from its own palette."""

    def __init__(self, seed, **pal):
        self.names = list(pal)
        self.pal = [hexrgb(v) for v in pal.values()]
        self.ix = {n: i for i, n in enumerate(self.names)}
        self.a = np.zeros((PH, PW), np.uint8)
        self.rng = np.random.default_rng(seed)
        self.loose = np.zeros((PH, PW), bool)  # where single pixels are meant: stars, rain

    def put(self, mask, c):
        self.a[mask] = self.ix[c]

    def dot(self, x, y, c, loose=False):
        x, y = int(x), int(y)
        if 0 <= x < PW and 0 <= y < PH:
            self.a[y, x] = self.ix[c]
            if loose:
                self.loose[y, x] = True

    def rect(self, x0, y0, w, h, c):
        x0, y0, w, h = int(x0), int(y0), int(w), int(h)
        self.a[max(y0, 0):max(y0 + h, 0), max(x0, 0):max(x0 + w, 0)] = self.ix[c]

    def line(self, x0, y0, x1, y1, c, w=1):
        self.put(line(x0, y0, x1, y1, w), c)

    def ramp(self, field, names, mask=None, soft=.3):
        """Bands of colour; only the meeting of two bands is dithered (soft: how wide, 0 to .5)."""
        n = len(names)
        t = np.clip(np.nan_to_num(field), 0, 1) * (n - 1)
        b = np.floor(t)
        f = np.clip((t - b - .5) / (2 * soft + 1e-6) + .5, 0, 1)
        i = np.clip(b + (f > B4), 0, n - 1).astype(int)
        lut = np.array([self.ix[c] for c in names], np.uint8)
        if mask is None:
            mask = np.ones((PH, PW), bool)
        self.a[mask] = lut[i][mask]

    def swap(self, mask, table):
        """Recolours what is already there, e.g. to lay light or shade over it."""
        lut = np.arange(256, dtype=np.uint8)
        for a, b in table.items():
            lut[self.ix[a]] = self.ix[b]
        self.a[mask] = lut[self.a[mask]]

    def sprite(self, x, y, rows, key, flip=False):
        for j, row in enumerate(rows):
            if flip:
                row = row[::-1]
            for i, ch in enumerate(row):
                if ch in key:
                    self.dot(x + i, y + j, key[ch])

    def image(self):
        im = Image.fromarray(self.a, "P")
        im.putpalette([v for c in self.pal for v in c])
        return im

    def save(self, name):
        im = self.image()
        im.save(os.path.join(OUT, name + ".png"), optimize=True, bits=8 if len(self.pal) > 16 else 4)
        big = im.convert("RGB").resize((PW * 3, PH * 3), Image.NEAREST)
        big.resize((192, 108), Image.BOX).save(os.path.join(OUT, name + "-s.webp"), "WEBP", quality=88, method=6)
        used = len(np.unique(self.a))
        n = lonely(self.a) & ~self.loose
        print(f"  {name}: {used} colours, {int(n.sum())} lone pixels")


def lonely(a):
    """Pixels with no other pixel of their colour within two steps: specks, as opposed to dither."""
    p = np.pad(a, 2, "edge")
    s = np.ones(a.shape, bool)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            if dx or dy:
                s &= p[2 + dy:PH + 2 + dy, 2 + dx:PW + 2 + dx] != a
    return s


def poly(pts):
    im = Image.new("L", (PW, PH))
    ImageDraw.Draw(im).polygon([(int(round(x)), int(round(y))) for x, y in pts], fill=1, outline=1)
    return np.asarray(im) > 0


def line(x0, y0, x1, y1, w=1):
    im = Image.new("L", (PW, PH))
    ImageDraw.Draw(im).line([(int(x0), int(y0)), (int(x1), int(y1))], fill=1, width=w)
    return np.asarray(im) > 0


def disc(cx, cy, r, ry=None):
    ry = ry or r
    return ((XX - cx) / r) ** 2 + ((YY - cy) / ry) ** 2 <= 1


def shift(m, dx, dy):
    o = np.zeros_like(m)
    h, w = m.shape
    o[max(dy, 0):h + min(dy, 0), max(dx, 0):w + min(dx, 0)] = \
        m[max(-dy, 0):h + min(-dy, 0), max(-dx, 0):w + min(-dx, 0)]
    return o


def slide(m, dx, dy):
    """Like shift, but what lies past the picture's edge is taken to go on unchanged."""
    p = np.pad(m, 40, "edge")
    return shift(p, dx, dy)[40:-40, 40:-40]


def tidy(a, rounds=1, keep=2):
    """Removes specks: a pixel with too few like neighbours takes its most common neighbour."""
    for _ in range(rounds):
        p = np.pad(a, 1, "edge")
        n = np.stack([p[1 + dy:p.shape[0] - 1 + dy, 1 + dx:p.shape[1] - 1 + dx]
                      for dy in (-1, 0, 1) for dx in (-1, 0, 1) if dx or dy])
        same = (n == a).sum(0)
        cnt = np.stack([(n == n[i]).sum(0) for i in range(8)])
        best = np.take_along_axis(n, cnt.argmax(0)[None], 0)[0]
        a = np.where(same < keep, best, a)
    return a


def lobes(q, x0, x1, base, hgt, n, fine=1.0):
    """Outline of a heaped cloud: big rounds along a rising and falling top, small ones budding off them."""
    out = []
    for i in range(n):
        t = (i + .5 + q.uniform(-.25, .25)) / n
        env = max(.12, math.sin(math.pi * t) ** .8 * q.uniform(.6, 1.05))
        r = hgt * (.20 + .24 * env) * q.uniform(.85, 1.2)
        x, y = x0 + (x1 - x0) * t, base - hgt * env + r
        out.append((x, y, r))
        for _ in range(int(6 * fine)):
            a = q.uniform(math.pi * 1.02, math.pi * 1.98)
            k = r * q.uniform(.24, .46)
            out.append((x + math.cos(a) * r * .86, y + math.sin(a) * r * .86, k))
        yy = y + r * .8
        while yy < base:  # fill down to the base
            out.append((x + q.uniform(-.3, .3) * r, yy, r * 1.15))
            yy += r * .8
    return out


def blobs(ls, dx=0, dy=0, k=1.0, grow=0):
    m = np.zeros((PH, PW), bool)
    for x, y, r in ls:
        r = r * k + grow
        x, y = x + dx, y + dy
        a, b, c, d = int(max(0, x - r - 1)), int(min(PW, x + r + 2)), int(max(0, y - r - 1)), int(min(PH, y + r + 2))
        if a < b and c < d:
            m[c:d, a:b] |= (XX[c:d, a:b] - x) ** 2 + (YY[c:d, a:b] - y) ** 2 <= r * r + r * .6
    return m


def cumulus(px, x0, x1, base, hgt, cols, seed, light=-1, layers=3, n=5, flat=True, d=None):
    """cols: shadow, body, lit, brightest. Drawn back to front; each layer's lit rim follows its own outline."""
    q = np.random.default_rng(seed)
    for k in range(layers):
        f = k / max(layers - 1, 1)
        w = (x1 - x0) * (.62 + .38 * f)
        off = (x1 - x0 - w) * q.uniform(.2, .8)
        ls = lobes(q, x0 + off, x0 + off + w, base, hgt * (1 - .58 * f), n + int(2 * f))
        S = blobs(ls) & (YY <= base)
        e = d or max(2, hgt / 13)
        px.put(S, cols[1])
        px.put(S & slide(S, int(light * -e * 2.6), int(e * 3.2)), cols[0])
        px.put(S & ~slide(S, int(round(light * -e)), int(round(e * 1.15))), cols[2])
        if len(cols) > 3:
            h = max(1, e * .42)
            px.put(S & ~slide(S, int(round(light * -h)), int(round(h))), cols[3])
        # a few folds inside, so that the body isn't empty
        for x, y, r in ls:
            if r > hgt * .1 and q.random() < .34:
                D = blobs([(x - light * r * .3, y + r * .55, r * .72)]) & S
                px.put(D & ~slide(D, int(round(light * -max(1, e * .8))), int(round(e))), cols[1] if q.random() < .6 else cols[2])
                px.put(D & slide(D, int(round(light * -max(1, e * .8))), int(round(e))) & slide(S, 0, int(e * 2)), cols[0])
        if flat:  # flat, shaded underside
            u = np.clip((YY - (base - hgt * .20)) / (hgt * .20), 0, 1)
            px.swap(S & (u > .25 + B4 * .75), {cols[2]: cols[1], cols[1]: cols[0]} | ({cols[3]: cols[1]} if len(cols) > 3 else {}))


def glow(px, amount, table, mask=None):
    """Lays light over the picture: amount says how many steps brighter, with dithered steps between."""
    n = np.floor(np.clip(amount, 0, 9) + np.clip((B4 - .5) * .9 + .5, 0, .999)).astype(int)
    if mask is not None:
        n = np.where(mask, n, 0)
    for i in range(1, int(n.max()) + 1):
        px.swap(n >= i, table)


def pine(px, x, base, h, w, cols, lit=1, seed=0):
    """A conifer in tiers. cols: dark, mid, light, tip."""
    r = np.random.default_rng(seed)
    x, base, h = int(x), int(base), int(h)
    tiers = max(3, int(h / 8.5))
    top = base - h
    y = top
    px.rect(x, top - 2, 1, 4, cols[0])
    th = [1 + 1.1 * k / tiers for k in range(tiers)]
    s = h / sum(th)
    for k in range(tiers):
        n = max(3, int(round(th[k] * s)))
        a = w / 2 * (k / tiers) * .62
        b = w / 2 * ((k + 1) / tiers) * (1 + r.uniform(-.1, .14))
        bl, br = b * r.uniform(.86, 1.1), b * r.uniform(.86, 1.1)
        rows = n + max(1, n // 3)
        for j in range(rows):
            t = j / max(rows - 1, 1)
            if y + j > base:
                break
            hl = a + (bl - a) * t ** .85
            hr = a + (br - a) * t ** .85
            if j % 3 == 2:
                hl, hr = hl - 1, hr - 1
            if t > .86:  # drooping fingers
                for dx in range(-int(hl), int(hr) + 1):
                    if (dx * 7 + k * 3) % 5 < 3:
                        px.dot(x + dx, y + j, cols[0])
                continue
            for dx in range(-int(hl), int(hr) + 1):
                e = dx / max(hr if dx > 0 else hl, 1) * lit
                c = cols[0]
                if t > .3:
                    if e > -.25 + .5 * (1 - t) and (dx + j) % 5 != 0:
                        c = cols[1]
                    if e > .3 + .3 * (1 - t) and (dx * lit + 2 * j) % 6 < 4:
                        c = cols[2]
                    if len(cols) > 3 and e > .74 and t > .45 and j % 3 != 2:
                        c = cols[3]
                px.dot(x + dx, y + j, c)
        y += n
    px.rect(x - max(1, w // 26), base, max(2, w // 13), 4, cols[0])


def bigpine(px, x, base, h, w, cols, lit=1, seed=0, gap=8):
    """A large, near conifer drawn branch by branch, from the ground up so that upper boughs lie on top.
    cols: dark, mid, light, rim."""
    r = np.random.default_rng(seed)
    dark, mid, light, rim = cols
    x, base = int(x), int(base)
    px.rect(x - 2, base - h + 6, 4, h - 2, dark)
    y = base - h * .07
    while y > base - h + 5:
        t = (base - y) / h  # 0 at the foot
        full = w / 2 * (1 - t) ** .82
        for side in (r.permutation([-1, 1])):
            L = full * r.uniform(.72, 1.12) + 2
            drop = L * r.uniform(.22, .40)
            y0 = y + r.uniform(-2, 2)
            thick = 2.5 + L * .17
            on = side == lit
            n = int(L)
            tuft, ph, gap4 = 0, int(r.integers(0, 9)), int(r.integers(5, 9))
            for i in range(n + 1):
                u = i / max(n, 1)
                yy = y0 + drop * u ** .8 - 2.2 * max(0, u - .7) * 3
                if i % 4 == 0:
                    tuft = r.integers(-1, 3)
                hh = max(1, int(thick * (1 - u) ** .55 + 1 + tuft * (.3 + .7 * (1 - u)) - (i % 4 == 3)))
                X, Y = x + int(side) * i, int(yy)
                px.rect(X, Y, 1, hh + 1, dark)
                if u > .22 and (i + ph) % gap4 > 1:
                    k = max(1, hh // 2)
                    px.rect(X, Y, 1, k, mid)
                    if on and u > .42 and (i + ph) % 9 < 6:
                        px.rect(X, Y, 1, max(1, k // 2), light)
                    if on and u > .66 and (i + ph) % 9 < 5:
                        px.dot(X, Y, rim)
        y -= gap * (.45 + .75 * (1 - t))
    for i in range(9):
        px.rect(x - (i > 5), base - h - 2 + i, 1 + (i > 5) * 2, 1, dark)
    if h > 40:
        for i in range(3, 9):
            px.dot(x + lit * (1 + (i > 6)), base - h + i, light)


def reflect(px, shore, y1, table, wave, seed, squash=1.0, choppy=False):
    """Mirrors what stands above the shore into the water, row by row, pushed about by ripples."""
    q = np.random.default_rng(seed)
    lut = np.arange(256, dtype=np.uint8)
    for a, b in table.items():
        lut[px.ix[a]] = px.ix[b]
    src = px.a.copy()
    k = 0
    for y in range(shore, y1):
        d = y - shore
        t = d / (y1 - shore)
        k = .55 * k + q.normal(0, 1)
        off = int(round(wave * (.1 + 1.1 * t) * (math.sin(y * .83 + math.sin(y * .31) * 2) * .7 + k * .5)))
        if choppy:  # each row goes its own way
            off = int(round(q.normal(0, .6) + (1 if d % 2 else -1) * wave * t * q.uniform(.1, .7)))
        r = src[max(0, shore - 1 - int(d * squash))]
        px.a[y] = lut[np.roll(np.pad(r, 40, "edge"), off)[40:-40]]


def stars(px, n, cols, mask, big=0, ys=(0, 200)):
    placed = []
    for i in range(n * 6):
        if len(placed) >= n:
            break
        x = int(px.rng.integers(2, PW - 2))
        y = int(ys[0] + (ys[1] - ys[0]) * px.rng.random() ** 1.5)
        if not mask[y, x] or any(abs(x - a) + abs(y - b) < 7 for a, b in placed):
            continue
        placed.append((x, y))
        k = len(placed)
        px.dot(x, y, cols[0] if k % 3 else cols[1], True)
        if k <= big:
            px.dot(x, y, cols[2], True)
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                px.dot(x + dx, y + dy, cols[1] if k % 2 else cols[0], True)
            if k <= big // 3:
                for dx, dy in ((2, 0), (-2, 0), (0, 2), (0, -2)):
                    px.dot(x + dx, y + dy, cols[0], True)


# ================================================================ the pictures

def black():
    """The edge of a dark planet with one point of gold light on it."""
    x, y = grid()
    h = size()[1]
    cx, cy, R = .889, 2.86, 2.02
    d = np.hypot(x - cx, y - cy) - R  # above the rim is positive
    ang = np.arctan2(x - cx, cy - y)
    a0 = .118
    da = np.abs(ang - a0)
    lit = np.exp(-(da / .30) ** 1.4)
    hot = np.exp(-(da / .035) ** 1.1)
    px = 1 / h
    line_ = np.exp(-(d / (px * 1.1)) ** 2)
    base = rgb("#060608")
    img = np.broadcast_to(base, x.shape + (3,)).copy()
    img[d < 0] = rgb("#030304")
    halo = np.where(d > 0, np.exp(-np.maximum(d, 0) / .030), 0) * lit * .10
    halo += np.where(d > 0, np.exp(-np.maximum(d, 0) / .11), 0) * lit * .035
    img += halo[..., None] * rgb("#8fa2c8")
    img += (line_ * (lit * .52 + hot * .5))[..., None] * mix(rgb("#aab6d0"), rgb("#f2c14e"), np.clip(hot * 1.6 + lit * .15, 0, 1)[..., None])
    # the light itself: a small four pointed star sitting on the rim
    sx, sy = cx + R * np.sin(a0), cy - R * np.cos(a0)
    ax, ay = np.abs(x - sx), np.abs(y - sy)
    star = np.clip(1.4 - (np.sqrt(ax / .020) + np.sqrt(ay / .032)) * 1.4, 0, 1) ** .6
    img = img + (rgb("#ffe9b8") - img) * star[..., None]
    img += (np.exp(-np.hypot(ax, ay) / .012) * .35)[..., None] * rgb("#f2c14e")
    # a few faint stars, placed by hand
    for u, v, b in ((.13, .17, .3), (.232, .39, .17), (.305, .12, .15), (.085, .60, .2), (.37, .64, .13),
                    (.71, .13, .2), (.79, .335, .3), (.905, .21, .16), (.86, .57, .2), (.945, .43, .13),
                    (.20, .73, .16), (.64, .07, .13), (.44, .06, .12), (.955, .70, .14)):
        r = np.hypot(x - u * 16 / 9, y - v)
        img += (np.clip(1.9 - r * h / 1.6, 0, 1) * b * 1.25)[..., None] * rgb("#cdd6ea")
    save_big("black", img, lossless=True, lift=2.2)


def city():
    """A canal through an old town on a wet night: lit windows, a tram on the bridge, everything doubled in the water."""
    p = Pixels(51,
               k0="#0b0f21", k1="#101a32", k2="#172845", k3="#1f3a58", k4="#2c5069", k5="#41697a", k6="#66898c",
               a0="#0d1022", a1="#171a33", a2="#232748", a3="#343a60", a4="#4d5679",
               b0="#1c1229", b1="#321c38", b2="#4e2a45", b3="#73404f", b4="#9c5f5a",
               c0="#0f1e28", c1="#17313a", c2="#24494c", c3="#3a6a62",
               w0="#8c4a3a", w1="#d9803f", w2="#f8b550", w3="#ffe08a", w4="#fff6cf",
               p0="#6d2a5e", p1="#c8407c", p2="#ff7ea0", q0="#1f6f86", q1="#3fc1bf", q2="#b2f5e2")
    q = np.random.default_rng(5)
    sh = 301
    # low cloud lit from the streets
    n = Noise(3)
    f = np.clip(YY / 275, 0, 1) ** 1.2 * .88 + n.fbm(XX / 95 + 3, YY / 26, 3) * .19
    p.ramp(f, ["k0", "k1", "k2", "k3", "k4", "k5"], YY < sh, .24)

    def windows(x, y, w, h, dx, dy, cols, prob, ww=2, hh=3, dark=None):
        for yy in range(y, y + h, dy):
            for xx in range(x, x + w - ww + 1, dx):
                if q.random() < prob:
                    p.rect(xx, yy, ww, hh, cols[int(q.integers(0, len(cols)))])
                elif dark:
                    p.rect(xx, yy, ww, hh, dark)

    # ---- far towers, three depths, each a little darker and plainer than life
    for row, (body, edge, lo, hi, lit, pr, win) in enumerate((
            ("k3", "k4", 104, 180, ("k5",), .16, None),
            ("k2", "k3", 146, 216, ("w0", "k5", "w0"), .16, "k1"),
            ("k1", "k2", 206, 254, ("w1", "w0", "w2"), .24, "k0"))):
        x = 150 - row * 6
        while x < 490:
            w = int(q.integers(20, 40))
            top = int(q.integers(lo, hi))
            mid = abs(x + w / 2 - 320) / 170
            top = int(top + (14 if mid < .55 else -8 * row))
            p.rect(x, top, w, sh - top, body)
            p.rect(x, top, 1, sh - top, edge)
            kind = int(q.integers(0, 5))
            if kind == 0:
                p.rect(x + 4, top - 7, w - 8, 7, body)
                p.rect(x + 4, top - 7, 1, 7, edge)
                p.rect(x + w // 2, top - 22, 1, 15, body)
                p.dot(x + w // 2, top - 23, "p1")
            elif kind == 1:
                for k in range(5):
                    p.rect(x + 2 + k * 2, top - k * 2, max(1, w - 4 - k * 4), 2, body)
            elif kind == 2:
                p.rect(x + 5, top - 5, 6, 5, body)
                p.rect(x + w - 9, top - 3, 5, 3, body)
            elif kind == 3:
                p.put(poly([(x, top), (x + w - 1, top - 12), (x + w - 1, top)]), body)
            windows(x + 4, top + 6, w - 7, sh - top - 14, 5 + (row == 0), 7 + row, lit, pr, 2, 3, win)
            x += w + int(q.integers(-3, 9))
    glow(p, smooth(200, 292, YY) * .95, {"k0": "k1", "k1": "k2", "k2": "k3", "k3": "k4"}, (YY < sh) & (XX > 150) & (XX < 490))

    # ---- near houses along both quays
    def lamp_in(x, y, w, h, wall):
        """One lit or unlit window with its frame, sill and whatever stands behind the glass."""
        kind = q.random()
        fr = wall[0]
        p.rect(x - 1, y - 1, w + 2, h + 2, fr)
        p.rect(x - 1, y + h + 1, w + 2, 1, wall[3])
        if kind < .46:  # dark, with a streak of sky
            p.rect(x, y, w, h, "k0")
            p.rect(x, y, w, 1, "k1")
            for i in range(min(w, h) - 1):
                if i < 3:
                    p.dot(x + w - 1 - i, y + 1 + i, "k3")
        elif kind < .90:
            warm = ("w3", "w2", "w1") if kind < .78 else ("w2", "w1", "w0")
            p.rect(x, y, w, h, warm[1])
            p.rect(x, y, w, max(1, h // 3), warm[0])
            if h > 6:
                p.rect(x, y + h - 2, w, 2, warm[2])
            v = q.random()
            if v < .28:  # curtains
                p.rect(x, y, 1, h, warm[2])
                p.rect(x + w - 1, y, 1, h, warm[2])
            elif v < .42:  # plant
                p.rect(x + w // 2 - 1, y + h - 4, 3, 2, "c1")
                p.rect(x + w // 2, y + h - 2, 1, 2, "b1")
            elif v < .56:  # blind
                p.rect(x, y, w, h // 2, warm[2])
        else:  # a screen
            p.rect(x, y, w, h, "q0")
            p.rect(x, y + h // 2, w, h - h // 2, "k3")
            p.rect(x + 1, y + 1, w - 2, 2, "q1")
        p.rect(x + w // 2, y, 1, h, fr) if w > 5 else None
        if h > 8:
            p.rect(x, y + h // 2 - 1, w, 1, fr)

    def house(x, w, top, wall, floors, cols, roof, side):
        """wall: line, shade, body, light. side: -1 lit from the right (left quay), 1 the other way."""
        p.rect(x, top, w, sh - 6 - top, wall[2])
        # shaded outer third, lit inner edge
        a = w // 3
        sx = x if side < 0 else x + w - a
        m = np.zeros((PH, PW), bool)
        m[top:sh - 6, max(0, sx):max(0, sx + a)] = True
        m &= (XX - sx if side < 0 else sx + a - 1 - XX) + 0 < a - 3 + ((XX + YY) % 2) * 3
        p.put(m & (XX >= x) & (XX < x + w), wall[1])
        ex = x + w - 1 if side < 0 else x
        p.rect(ex, top, 1, sh - 6 - top, wall[3])
        p.rect(x if side < 0 else x + w - 1, top, 1, sh - 6 - top, wall[0])
        # some brick courses
        for _ in range(w * (sh - top) // 210):
            bx, by = int(q.integers(x + 2, x + w - 5)), int(q.integers(top + 4, sh - 30))
            p.rect(bx, by, 3, 1, wall[1] if q.random() < .6 else wall[3])
        ground = sh - 34
        fh = (ground - top - 7) / floors
        ww, wh = 6 if w / cols > 13 else 5, int(min(11, fh * .58))
        gap = (w - 8) / cols
        for f in range(floors):
            y = int(top + 8 + f * fh)
            for c in range(cols):
                lamp_in(int(x + 4 + gap * c + (gap - ww) / 2), y, ww, wh, wall)
            if f and q.random() < .4:
                p.rect(x, y - int(fh * .28), w, 1, wall[1])
        # cornice and roof
        p.rect(x - 2, top - 3, w + 4, 3, wall[1])
        p.rect(x - 2, top - 3, w + 4, 1, wall[3])
        p.rect(x - 1, top, w + 2, 1, wall[0])
        if roof == "gable":
            h = w // 2 + 2
            for i in range(h):
                k = int((h - i) * (w / 2 + 1) / h)
                if i % 5 == 0:
                    k += 2
                p.rect(x + w // 2 - k, top - 3 - i, 2 * k, 1, wall[1] if i % 5 else wall[3])
            p.rect(x + w // 2 - 3, top - h // 2 - 3, 6, 7, wall[0])
            p.rect(x + w // 2 - 2, top - h // 2 - 2, 4, 5, "w2")
        elif roof == "slate":
            for i in range(15):
                p.rect(x - 1 + i // 2, top - 4 - i, w + 2 - 2 * (i // 2), 1, "a1" if i % 4 else "a2")
            p.rect(x + 7, top - 18, w - 14, 1, "a3")
            for c in range(max(1, cols - 1)):
                dx = int(x + (c + 1) * w / cols - 5)
                p.rect(dx - 1, top - 14, 11, 11, "a2")
                p.rect(dx - 2, top - 15, 13, 2, "a3")
                p.rect(dx + 1, top - 11, 7, 7, "a0")
                p.rect(dx + 2, top - 10, 5, 5, ("w2", "k1", "w3")[(c + x) % 3])
                p.rect(dx + 4, top - 10, 1, 5, "a0")
        else:  # flat, with the usual clutter
            p.rect(x + 4, top - 11, 11, 8, "a1")
            p.rect(x + 4, top - 11, 11, 1, "a3")
            p.rect(x + 14 if side < 0 else x + 4, top - 11, 1, 8, "a3")
            tx = x + w - 21
            p.rect(tx, top - 21, 13, 13, "b1")
            for k in (2, 6, 9):
                p.rect(tx + k, top - 21, 1, 13, "b2")
            p.rect(tx, top - 14, 13, 1, "b0")
            for k in range(4):
                p.rect(tx - 1 + k * 2, top - 22 - k, 15 - 4 * k, 1, "b2" if k else "b3")
            for k in (0, 12):
                p.rect(tx + k, top - 8, 1, 5, "a2")
        # chimney or aerial
        if roof != "flat":
            cx = x + (6 if side < 0 else w - 12)
            p.rect(cx, top - 24, 7, 15, "b1")
            p.rect(cx + (6 if side < 0 else 0), top - 24, 1, 15, "b3")
            p.rect(cx - 1, top - 25, 9, 2, "b2")
        else:
            cx = x + 9
            p.rect(cx, top - 30, 1, 20, "a3")
            for k, l in ((28, 7), (25, 5), (22, 7)):
                p.rect(cx - l // 2, top - k, l, 1, "a3")

    def shop(x, w, awn, glass, side):
        g = sh - 34
        p.rect(x, g, w, 28, "a0")
        p.rect(x + 3, g + 9, w - 16, 14, glass[0])
        p.rect(x + 3, g + 9, w - 16, 5, glass[1])
        p.rect(x + 3, g + 20, w - 16, 3, glass[2])
        for k in range(x + 3, x + w - 14, 9):
            p.rect(k, g + 9, 1, 14, "a0")
        for k in range(x + 5, x + w - 18, 5):  # goods in the window
            hh = int(q.integers(2, 6))
            p.rect(k, g + 20 - hh, 2, hh, ("b1", "b2", "c1", "w0")[int(q.integers(0, 4))])
        p.rect(x + w - 11, g + 9, 8, 19, "b1")
        p.rect(x + w - 10, g + 11, 6, 9, glass[0])
        p.rect(x, g + 23, w - 13, 5, "a1")
        for i in range(7):  # striped awning
            for xx in range(x - 1 - i // 3, x + w - 12 + i // 3):
                p.dot(xx, g + 2 + i, awn[(xx // 4) % 2] if i < 5 or (xx // 2) % 2 else "a0")
        p.rect(x, g, w, 2, "a2")

    brick = ("b0", "b1", "b2", "b3")
    slate = ("a0", "a1", "a2", "a3")
    green = ("c0", "c1", "c2", "c3")
    L = ((-14, 62, 74, brick, 8, 4, "slate"), (48, 52, 116, slate, 6, 3, "gable"), (100, 50, 88, green, 7, 3, "flat"), (150, 40, 152, brick, 4, 3, "slate"))
    R = ((592, 66, 64, slate, 8, 4, "slate"), (536, 56, 104, brick, 7, 3, "flat"), (490, 46, 144, green, 5, 3, "gable"), (452, 38, 170, slate, 4, 2, "slate"))
    for x, w, t, wall, fl, c, rf in L[::-1]:
        house(x, w, t, wall, fl, c, rf, -1)
    for x, w, t, wall, fl, c, rf in R[::-1]:
        house(x, w, t, wall, fl, c, rf, 1)
    red, teal, gold = ("p1", "w4"), ("q0", "q2"), ("w1", "b1")
    warm, pink, cool = ("w2", "w3", "w1"), ("w3", "w4", "w2"), ("q1", "q2", "q0")
    for x, w, a, g in ((0, 47, red, warm), (49, 50, teal, pink), (101, 48, gold, warm), (151, 38, red, warm)):
        shop(x, w, a, g, -1)
    for x, w, a, g in ((594, 46, gold, pink), (537, 54, red, warm), (491, 44, teal, cool), (453, 36, gold, warm)):
        shop(x, w, a, g, 1)

    # hanging neon: made-up signs, no letters
    def neon(x, y, h, cols, marks):
        p.rect(x - 1, y - 1, 11, h + 2, "a0")
        p.rect(x, y, 9, h, "b0")
        p.rect(x, y, 9, 1, cols[0]), p.rect(x, y + h - 1, 9, 1, cols[0])
        p.rect(x, y, 1, h, cols[0]), p.rect(x + 8, y, 1, h, cols[0])
        for i, m in enumerate(marks):
            p.sprite(x + 2, y + 3 + i * 8, m, {"#": cols[1], "+": cols[2]})
        p.rect(x - 4, y + 3, 3, 1, "a3"), p.rect(x - 4, y + h - 4, 3, 1, "a3")
    star = ("..#..", "..#..", "##+##", ".#+#.", "#...#")
    cup = ("#..#.", "#++##", "#++##", ".##..", "####.")
    moon = (".##..", "##...", "#+...", "##...", ".##..")
    note = ("..###", "..#.#", "..#..", "###..", "##...")
    fish = (".....", "##..#", "#+###", "##..#", ".....")
    neon(140, 184, 36, ("p1", "p2", "w4"), (moon, star, cup, note))
    neon(485, 196, 28, ("q0", "q1", "q2"), (fish, star, cup))
    neon(90, 160, 28, ("w1", "w2", "w4"), (cup, note, star))

    # ---- quay walls
    for x0, x1 in ((0, 196), (446, 640)):
        p.rect(x0, sh - 6, x1 - x0, 2, "a3")
        p.rect(x0, sh - 4, x1 - x0, 12, "a1")
        for r in range(3):
            for x in range(x0 + (r % 2) * 6, x1, 12):
                p.rect(x, sh - 4 + r * 4, 1, 3, "a0")
            p.rect(x0, sh - 1 + r * 4, x1 - x0, 1, "a0")
    # ---- bridge with three arches
    deck = sh - 25
    m = (XX >= 188) & (XX < 454) & (YY >= deck - (8 * (1 - ((XX - 321) / 133.0) ** 2)).astype(int)) & (YY < sh + 6)
    for cx, rx, ry in ((239, 30, 19), (321, 36, 25), (403, 30, 19)):
        m &= ~(((XX - cx) / rx) ** 2 + ((YY - sh - 6) / (ry + 6)) ** 2 <= 1)
    p.put(m, "a2")
    top = m & ~shift(m, 0, 1)
    p.put(m & ~shift(m, 0, -2) & (YY < sh + 4), "a0")
    for r in range(8):
        for x in range(188 + (r % 2) * 5, 454, 10):
            mm = np.zeros((PH, PW), bool)
            mm[deck + r * 4 + 2:deck + r * 4 + 5, x] = True
            mm[deck + r * 4 + 5, x:x + 7] = True
            p.put(mm & m, "a1")
    p.put(top, "a4")
    p.put(shift(top, 0, 1) & m, "a3")
    arc = lambda x: deck - int(8 * (1 - ((x - 321) / 133.0) ** 2))
    # ---- tram, windows lit
    tx, ty = 268, deck - 31
    for car, (cx, cw) in enumerate(((tx, 52), (tx + 54, 52))):
        p.rect(cx, ty, cw, 23, "b1")
        p.rect(cx + 1, ty + 1, cw - 2, 3, "w4")
        p.rect(cx, ty, cw, 1, "a4")
        p.rect(cx + 1, ty + 4, cw - 2, 10, "b0")
        for k in range(cx + 3, cx + cw - 6, 8):
            p.rect(k, ty + 5, 7, 8, "w2")
            p.rect(k, ty + 5, 7, 3, "w3")
        p.rect(cx, ty + 14, cw, 6, "p1")
        p.rect(cx, ty + 14, cw, 1, "p2")
        p.rect(cx, ty + 18, cw, 2, "p0")
        p.rect(cx + 4, ty + 20, cw - 8, 3, "a0")
        for k in (9, 15, cw - 16, cw - 10):
            p.rect(cx + k - 1, ty + 20, 4, 3, "a3")
            p.rect(cx + k, ty + 21, 2, 2, "a0")
        for k in (cx + 13, cx + 30, cx + 39):  # people going home
            p.rect(k, ty + 9, 3, 4, "b1")
            p.rect(k, ty + 7, 3, 2, "b2")
    p.rect(tx + 52, ty + 5, 2, 14, "a0")
    p.rect(tx - 1, ty + 15, 2, 2, "w4"), p.rect(tx + 105, ty + 15, 2, 2, "p2")
    p.line(tx + 30, ty - 1, tx + 36, ty - 7, "a4"), p.line(tx + 36, ty - 7, tx + 30, ty - 12, "a4")
    for x in range(190, 452):  # wire
        p.dot(x, ty - 13 + int(2 * math.sin((x - 190) / 262 * math.pi * 3) ** 2), "a3")
    # parapet, over the wheels
    for x in range(192, 450):
        y = arc(x)
        p.dot(x, y - 5, "a4")
        if x % 5 == 0:
            p.rect(x, y - 4, 1, 4, "a3")
    lamps = [(204, arc(204)), (254, arc(254)), (388, arc(388)), (438, arc(438)), (36, sh - 6), (118, sh - 6), (178, sh - 6), (464, sh - 6), (524, sh - 6), (606, sh - 6)]
    for x, y in lamps:
        p.rect(x, y - 33, 1, 33, "a0")
        p.rect(x + 1, y - 33, 1, 33, "a3")
        p.rect(x - 1, y - 3, 4, 3, "a1")
        p.rect(x - 2, y - 41, 6, 7, "a0")
        p.rect(x - 1, y - 40, 4, 5, "w4")
        p.rect(x - 1, y - 36, 4, 1, "w3")
        p.rect(x - 1, y - 43, 4, 2, "a1")
        p.rect(x - 2, y - 34, 6, 1, "a2")

    # a couple under one umbrella and somebody with a dog
    def walker(x, y, coat, umb):
        p.rect(x, y - 12, 4, 8, coat)
        p.rect(x, y - 4, 1, 4, "a0"), p.rect(x + 3, y - 4, 1, 4, "a0")
        p.rect(x + 1, y - 15, 2, 3, "b4")
        for i, (a, w) in enumerate(((3, 3), (1, 7), (0, 9), (-1, 11))):
            p.rect(x - 3 + a - 1, y - 22 + i, w, 1, umb[1] if i < 2 else umb[0])
        p.rect(x + 2, y - 18, 1, 6, "a0")
    for x, c, u in ((72, "b1", ("p1", "p2")), (560, "c1", ("q0", "q1")), (566, "a1", ("q0", "q1")), (160, "a1", ("w1", "w2")), (220, "b1", ("a1", "a3"))):
        walker(x, sh - 6 if not 188 < x < 454 else arc(x), c, u)

    # light pooled round the lamps
    br = {"k0": "k1", "k1": "k2", "k2": "k3", "k3": "k4", "k4": "k5", "k5": "k6", "a0": "a1", "a1": "a2", "a2": "a3", "a3": "a4",
          "b0": "b1", "b1": "b2", "b2": "b3", "b3": "b4", "c0": "c1", "c1": "c2", "c2": "c3", "a4": "b4", "c3": "k6"}
    g = np.zeros((PH, PW))
    for x, y in lamps:
        g = np.maximum(g, np.exp(-(np.hypot(XX - x, (YY - y + 38) * .85) / 19) ** 1.5) * 2.0)
    for x, y, r in ((144, 202, 20), (489, 210, 18), (94, 174, 15)):
        g = np.maximum(g, np.exp(-(np.hypot(XX - x, YY - y) / r) ** 2) * 1.0)
    glow(p, g, br, YY < sh + 6)

    # ---- water
    dn = {"k6": "k4", "k5": "k3", "k4": "k3", "k3": "k2", "k2": "k1", "k1": "k0", "a4": "a2", "a3": "a1", "a2": "a1", "a1": "k0", "a0": "k0",
          "b4": "b2", "b3": "b1", "b2": "b1", "b1": "b0", "c3": "c1", "c2": "c1", "c1": "c0", "w4": "w3", "w3": "w2", "w2": "w1", "w1": "w0",
          "w0": "b2", "p2": "p1", "p1": "p0", "p0": "b1", "q2": "q1", "q1": "q0", "q0": "c1"}
    reflect(p, sh + 6, PH, dn, 4.2, 8, 1.7, True)
    # light runs down in long broken strokes under every lamp and sign
    for x, y in lamps + [(144, 0), (489, 0), (94, 0)]:
        col = {144: ("p2", "p1", "p0"), 489: ("q2", "q1", "q0")}.get(x, ("w3", "w2", "w1"))
        ln = 44 if y else 36
        yy = sh + 9
        while yy < sh + 9 + ln:
            t = (yy - sh - 9) / ln
            w = int(q.integers(3, 8) + 5 * t)
            o = int(round(q.normal(0, 1 + 2.2 * t)))
            if q.random() > t * .75:
                p.rect(x - w // 2 + o, yy, w, 1, col[min(2, int(t * 2.2 + q.random() * .8))])
            yy += 1 + int(q.random() < .25 + t * .6)
    # ripples: thin dark and light dashes, wider toward us
    up = {"k0": "k1", "k1": "k2", "k2": "k3", "k3": "k4", "a1": "a2", "b0": "b1", "b1": "b2", "c0": "c1", "c1": "c2"}
    y = sh + 9
    while y < PH:
        t = (y - sh) / (PH - sh)
        x = q.uniform(-30, 20)
        while x < PW:
            w = q.uniform(6, 18) * (.6 + 2 * t)
            m = np.zeros((PH, PW), bool)
            m[y, max(0, int(x)):max(0, int(x + w))] = True
            p.swap(m, dn if q.random() < .55 else up)
            x += w + q.uniform(5, 40) * (.7 + t)
        y += 2 + int(3.2 * t)
    # moored boats
    for bx, by, f, c in ((206, sh + 22, False, ("c3", "c2", "c1")), (398, sh + 28, True, ("p1", "p0", "b1"))):
        p.sprite(bx, by, (
            "hh......................................hh",
            "hmmhhhh.............................hhhhmd",
            ".mmmmmmhhhhhhhhhhhhhhhhhhhhhhhhhhhhhmmmmd.",
            ".dmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmdd..",
            "..dddmmmmmmmmmmmmmmmmmmmmmmmmmmmmmdddd....",
            "....dddddddddddddddddddddddddddddddd......"), {"h": c[0], "m": c[1], "d": c[2]}, f)
        p.rect(bx + 11, by - 7, 18, 9, "a1"), p.rect(bx + 10, by - 8, 20, 2, "a3")
        for k in (13, 19, 24):
            p.rect(bx + k, by - 5, 4, 4, "w2" if f else "w3")
        p.rect(bx + 5, by + 6, 32, 1, "k0"), p.rect(bx + 9, by + 8, 25, 1, "k0"), p.rect(bx + 13, by + 10, 8, 1, "w1")

    # ---- rain: slanting strokes that lighten what is behind them, and rings where they land
    lt = dict(br, w0="w1", p0="p1", q0="q1", k6="q2")
    for i in range(430):
        x, y = q.integers(0, PW + 40), q.integers(-10, PH - 8)
        near = i % 5 == 0
        n = int(q.integers(8, 13)) if near else int(q.integers(4, 7))
        if near and 200 < x < 440 and y < 270:
            continue
        m = np.zeros((PH, PW), bool)
        for j in range(n):
            xx, yy = int(x - j / 3), int(y + j)
            if 0 <= xx < PW and 0 <= yy < PH:
                m[yy, xx] = True
        p.loose |= m
        p.swap(m, lt)
        if near:
            p.swap(m, lt)
    for i in range(46):
        x, y = int(q.integers(6, PW - 12)), int(q.integers(sh + 14, PH - 3))
        w = 3 + int(5 * (y - sh) / (PH - sh))
        for xx, yy, l in ((x, y - 1, w), (x - 1, y, 1), (x + w, y, 1), (x, y + 1, w)):
            m = np.zeros((PH, PW), bool)
            m[min(yy, PH - 1), max(0, xx):xx + l] = True
            p.swap(m, lt), p.swap(m, lt)
    p.save("city")


def lake():
    """A still mountain lake after sunset: warm sky to the left, first stars above, a lit cabin and a pier."""
    p = Pixels(31,
               k0="#17123a", k1="#241a52", k2="#38246a", k3="#55307c", k4="#7d3f88", k5="#ad5488", k6="#d97481",
               k7="#f39c7c", k8="#ffcb8e", k9="#ffeab8",
               m0="#1a1539", m1="#2a1f50", m2="#3f2c67", m3="#5c3c7c", m4="#8a5089", m5="#c97a86",
               s0="#6460a8", s1="#9a8bcb", s2="#eeb0a8", s3="#ffe2c6",
               t0="#0c0f22", t1="#152036", t2="#21364a", t3="#3d5560", t4="#8a6470", t5="#d98c70",
               b0="#241725", b1="#46273a", b2="#6e3f45", b3="#a5654f", b4="#dd9a68",
               l0="#ff9a3c", l1="#ffd15e", l2="#fff3b8")
    sh = 236  # where the water starts
    # sky: the glow sits low on the left
    f = np.clip(YY / 226, 0, 1) ** 1.35 * .60
    g = np.exp(-(((XX - 92) / 210) ** 2 + ((YY - 226) / 92) ** 2))
    p.ramp(f + g * .47, ["k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7", "k8", "k9"], YY < sh, .30)
    stars(p, 150, ("k4", "s1", "s3"), (f + g * .5 < .33), big=10, ys=(3, 150))

    # long evening clouds, lit from below left
    q = np.random.default_rng(6)

    def streak(x, y, w, h, body, under):
        ls = []
        n = max(4, w // 5)
        for i in range(n):
            t = (i + .5) / n
            ls.append((x + w * t, y - q.uniform(0, h * .5), max(1.2, h * math.sin(math.pi * t) * q.uniform(.6, 1.0))))
        m = np.zeros((PH, PW), bool)
        for a, b, r in ls:
            m |= (np.abs(XX - a) < r * 3.6) & (((XX - a) / 3.6) ** 2 + (YY - b) ** 2 <= r * r) & (YY <= y + 1)
        p.put(m, body)
        p.put(m & ~shift(m, 0, -1), under)
        return m
    for x, y, w, h, b, u in ((-30, 118, 190, 7, "k4", "k6"), (30, 133, 150, 5, "k5", "k7"), (150, 100, 130, 4, "k3", "k5"),
                             (-20, 152, 120, 5, "k6", "k8"), (90, 164, 110, 3, "k6", "k8"), (420, 60, 170, 4, "k2", "k4"),
                             (500, 72, 160, 5, "k2", "k4"), (0, 84, 110, 3, "k3", "k5"), (330, 44, 90, 2, "k2", "k3")):
        streak(x, y, w, h, b, u)

    # ---- mountains: a real height field, shaded, then reduced to a few flat tones
    n1, n2 = Noise(4), Noise(9)

    def tri(v):
        return np.abs(v - np.floor(v) - .5) * 2

    def ground(X, Z):
        top = 0
        for i, (x, z, a, r) in enumerate(PEAKS):
            ax, az = X - x, (Z - z) * .9
            d = np.hypot(ax, az)
            u = np.clip(1 - d / r, 0, 1)
            w = n1(X / 5 + i, Z / 5) * .5 + n2(X / 2.2, Z / 2.2 + i) * .16
            th = np.arctan2(ax, az) / (2 * np.pi)
            # spurs run down from the summit and split on the way
            sp = tri(th * 6 + w + i * .37) * .58 + tri(th * 13 + w * 1.7 + i) * .42 * np.clip(d / 3.5, 0, 1)
            e = a * (u ** 1.22) * (.72 + .36 * mix(1, sp, np.clip(d / 1.6, 0, 1))) + (tri(d * .33 + w * 1.4) - .5) * .7 * np.clip(d / 2, 0, 1) * np.clip(u * 4, 0, 1)
            top = np.maximum(top, e)
        return top - .4

    PEAKS = ((13.5, 60, 17.2, 17), (24.5, 63, 13.2, 14), (3, 66, 10.5, 13), (34, 60, 11.5, 14), (-10, 74, 7.5, 15),
             (-22, 80, 8.0, 14), (-36, 78, 12.0, 15), (42, 62, 15, 16))
    hor, foc = 236, 590
    G = Ground(ground, PW, PH, hor, foc, .4, 34, 95, 900, 1)
    ok = ~G.sky & (YY < sh)
    Z = np.where(ok, G.Z, 60)
    X = G.u[None] * Z
    e = .22
    h0 = ground(X, Z)
    dx = (ground(X + e, Z) - ground(X - e, Z)) / (2 * e)
    dz = (ground(X, Z + e) - ground(X, Z - e)) / (2 * e)
    L = np.array([-.80, .42, -.42])
    lam = (-dx * L[0] + L[1] - dz * L[2]) / np.sqrt(dx * dx + dz * dz + 1)
    lam -= np.clip((XX - 330) / 900, -.1, .3)
    tone = np.digitize(lam, (-.22, .10, .38, .66))
    snow = h0 + n2(X / 1.8, Z / 1.8) * 1.3 - np.clip(np.hypot(dx, dz) - 1.2, 0, 2) * 1.1 > 6.9
    idx = np.where(snow, 10 + np.digitize(lam, (.02, .34, .70)), tone)
    idx = tidy(np.where(ok, idx, 99), 3, 3)
    far = Z > 71
    for i in range(5):
        p.put(ok & (idx == i) & ~far, "m%d" % (i + 1 if i else 0) if i < 4 else "m5")
        p.put(ok & (idx == i) & far, ("k3", "k3", "k4", "k5", "k6")[i])
    for i in range(4):
        p.put(ok & (idx == 10 + i) & ~far, "s%d" % i)
        p.put(ok & (idx == 10 + i) & far, ("k4", "k5", "k6", "k7")[i])
    # evening mist pooled at the foot
    glow(p, smooth(200, 236, YY) * 1.1 * np.clip(1.0 - XX / 420, 0, 1),
         {"m0": "m1", "m1": "m2", "m2": "m3", "m3": "m4", "m4": "k5", "m5": "k7", "k3": "k4", "k4": "k5", "k5": "k6"}, ok)

    # wooded far shore: small conifers in two rows
    for row, (c, n, y0) in enumerate(((("m2", "m3", "m4", "k6"), 96, 232), (("t1", "t2", "t3", "t4"), 104, 236))):
        q = np.random.default_rng(40 + row)
        hill = lambda x: (7 if row else 12) * (.5 + .5 * math.sin(x * .013 + 1.3 + row * 2)) + (9 if x > 440 else 0) * min(1, (x - 440) / 80 if x > 440 else 0)
        xs = np.sort(q.uniform(-6, PW + 6, n))
        for x in xs:
            hh = q.uniform(11, 21) * (1.0 if row else .85) + (5 if x > 470 else 0)
            b = y0 - hill(x) * .6
            for y in range(int(b), sh):
                p.rect(x - 4, y, 9, 1, c[0])
            pine(p, x, b, hh, hh * .52, c, -1, int(x * 7 + 100))
    p.rect(0, sh - 2, PW, 2, "t0")

    # cabin on the far shore
    cx, cy = 508, 229
    p.rect(cx - 6, cy + 3, 44, 5, "t0")
    p.rect(cx, cy - 11, 30, 15, "b2")
    for k in range(5):
        p.rect(cx, cy - 11 + k * 3, 30, 1, "b1")
    p.rect(cx, cy - 11, 1, 15, "b4")
    p.put(poly([(cx - 4, cy - 11), (cx + 4, cy - 22), (cx + 27, cy - 22), (cx + 34, cy - 11)]), "b1")
    p.put(poly([(cx - 4, cy - 11), (cx + 4, cy - 22), (cx + 9, cy - 22), (cx + 2, cy - 11)]), "b3")
    p.rect(cx + 4, cy - 22, 24, 1, "b3")
    p.rect(cx - 4, cy - 11, 39, 1, "b0")
    p.rect(cx + 22, cy - 28, 4, 7, "b1")
    p.rect(cx + 22, cy - 28, 1, 7, "b3")
    for wx in (5, 20):
        p.rect(cx + wx - 1, cy - 8, 7, 7, "b0")
        p.rect(cx + wx, cy - 7, 5, 5, "l1")
        p.rect(cx + wx + 2, cy - 7, 1, 5, "b2")
    p.rect(cx + 13, cy - 7, 4, 11, "b0")
    p.rect(cx + 14, cy - 6, 2, 10, "l0")
    puff = [(24, -31, 1.3), (25, -35, 1.8), (23, -40, 2.2), (25, -45, 2.6), (29, -50, 2.8), (32, -55, 2.4), (33, -60, 1.6)]
    m = blobs([(cx + a, cy + b, c) for a, b, c in puff])
    p.swap(m, {"m0": "m2", "m1": "m3", "m2": "m3", "m3": "m4", "m4": "m5", "t0": "m2", "t1": "m2", "t2": "m3", "t3": "m3", "s0": "s1", "k1": "k2", "k2": "k3", "k3": "k4"})

    # ---- water
    down = {"k9": "k8", "k8": "k7", "k7": "k6", "k6": "k5", "k5": "k4", "k4": "k3", "k3": "k2", "k2": "k1", "k1": "k0",
            "m5": "m4", "m4": "m3", "m3": "m2", "m2": "m1", "m1": "m0", "s3": "m5", "s2": "k5", "s1": "s0", "s0": "m3",
            "t5": "t4", "t4": "t2", "t3": "t2", "t2": "t1", "t1": "t0", "b4": "b3", "b3": "b2", "b2": "b1", "l2": "l1"}
    reflect(p, sh, PH, down, 3.2, 3, .98)
    q = np.random.default_rng(12)
    up = {b: a for a, b in down.items() if a[0] in "km"}
    y = sh + 1
    while y < PH:
        t = (y - sh) / (PH - sh)
        x = q.uniform(-60, 40)
        while x < PW:
            w = q.uniform(8, 26) * (.5 + 2.1 * t)
            if q.random() < .62:
                m = np.zeros((PH, PW), bool)
                m[y, max(0, int(x)):max(0, int(x + w))] = True
                p.swap(m, up if q.random() < .62 else down)
            x += w + q.uniform(10, 70) * (.6 + t)
        y += 1 + int(1 + 4.5 * t)
    p.rect(0, sh, PW, 1, "k5")
    p.swap((YY == sh) & (XX > 330), {"k5": "m3"})

    # ---- pier and boat, lower right
    def plank(y0, y1, xa0, xb0, xa1, xb1):
        for y in range(y0, y1):
            t = (y - y0) / (y1 - y0)
            a, b = xa0 + (xa1 - xa0) * t, xb0 + (xb1 - xb0) * t
            p.rect(a, y, b - a, 1, "b2")
            p.rect(a, y, max(2, (b - a) * .10), 1, "b3")
    py0, py1 = 284, 360
    for (x, y, h) in ((452, 284, 16), (489, 284, 16), (447, 308, 22), (512, 308, 24)):
        p.rect(x, y - 6, 4, h + 6, "b0")
        p.rect(x, y - 6, 1, h + 6, "b3")
    plank(py0, py1, 452, 492, 430, 560)
    y, k = py0, 0
    while y < py1:
        t = (y - py0) / (py1 - py0)
        a, b = 452 - 22 * t, 492 + 68 * t
        p.rect(a, y, b - a, 1, "b0")
        if k % 3 == 1:
            p.rect(a + 2, y + 1, (b - a) * .72, 1, "b3")
        if k % 4 == 2:
            p.rect(a + (b - a) * .5, y + 2, (b - a) * .3, 1, "b1")
        y += 4 + int(t * 6)
        k += 1
    p.rect(452, py0, 40, 1, "b4")
    p.rect(450, py0 + 1, 44, 1, "b1")
    # lantern post at the end
    p.rect(490, 250, 3, 40, "b0")
    p.rect(490, 250, 1, 40, "b3")
    p.rect(478, 250, 14, 2, "b0")
    p.rect(479, 252, 1, 3, "b1")
    p.rect(476, 255, 7, 2, "b0")
    p.rect(476, 257, 7, 7, "l1")
    p.rect(478, 257, 3, 6, "l2")
    p.rect(476, 257, 1, 7, "b0")
    p.rect(482, 257, 1, 7, "b0")
    p.rect(475, 264, 9, 1, "b0")
    # its light on the water and the boards
    for y in range(292, 350, 3):
        w = 4 + (y * 7) % 9
        if y > 300 or True:
            x = 462 + int(3 * math.sin(y))
            if p.a[y, x] in (p.ix["b2"], p.ix["b3"]):
                p.rect(x, y, w, 1, "b4")
    gl = np.exp(-np.hypot(XX - 479, (YY - 262) * 1.15) / 20) * 2.1
    glow(p, gl, {"m0": "m1", "m1": "m2", "m2": "m4", "k2": "k3", "k3": "k4", "k4": "k5", "k1": "k2", "k0": "k1", "t0": "b1", "t1": "b1", "b0": "b1", "b1": "b2", "b2": "b3", "m3": "m4"}, YY > 240)

    # rowing boat
    x0, y0 = 376, 306
    p.sprite(x0, y0 - 9, (
        "w.............................................w.",
        "wwh.........................................hww.",
        ".wwhh.....................................hhwwd.",
        ".dwwwhhhh............................hhhhhwwwdd.",
        "..dwwwwwwhhhhhhhhhhhhhhhhhhhhhhhhhhhhwwwwwwwddd.",
        "..mdwwiiiiiiwwwwwiiiiiiiiiiwwwwwiiiiiiiiwwdddd..",
        "...mmdddddddddddddddddddddddddddddddddddddddd...",
        "....mmmmmmmmmmmddddddddddddddddddddddddddddd....",
        ".....mmmmmmmmmmmmmmmddddddddddddddddddddddd.....",
        ".......mmmmmmmmmmmmmmmmmmmdddddddddddddd........",
        "..........mmmmmmmmmmmmmddddddddddd.............."), {"w": "b3", "h": "b4", "d": "b0", "i": "b0", "m": "b1"})
    p.rect(x0 + 4, y0 + 2, 42, 1, "t0")
    p.rect(x0 + 8, y0 + 3, 34, 1, "m0")
    p.rect(x0 + 2, y0 + 4, 20, 1, "k5")
    p.rect(x0 + 14, y0 + 6, 26, 1, "m0")
    for i in range(29):  # mooring line
        p.dot(423 + i, 298 + int(5 * math.sin(math.pi * i / 28) - i * .30), "b4")
    for i in range(26):  # oars
        p.dot(x0 + 10 + i, y0 - 5 - i // 5, "b4" if i < 22 else "b3")

    # ---- the near bank and its trees, dark against everything, edged with the last light
    bank = [(0, 322), (26, 318), (58, 322), (92, 330), (130, 340), (170, 349), (196, 360), (0, 360)]
    m = poly(bank)
    p.put(m, "t0")
    p.put(m & ~shift(m, 0, 1), "t4")
    p.put(shift(m & ~shift(m, 0, 1), 0, 1) & m, "t2")
    bank = [(640, 306), (618, 308), (596, 316), (580, 328), (566, 344), (556, 360), (640, 360)]
    m = poly(bank)
    p.put(m, "t0")
    p.put(m & ~shift(m, 1, 1), "t3")
    pal = ("t0", "t1", "t2", "t4")
    for x, b, h, w, l, s in ((112, 340, 60, 34, -1, 6), (84, 334, 104, 52, -1, 1), (54, 332, 168, 74, 1, 3), (-2, 330, 210, 96, 1, 2), (24, 338, 268, 104, 1, 4)):
        bigpine(p, x, b, h, w, pal, l, s)
    for x, b, h, w, l, s in ((566, 350, 58, 34, -1, 14), (584, 338, 104, 54, -1, 11), (648, 334, 266, 108, -1, 13), (612, 334, 214, 88, -1, 12)):
        bigpine(p, x, b, h, w, pal, l, s)
    # reeds
    q = np.random.default_rng(77)
    for x in list(q.integers(118, 206, 34)) + list(q.integers(544, 580, 16)):
        h = int(q.integers(8, 24))
        b = 358 if x < 300 else 352
        l = q.uniform(-.25, .25)
        for j in range(h):
            p.dot(x + l * j * j / h * 1.6, b - j, "t0" if j < h - 3 else "t2")
        if h > 16:
            p.rect(x + l * h * 1.6, b - h - 1, 2, 5, "b2")
    p.save("lake")


def lighthouse():
    """A lighthouse on a headland, moon on the left, its beam crossing the bay."""
    p = Pixels(21,
               n0="#0a0d26", n1="#101839", n2="#16264f", n3="#1e3765", n4="#294d7c", n5="#3b6a94", n6="#5b8fae",
               n7="#8fb9c4", moon="#f7efd2", moon2="#d8d6c4", moon3="#a9b3b8",
               r0="#0c0f24", r1="#191d3a", r2="#2a3050", r3="#434b6b", r4="#6a7890", r5="#9fb0b4",
               g0="#10262f", g1="#1b4140", g2="#30624f", g3="#62905f",
               w0="#4a5077", w1="#7f89a5", w2="#bcc3c9", w3="#efeadb",
               d0="#48203f", d1="#7d2b46", d2="#b84249", d3="#e8745c",
               l0="#f2a541", l1="#ffd66b", l2="#fff6c4")
    sky = ["n0", "n1", "n2", "n3", "n4", "n5", "n6"]
    hz = 236
    mx, my = 118, 92
    dm = np.hypot(XX - mx, YY - my)
    f = np.clip(YY / hz, 0, 1) ** 1.5 * .76
    f = f + (1 - f) * np.exp(-(dm / 70) ** 1.05) * .5
    p.ramp(f, sky, YY < hz, .32)
    stars(p, 120, ("n5", "n7", "moon"), (f < .42) & (dm > 42) & (YY < 170) & (np.hypot(XX - 512, YY - 100) > 34), big=9, ys=(4, 170))

    # moon
    p.put(disc(mx, my, 19), "moon3")
    p.put(disc(mx, my, 18), "moon2")
    p.put(disc(mx, my, 18) & disc(mx - 3, my - 3, 17), "moon")
    for x, y, r in ((-5, -6, 3.4), (5, 2, 4.4), (-7, 6, 2.6), (3, -11, 2.2), (2, 11, 2.4)):
        p.put(disc(mx + x, my + y, r), "moon2")
        p.put(disc(mx + x, my + y, r) & ~disc(mx + x + 1, my + y + 1, r), "moon3")

    # far bank of cloud, lit from the moon's side
    r = p.rng
    cumulus(p, 300, 470, hz, 30, ("n3", "n4", "n5"), 14, -1, 2, 5)
    cumulus(p, 420, 700, hz, 58, ("n2", "n3", "n4", "n5"), 5, -1, 3, 6)
    cumulus(p, -90, 190, hz, 66, ("n3", "n4", "n5", "n6"), 8, 1, 3, 6)
    cumulus(p, 160, 380, hz, 30, ("n3", "n4", "n5"), 31, -1, 3, 8)
    # thin streaks high up
    for x, y, w in ((40, 142, 92), (18, 147, 60), (196, 62, 60), (232, 66, 80), (150, 128, 40), (520, 40, 96), (560, 44, 70)):
        for k in range(3):
            i = int(w * (.5, 1, .62)[k])
            o = (12, 0, 22)[k]
            m = np.zeros((PH, PW), bool)
            m[y + k, max(0, x + o):x + o + i] = True
            p.swap(m, {"n0": "n1", "n1": "n2", "n2": "n3", "n3": "n4", "n4": "n5", "n5": "n6"})

    # sea
    s = np.clip((YY - hz) / (PH - hz), 0, 1)
    p.ramp(1 - s ** .62 * 1.05, ["n0", "n1", "n2", "n3", "n4", "n5"], YY >= hz, .22)
    p.rect(0, hz, PW, 1, "n6")
    y = hz + 2
    row = 0
    while y < PH:
        t = (y - hz) / (PH - hz)
        L = 5 + 40 * t
        x = r.uniform(-L, 0)
        while x < PW:
            ln = L * r.uniform(.5, 1.5)
            up = {"n0": "n1", "n1": "n2", "n2": "n3", "n3": "n4", "n4": "n5", "n5": "n6"}
            dn = {"n5": "n4", "n4": "n3", "n3": "n2", "n2": "n1", "n1": "n0"}
            m = np.zeros((PH, PW), bool)
            m[y, max(0, int(x)):max(0, int(x + ln))] = True
            p.swap(m, up)
            if t > .18 and y + 1 < PH:
                m = np.zeros((PH, PW), bool)
                m[y + 1, max(0, int(x + ln * .2)):max(0, int(x + ln * 1.15))] = True
                p.swap(m, dn)
            if t > .45 and y > 0:
                m = np.zeros((PH, PW), bool)
                m[y - 1, max(0, int(x + ln * .3)):max(0, int(x + ln * .7))] = True
                p.swap(m, up)
            # the moon's path
            g = (x + ln / 2 - mx - 6 * math.sin(y * .4)) / (12 + 46 * t)
            if abs(g) < 1:
                k = ln * (1 - abs(g)) * .8
                c = "moon" if abs(g) < .42 else "n7"
                a = int(x + ln / 2 - k / 2)
                if k >= 2:
                    p.rect(a, y, int(k), 1, c)
                    if t > .4 and k > 8:
                        p.rect(a + int(k * .25), y - 1, int(k * .5), 1, "n7" if c == "moon" else "n6")
            x += ln + L * r.uniform(.3, 1.6)
        y += 2 + int(5.5 * t)
        row += 1

    # a small boat heading in
    bx, by = 232, 252
    p.sprite(bx, by - 22, (
        ".......r.......",
        "......wr.......",
        "......wra......",
        ".....wwra......",
        ".....wwraa.....",
        "....wwwraa.....",
        "....wwwraaa....",
        "...wwwwraaa....",
        "...wwwwraaaa...",
        "..wwwwwraaaa...",
        "..wwwwwraaaaa..",
        ".wwwwwwraaaaa..",
        ".wwwwwwr.......",
        ".......r...l...",
        "bbbbbbbbbbbbbbb",
        ".hhhhhhbbbbbbb.",
        "..bbbbbbbbbbb..",
        "...bbbbbbbbb..."), {"r": "r1", "w": "w2", "a": "w1", "b": "r0", "h": "r3", "l": "l1"})
    p.rect(bx - 1, by - 4, 17, 1, "n7")
    p.rect(bx + 3, by - 2, 10, 1, "r2")
    p.rect(bx + 4, by, 7, 1, "n2")

    # ---- headland
    top = [(388, 270), (392, 252), (400, 244), (408, 226), (420, 216), (434, 211), (452, 205), (476, 201), (500, 199),
           (536, 200), (566, 203), (596, 200), (620, 196), (640, 193)]
    tx, ty = np.array(top).T
    crest = np.interp(np.arange(PW), tx, ty)
    foot = np.interp(np.arange(PW), [380, 400, 430, 470, 520, 580, 640], [284, 294, 303, 311, 319, 327, 333])
    q = np.random.default_rng(8)
    x = 380
    while x < PW:  # the waterline runs in level steps
        w = int(q.integers(6, 17))
        foot[x:x + w] = int(foot[min(PW - 1, x + w // 2)])
        x += w
    land = (XX >= 388) & (YY >= crest[None]) & (YY < foot[None])
    # rock: flat facets. A few great buttresses, broken by strata into smaller blocks
    v = np.full((PH, PW), 2.1)
    big = ((372, 430), (430, 502), (502, 556), (556, 622), (622, 700))
    edge = np.zeros((PH, PW), int)
    lip = np.zeros((PH, PW), bool)
    crack = np.zeros((PH, PW), bool)
    for bx0, bx1 in big:
        bw = bx1 - bx0
        yk, st = 0, 0
        while yk < 170:
            th = int(q.integers(15, 32))
            jag = int(q.integers(-5, 6))
            split = bx0 + bw * .56 + jag
            xs = bx0 + int(q.integers(-4, 5))
            while xs < bx1:
                w = int(q.integers(9, 24))
                o = int(q.integers(-6, 7))
                y0 = yk + o
                lean = q.uniform(-.16, .02)
                sx = xs + (YY - 200 - yk) * lean - (YY - 200) * .10
                cell = (sx >= 0) & (XX >= sx) & (XX < sx + w) & (YY - crest[None] >= y0) & (YY - crest[None] < y0 + th + 14)
                tone = (1.25 if xs + w / 2 < split else -.75) + q.uniform(-.45, .45)
                v[cell] = 2.1 + tone
                cut = q.uniform(.5, .75)
                v[cell & (XX >= sx + w * cut)] -= 1.0
                lit = tone > .2
                d = YY - crest[None] - y0
                lip[cell] = False
                crack[cell] = False
                if lit or q.random() < .4:
                    lip |= cell & (d < 1) & (XX < sx + w * cut)
                crack |= cell & (XX >= sx + w - 1)
                if q.random() < .5:  # a split across the block
                    yy = int(th * q.uniform(.35, .7))
                    crack |= cell & (d == yy) & (XX > sx + w * .15) & (XX < sx + w * q.uniform(.4, .8))
                xs += w
            yk += th
            st += 1
    v -= np.clip((YY - crest[None]) / 120, 0, 1) * 1.0
    v = np.clip(np.floor(v + .5), 0, 5).astype(int)
    v = np.where(lip, np.minimum(v + 1, 5), v)
    v = np.where(crack, np.maximum(v - 1, 0), v)
    for i in range(6):
        p.put(land & (v == i), "r%d" % i)
    # turf hanging over the edge
    for x in range(388, PW):
        c = int(crest[x])
        d = 4 + int(2.5 * math.sin(x * .21) + 2 * math.sin(x * .53 + 1) + 1.2 * math.sin(x * 1.3))
        if x < 412:
            d = max(2, d - 2)
        p.rect(x, c, 1, d + 3, "g0")
        p.rect(x, c, 1, d, "g1")
        p.rect(x, c, 1, max(1, d // 2), "g2")
        if (x * 5 + c) % 7 < 4:
            p.dot(x, c, "g3")
    # tufts
    for x in range(392, PW, 1):
        if q.random() < .20:
            c = int(crest[x])
            p.dot(x, c - 1, "g2")
            if q.random() < .4:
                p.dot(x, c - 2, "g3")
    # wet band, fallen rocks and surf at the foot
    wet = land & (YY > foot[None] - 8)
    p.swap(wet, {"r2": "r1", "r3": "r1", "r4": "r2", "r5": "r3", "r1": "r0"})
    rocks = [(372, 288, 9, 7), (386, 295, 13, 12), (404, 301, 10, 8), (352, 291, 5, 3), (446, 311, 14, 10), (462, 315, 9, 6),
             (508, 322, 12, 8), (548, 329, 16, 12), (570, 333, 10, 6), (610, 337, 14, 10), (426, 318, 6, 3), (490, 330, 7, 4)]
    for i, (x, y, w, h) in enumerate(rocks):
        k = (i * 7) % 3 - 1
        out = [(x - w, y), (x - w * .8, y - h * .5), (x - w * .3 + k, y - h), (x + w * .3, y - h * .85), (x + w * .8, y - h * .35), (x + w, y)]
        m = poly(out) & (YY < y)
        p.put(m, "r1")
        p.put(poly([(x - w, y), (x - w * .8, y - h * .5), (x - w * .3 + k, y - h), (x + w * .05, y - h * .5), (x - w * .1, y)]) & (YY < y), "r3")
        p.put(poly([(x - w * .8, y - h * .5), (x - w * .3 + k, y - h), (x + w * .3, y - h * .85), (x + w * .05, y - h * .5)]) & (YY < y), "r4")
        p.put(m & (YY >= y - 2), "r0")
        p.rect(x - w - 2, y - 1, 2 * w + 3, 1, "n7")
        p.rect(x - w + 2, y - 1, w, 1, "w3")
        p.rect(x - w - 5, y, 2 * w + 8, 1, "n6")
        p.rect(x - w - 1, y + 2, w + 3, 1, "n5")
        p.rect(x + 2, y + 4, w, 1, "n4")
    x = 392
    while x < PW:
        w = int(q.integers(5, 15))
        fy = int(foot[min(PW - 1, x + w // 2)])
        busy = any(abs(x + w / 2 - a) < c for a, _, c, _ in rocks if a > 400)
        if not busy:
            p.rect(x, fy - 1, w, 2, "n7")
            p.rect(x + 1, fy - 1 - (w > 9), max(2, w - 5), 1, "w3")
            p.rect(x - 4, fy + 2, w + 2, 1, "n6")
            if w > 8:
                p.rect(x - 9, fy + 5, w, 1, "n5")
                p.rect(x - 2, fy + 8, w - 3, 1, "n4")
        x += w
    # ---- keeper's cottage
    cx, cy = 566, 201
    p.rect(cx, cy - 20, 44, 22, "w1")
    p.rect(cx, cy - 20, 13, 22, "w2")
    p.rect(cx, cy - 20, 44, 2, "w0")
    p.put(poly([(cx - 4, cy - 19), (cx + 6, cy - 35), (cx + 40, cy - 35), (cx + 48, cy - 19)]), "d1")
    for k in range(4):
        p.rect(cx + 3 - k * 2 + 3, cy - 33 + k * 4, 36 + k * 2, 1, "d0")
    p.put(poly([(cx - 4, cy - 19), (cx + 6, cy - 35), (cx + 12, cy - 35), (cx + 4, cy - 19)]), "d2")
    p.rect(cx + 6, cy - 35, 35, 1, "d3")
    p.rect(cx - 4, cy - 19, 53, 1, "r1")
    p.rect(cx + 32, cy - 43, 6, 10, "r2")
    p.rect(cx + 32, cy - 43, 2, 10, "r4")
    p.rect(cx + 31, cy - 44, 8, 2, "r3")
    for wx in (17, 34):
        p.rect(cx + wx - 1, cy - 15, 8, 9, "r2")
        p.rect(cx + wx, cy - 14, 6, 7, "l1")
        p.rect(cx + wx, cy - 14, 6, 2, "l0")
        p.rect(cx + wx + 3, cy - 14, 1, 7, "d1")
        p.rect(cx + wx, cy - 11, 6, 1, "d1")
    p.rect(cx + 4, cy - 12, 6, 14, "d1")
    p.rect(cx + 4, cy - 12, 2, 14, "d2")
    p.dot(cx + 8, cy - 5, "l1")
    puff = [(35, -48, 2), (36, -51, 2.4), (38, -55, 3), (41, -59, 3.4), (45, -63, 3.6), (50, -66, 4), (56, -69, 3.8), (62, -72, 3), (67, -74, 2)]
    m = blobs([(cx + a, cy + b, c) for a, b, c in puff])
    p.put(m, "n4")
    p.put(m & ~shift(m, 1, 2), "n5")
    # fence along the edge
    for x in list(range(414, 484, 9)) + list(range(618, 640, 9)):
        c = int(crest[x])
        p.rect(x, c - 7, 1, 8, "w1")
        p.dot(x, c - 7, "w3")
    for x in list(range(414, 478)) + list(range(618, 640)):
        c = int(np.interp(x, tx, ty))
        p.dot(x, c - 5, "w1")
        p.dot(x, c - 2, "w0")

    # ---- the tower
    X, base, tp = 512, 200, 112
    for y in range(tp, base + 1):
        t = (y - tp) / (base - tp)
        hw = 7.5 + 5.5 * t ** 1.25
        a, b = int(round(X - hw)), int(round(X + hw))
        red = (0.0 <= t < .16) or (.40 <= t < .62)
        cs = ("d3", "d2", "d1", "d0") if red else ("w3", "w2", "w1", "w0")
        n = b - a
        for x in range(a, b):
            u = (x - a) / n
            p.dot(x, y, cs[0] if u < .30 else cs[1] if u < .56 else cs[2] if u < .82 else cs[3])
        if y % 11 == 0:
            for x in range(a + 2 + (y // 11 % 2) * 4, b - 2, 9):
                p.rect(x, y, 3, 1, cs[1] if (x - a) / n < .3 else cs[2] if (x - a) / n < .56 else cs[3])
    p.rect(X - 15, base - 1, 30, 3, "r3")
    p.rect(X - 15, base - 1, 12, 1, "r5")
    p.rect(X - 4, base - 13, 8, 13, "r1")
    p.rect(X - 3, base - 12, 6, 12, "d1")
    p.rect(X - 3, base - 12, 2, 12, "d2")
    for wy in (132, 166):
        p.rect(X - 2, wy - 1, 5, 8, "r1")
        p.rect(X - 1, wy, 3, 6, "l1")
        p.rect(X - 1, wy, 3, 1, "l0")
    # gallery
    p.rect(X - 12, tp - 3, 25, 4, "r2")
    p.rect(X - 12, tp - 3, 25, 1, "w2")
    p.rect(X - 10, tp + 1, 21, 2, "r1")
    for x in range(X - 12, X + 13, 4):
        p.rect(x, tp - 9, 1, 6, "w1")
    p.rect(X - 12, tp - 9, 25, 1, "w2")
    # lamp room
    p.rect(X - 6, tp - 20, 13, 17, "l1")
    p.rect(X - 4, tp - 18, 9, 13, "l2")
    for x in (X - 6, X - 2, X + 2, X + 6):
        p.rect(x, tp - 20, 1, 17, "r2")
    p.rect(X - 12, tp - 9, 25, 1, "w2")
    p.rect(X - 8, tp - 21, 17, 1, "r3")
    for k, w in enumerate((8, 8, 7, 6, 5, 3, 2)):
        p.rect(X - w, tp - 22 - k, 2 * w + 1, 1, "d1")
        p.rect(X - w, tp - 22 - k, max(1, w - 1), 1, "d2")
    p.rect(X - 6, tp - 24, 2, 2, "d3")
    p.rect(X, tp - 33, 1, 5, "r4")
    p.rect(X - 1, tp - 30, 3, 2, "r3")

    # ---- light: every colour it crosses goes a step or two brighter
    lx, ly = X, tp - 12
    warm = {"n0": "n1", "n1": "n2", "n2": "n3", "n3": "n4", "n4": "n5", "n5": "n6", "n6": "n7"}
    dist = np.hypot(XX - lx, YY - ly)
    air = (YY < hz) & ~(land & (YY > crest[None] + 1))
    a = np.abs(np.arctan2(YY - ly, lx - XX) - .165)
    beam = np.where(XX < X - 5, smooth(.082, .070, a) * smooth(560, 130, dist) * 1.45 + smooth(.045, .036, a) * smooth(430, 40, dist) * 1.9, 0)
    b = np.abs(np.arctan2(YY - ly, XX - lx) + .165)
    beam += np.where(XX > X + 5, smooth(.082, .070, b) * smooth(190, 40, dist) * 1.25 + smooth(.045, .036, b) * smooth(120, 30, dist) * 1.2, 0)
    beam = np.where((a < .082) | (b < .082), beam, 0)
    ring = np.exp(-(dist / 22) ** 1.3) * 3.2
    glow(p, np.where(dist < 44, np.maximum(beam, ring), beam), warm, air)
    p.save("lighthouse")


def camp():
    """A tent and a fire in a clearing among very old trees, moonlight in the mist behind."""
    p = Pixels(61,
               f0="#071013", f1="#0b1a1e", f2="#10282b", f3="#173a3b", f4="#22504c", f5="#33695f", f6="#4f8776", f7="#7fae93",
               n0="#0a1a26", n1="#113043", n2="#1e4a59", n3="#d6e8c8",
               t0="#120d12", t1="#231619", t2="#3a231f", t3="#5a3426", t4="#8b4c2c", t5="#cf7d3a", t6="#f6b85e",
               g0="#0c1c17", g1="#16301f", g2="#2a4a26", g3="#4f6b2c", g4="#8d8a35", g5="#cfae48",
               r0="#5b1d22", r1="#97322a", r2="#cf5530", r3="#ef8a45",
               l0="#ff7a2a", l1="#ffb13d", l2="#ffe07a", l3="#fffbd6")
    q = np.random.default_rng(3)
    fx, fy = 262, 312  # the fire
    # mist: brightest in a gap high on the right, falling away to the sides and the ground
    n = Noise(6)
    d = np.hypot((XX - 410) / 1.5, (YY - 66) / 1.0)
    f = np.exp(-(d / 120) ** 1.5) * .62 + .12 + n.fbm(XX / 130, YY / 38, 3) * .10
    f += np.exp(-((YY - 238) / 34.0) ** 2) * .20
    p.ramp(f, ["n0", "f2", "n1", "f3", "n2", "f4", "f5"], None, .22)
    # moon through the gap
    p.put(disc(446, 52, 13), "f7"), p.put(disc(446, 52, 12), "n3")
    p.put(disc(450, 48, 11) & disc(446, 52, 12), "n3")
    for x, y, r in ((442, 49, 2.4), (450, 56, 3), (447, 45, 1.6)):
        p.put(disc(x, y, r), "f7")

    # ---- woods behind, four depths: each one darker, larger and lower
    def trunk(x, w, y0, y1, body, edge, lean=0.0):
        for y in range(y0, y1):
            t = (y - y0) / max(1, y1 - y0)
            ww = w * (.72 + .28 * t) + max(0, t - .92) * w * 4
            a = int(round(x + lean * (y1 - y) - ww / 2))
            p.rect(a, y, max(1, int(round(ww))), 1, body)
            if edge:
                p.rect(a + max(1, int(round(ww))) - max(1, int(w / 7)), y, max(1, int(w / 7)), 1, edge)

    for depth, (body, edge, cnt, w, y1, seed) in enumerate((("n2", None, 30, 4, 238, 1), ("f3", "f4", 20, 7, 246, 2), ("n1", "n2", 13, 11, 254, 3))):
        r = np.random.default_rng(seed)
        xs = (np.arange(cnt) + r.uniform(.15, .85, cnt)) * PW / cnt
        for x in xs:
            if abs(x - 446) < (15, 24, 30)[depth]:  # leave the moon a gap
                continue
            trunk(x, w * r.uniform(.7, 1.2), 0, y1 + int(r.integers(-3, 4)), body, edge, r.uniform(-.03, .03))
            for _ in range(3 + depth):  # bare low branches
                yb = int(r.integers(60, 190))
                sd = 1 if r.random() < .5 else -1
                L = int(r.integers(6, 14 + depth * 5))
                for i in range(L):
                    p.rect(x + sd * (w / 3 + i), yb - i * .45, 1, max(1, 2 - i // 6), body)
        # young firs and brush between them
        for _ in range(16 - depth * 3):
            x = r.uniform(-10, PW + 10)
            h = r.uniform(26, 60) * (.8 + depth * .3)
            if abs(x - 320) < 120 and depth == 2:
                continue
            pine(p, x, y1 + 4, h, h * .46, (body, body, edge or body, edge or body), 1, int(x * 3 + 50))
        for x in range(0, PW):
            h = 5 + 4 * math.sin(x * .05 + depth * 2) + 3 * math.sin(x * .17 + depth) + 1.5 * math.sin(x * .6)
            p.rect(x, y1 - h, 1, 22, body)
        if depth < 2:  # mist between the rows
            glow(p, np.exp(-((YY - y1 + 4) / 26.0) ** 2) * (1.0 - .25 * depth), {"n0": "f2", "f2": "n1", "n1": "f3", "f3": "n2", "n2": "f4", "f4": "f5"})

    # shafts of moonlight
    up = {"n0": "f2", "f2": "n1", "n1": "f3", "f3": "n2", "n2": "f4", "f4": "f5", "f5": "f6"}
    a = np.arctan2(XX - 452, YY + 60)
    s = np.zeros((PH, PW))
    for c, w in ((-.62, .030), (-.48, .020), (-.33, .034), (-.10, .022), (.18, .03), (.36, .022)):
        s = np.maximum(s, smooth(w, w * .55, np.abs(a - c)))
    glow(p, s * smooth(250, 70, YY) * .95, up, YY > 20)

    # ---- the clearing
    gy = 256 + 5 * np.sin(XX[0] * .012 + 1) + 2 * np.sin(XX[0] * .043)
    ground = YY >= gy[None]
    fd = np.hypot((XX - fx) / 1.9, (YY - fy) / .62)
    lit = np.clip(1.10 - fd / 112, 0, 1) ** 1.25
    p.ramp(lit, ["g0", "g1", "g2", "g3", "g4", "g5"], ground, .30)
    # tufts of grass: small upright strokes, coloured by how near the fire they are
    pal = ["g0", "g1", "g2", "g3", "g4", "g5"]
    for _ in range(900):
        x, y = int(q.integers(0, PW)), int(256 + 104 * q.random() ** .8)
        if y < gy[x] + 1 or np.hypot((x - fx) / 1.6, (y - fy)) < 15:
            continue
        i = int(np.clip(lit[y, x] * 5 + q.uniform(-.2, .9), 0, 5))
        h = int(1 + (y - 250) / 26 + q.integers(0, 2))
        for k, (dx, hh) in enumerate(((-1, h - 1), (0, h + 1), (1, h - 1), (3, h - 2))):
            if hh > 0:
                p.rect(x + dx, y - hh, 1, hh, pal[max(0, i - (k == 2))])

    def shade(x, y, rx, ry):
        p.swap(disc(x, y, rx, ry) & ground, {"g5": "g3", "g4": "g2", "g3": "g1", "g2": "g1", "g1": "g0"})

    # ---- tent, open toward us, lamp inside
    tx, ty = 432, 296
    shade(tx + 14, ty + 3, 74, 9)
    apex, back = (tx - 12, ty - 62), (tx + 46, ty - 56)
    p.put(poly([apex, back, (tx + 84, ty - 2), (tx + 36, ty + 2)]), "r1")            # side
    p.put(poly([back, (tx + 84, ty - 2), (tx + 66, ty - 1)]), "r0")
    for k in range(1, 4):                                                                # folds
        u = k / 4
        x0, y0 = apex[0] + (back[0] - apex[0]) * u, apex[1] + (back[1] - apex[1]) * u
        x1, y1 = tx + 36 + 48 * u, ty + 2 - 4 * u
        p.line(x0, y0, x1, y1, "r0")
    front = poly([apex, (tx - 58, ty + 3), (tx + 36, ty + 3)])
    p.put(front, "r2")
    p.put(front & (XX < apex[0] - (YY - apex[1]) * .50), "r3")
    p.put(front & (XX > apex[0] + (YY - apex[1]) * .56), "r1")
    door = poly([(tx - 12, ty - 50), (tx - 34, ty + 3), (tx + 14, ty + 3)])
    p.put(door, "t2")
    inner = poly([(tx - 12, ty - 45), (tx - 30, ty + 3), (tx + 10, ty + 3)])
    p.ramp(np.clip(1.15 - np.hypot(XX - tx + 10, (YY - ty + 14)) / 34, 0, 1), ["t3", "t4", "t5", "t6", "l2"], inner, .3)
    p.put(poly([(tx - 12, ty - 50), (tx - 34, ty + 3), (tx - 40, ty + 3), (tx - 15, ty - 40)]), "r1")   # tied flap
    p.put(poly([(tx - 12, ty - 50), (tx + 14, ty + 3), (tx + 21, ty + 3), (tx - 8, ty - 38)]), "r0")
    p.line(*apex, tx - 58, ty + 3, "l1"), p.line(*apex, *back, "r3")
    p.rect(tx - 13, ty - 26, 1, 8, "t1"), p.rect(tx - 15, ty - 18, 5, 6, "l3"), p.rect(tx - 15, ty - 19, 5, 1, "t1"), p.rect(tx - 15, ty - 12, 5, 1, "t1")
    p.rect(tx - 28, ty - 2, 36, 4, "t3"), p.rect(tx - 26, ty - 4, 30, 2, "r1"), p.rect(tx - 26, ty - 4, 30, 1, "r3"), p.rect(tx - 25, ty - 8, 11, 4, "f7"), p.rect(tx - 25, ty - 5, 11, 1, "f5")
    p.line(tx - 12, ty - 62, tx - 12, ty - 66, "t3")
    for x0, y0, x1, y1 in ((apex[0], apex[1], tx - 78, ty + 6), (back[0], back[1], tx + 104, ty - 4)):
        p.line(x0, y0, x1, y1, "t4"), p.rect(x1 - 1, y1 - 3, 2, 5, "t5")

    # ---- log seats, wood pile, pack
    def log(x, y, w, h, light):
        shade(x + w / 2, y + 1, w * .62, 4)
        p.rect(x, y - h, w, h, "t2")
        p.rect(x, y - h, w, 2, "t4" if light else "t3")
        p.rect(x, y - h, w, 1, "t5" if light else "t4")
        p.rect(x + 2, y - 2, w - 2, 2, "t1")
        for k in range(x + 5, x + w - 8, 9):
            p.rect(k, y - h + 3 + (k % 2), 5, 1, "t1")
        ex = x + w - h // 2 if light else x + h // 2
        e = disc(ex, y - h / 2 - .5, h * .42, h / 2)
        p.put(e, "t5"), p.put(e & disc(ex, y - h / 2 - .5, h * .26, h * .32), "t6"), p.put(disc(ex, y - h / 2 - .5, 1.2), "t4")
    log(310, 336, 60, 13, False)
    for i, (x, y) in enumerate(((186, 292), (194, 292), (202, 292), (190, 285), (198, 285), (194, 278))):
        m = disc(x, y, 4)
        p.put(m, "t2"), p.put(disc(x + .5, y - .5, 3), "t5"), p.put(disc(x + .5, y - .5, 1.6), "t6")
    # rucksack leaning on the near log
    p.put(poly([(322, 324), (320, 306), (325, 299), (336, 299), (341, 306), (340, 324)]), "n2")
    p.put(poly([(322, 324), (320, 306), (325, 299), (329, 299), (327, 324)]), "f6")
    p.put(poly([(336, 324), (337, 304), (341, 306), (340, 324)]), "n1")
    p.rect(320, 306, 21, 1, "n0"), p.rect(326, 311, 11, 9, "n1"), p.rect(326, 311, 11, 1, "f5"), p.rect(331, 313, 1, 3, "l1")
    p.rect(322, 294, 17, 5, "r2"), p.rect(322, 294, 17, 1, "r3"), p.rect(322, 294, 4, 5, "l1"), p.rect(323, 295, 2, 3, "r3"), p.rect(326, 298, 13, 1, "r0")

    # a fox asleep by the warmth
    p.sprite(196, 325, (
        "................o.o.........",
        "...............ooooo........",
        ".....oooooooo..oooooo.......",
        "...oohhhhhhhoooohhhooo......",
        "..ohhhhhhhhhhhoohhhhhoo.....",
        ".oohhhhhhhhhhhhohhkhhhhh....",
        ".oohhhhhhhhhhhhhowwwhhhhk...",
        "oooohhhhhhhhhhhhowwwwwww....",
        "oooooohhhhhoooooooowwwo.....",
        "wwooooooooooohhhhhhooo......",
        "wwwwoooohhhhhhhhhoo.........",
        ".wwwwhhhhhhhhooo............"), {"o": "r2", "h": "r3", "w": "l3", "k": "t0"})
    p.rect(199, 337, 23, 1, "g1"), p.rect(203, 338, 14, 1, "g1")

    # ---- fire: ring of stones, crossed logs, flame in flat tongues
    p.put(disc(fx, fy + 1, 21, 7), "t2"), p.put(disc(fx, fy + 1, 16, 5), "t4"), p.put(disc(fx, fy + 1, 11, 3), "l0")
    for i in range(13):
        an = math.pi * 2 * i / 13 + .1
        x, y = fx + math.cos(an) * 21, fy + 1 + math.sin(an) * 7
        if math.sin(an) > -.2:
            continue
        p.put(disc(x, y, 4, 3), "f3"), p.put(disc(x, y + 1, 3, 2), "t5")
    for (x0, y0, x1, y1) in ((fx - 15, fy + 3, fx + 8, fy - 9), (fx + 15, fy + 3, fx - 8, fy - 9), (fx - 6, fy + 5, fx + 3, fy - 10)):
        p.line(x0, y0, x1, y1, "t1", 4), p.line(x0, y0 - 1, x1, y1 - 1, "t4", 1)

    def flame(c, hs, w0, yb):
        for x in range(-w0, w0 + 1):
            h = 0
            for cx, hh, ww in hs:
                u = abs(x - cx) / ww
                if u < 1:
                    h = max(h, hh * (1 - u) ** 1.35 * (1.0 if u > .001 else 1.06))
            if h >= 1:
                bow = int(3.2 * (1 - (x / w0) ** 2))
                p.rect(fx + x, yb - h, 1, h + bow, c)
    flame("r2", ((-8, 19, 8), (-1, 44, 12), (7, 28, 10), (12, 13, 5)), 16, fy)
    flame("l0", ((-7, 15, 7), (-1, 37, 10), (6, 23, 9), (11, 9, 4)), 14, fy)
    flame("l1", ((-5, 11, 6), (0, 27, 8), (6, 15, 6)), 11, fy + 1)
    flame("l2", ((-2, 9, 5), (1, 18, 6), (5, 8, 4)), 8, fy + 2)
    flame("l3", ((0, 9, 4), (3, 5, 3)), 4, fy + 3)
    for x, y in ((-6, -47), (4, -52), (10, -36), (-11, -31), (1, -62), (-3, -74), (8, -68), (13, -58), (-9, -60), (5, -88), (-1, -98), (11, -80)):
        p.dot(fx + x, fy + y, "l1" if y > -60 else "l0", True)
        if y > -56:
            p.dot(fx + x, fy + y - 1, "l2", True)
    for i in range(13):
        an = math.pi * 2 * i / 13 + .1
        x, y = fx + math.cos(an) * 21, fy + 1 + math.sin(an) * 7
        if math.sin(an) <= -.2:
            continue
        p.put(disc(x, y + 1, 5, 4), "t1"), p.put(disc(x, y, 4, 3), "f3"), p.put(disc(x - math.cos(an), y - 1.5, 3, 1.3), "t5")

    # ---- two ancient trees frame the view; bark lit by the fire on the side that faces it
    def giant(x, w, y1, faces, seed):
        r = np.random.default_rng(seed)
        edges = {}
        for y in range(0, y1 + 8):
            t = y / y1
            fl = max(0, t - .70) / .30
            wl = w * (.40 + .10 * t) + fl ** 2.4 * w * .55 + math.sin(y * .06 + seed) * 1.6 + math.sin(y * .21) * .8
            wr = w * (.40 + .10 * t) + fl ** 2.4 * w * .60 + math.sin(y * .05 + seed * 2) * 1.8 + math.sin(y * .17 + 1) * .8
            a, b = int(x - wl), int(x + wr)
            edges[y] = (a, b)
            p.rect(a, y, b - a, 1, "t0")
        # long plates of bark
        for _ in range(int(w * 5.2)):
            y = int(r.integers(-10, y1))
            L = int(r.integers(9, 30))
            u = r.uniform(.03, .97)
            wob = r.uniform(-.03, .03)
            v = u if faces > 0 else 1 - u     # 1 at the lit edge
            yc = y + L / 2
            near = np.clip(1.15 - abs(yc - 262) / 235, .12, 1)
            k = v ** 1.5 * near * 5.6 + r.uniform(-.7, .5)
            c = ["t1", "t1", "t2", "t3", "t4", "t5"][int(np.clip(k, 0, 5))]
            th = 2 if r.random() < .62 else 3
            for j in range(L):
                yy = y + j
                if yy not in edges:
                    continue
                a, b = edges[yy]
                xx = int(a + (b - a) * np.clip(u + wob * math.sin(j * .25), 0, .985))
                tt = th if 1 < j < L - 2 else 1
                p.rect(min(xx, b - tt), yy, tt, 1, c)
                if tt > 1 and k > 1.4:   # crack beside each plate
                    p.dot(xx - 1 if faces > 0 else xx + tt, yy, "t0")
        for y, (a, b) in edges.items():     # rim
            near = 1 - abs(y - 262) / 200
            if near > .05 and (y * 7) % 11 < 11 * min(1, near + .35):
                c = "t6" if near > .75 else "t5" if near > .5 else "t4" if near > .25 else "t3"
                p.dot(b - 1 if faces > 0 else a, y, c)
                if near > .6:
                    p.dot(b - 2 if faces > 0 else a + 1, y, "t5")
        # roots
        for s, L in ((-1, int(w * .9)), (1, int(w * 1.0)), (1, int(w * .55))):
            a, b = edges[y1]
            for i in range(L):
                u = i / L
                yy = y1 - 2 + int(9 * u + 2 * math.sin(i * .3)) + (4 if L < w * .7 else 0)
                hh = int(8 * (1 - u) + 2)
                xx = (b if s > 0 else a) + s * i - s * 4
                p.rect(xx, yy - hh // 2, 1, hh, "t1")
                p.rect(xx, yy - hh // 2, 1, 1 + (u < .5), ("t4" if u > .5 else "t5") if s == faces else "t2")
        # grass growing up against the foot
        for xx in range(int(x - w * 1.5), int(x + w * 1.5)):
            hh = int(3 + 3 * math.sin(xx * .19 + seed) + r.integers(0, 5))
            yy = y1 + 9
            if 0 <= xx < PW:
                i = int(np.clip(lit[min(yy, PH - 1), xx] * 5 + .4, 0, 4))
                p.rect(xx, yy - hh, 1, hh, pal[i])
                if r.random() < .3:
                    p.rect(xx, yy - hh - 2, 1, 2, pal[min(5, i + 1)])
        return edges
    El = giant(66, 74, 306, 1, 4)
    Er = giant(588, 82, 318, -1, 9)

    # boughs reaching in from both trees
    def bough(x, y, L, s, up_, th):
        for i in range(L):
            u = i / L
            yy = y - up_ * math.sin(u * 1.7) + 3 * math.sin(i * .12)
            h = max(1, int(th * (1 - u) ** .8 + 1))
            p.rect(x + s * i, yy, 1, h, "t0"), p.rect(x + s * i, yy + h - 1, 1, 1, "t2" if u < .7 else "t1")
        return x + s * L, y - up_ * math.sin(1.7)
    bough(96, 96, 78, 1, 26, 9), bough(92, 150, 40, 1, 12, 5), bough(552, 88, 84, -1, 24, 10), bough(556, 160, 36, -1, 10, 5)

    # ---- leaves: each spray is a heap of small clusters, moonlit from above, firelit from beneath
    def spray(x, y, w, h, seed, warm=0.0):
        r = np.random.default_rng(seed)
        pts = []
        for _ in range(int(w * h / 26)):
            a, k = r.uniform(0, 2 * math.pi), r.random() ** .6
            pts.append((x + math.cos(a) * k * w / 2, y + math.sin(a) * k * h / 2))
        pts.sort(key=lambda v: -v[1])
        shapes = ((".##..", "####.", ".####", "..##."), ("..##.", ".####", "###..", ".#..."), (".###.", "#####", ".##.."), ("##...", "####.", ".###.", "...#."))
        for px_, py_ in pts:
            u = (py_ - y) / (h / 2)
            top = -u + r.uniform(-.35, .35)
            c = "f0" if top < -.15 else "f1" if top < .25 else "f2" if top < .62 else "f3"
            if warm and u > .35 and r.random() < warm:
                c = "g2" if r.random() < .6 else "g3"
            sh = shapes[int(r.integers(0, 4))]
            if r.random() < .5:
                sh = [v[::-1] for v in sh]
            p.sprite(int(px_) - 2, int(py_) - 2, sh, {"#": c})
            if top > .55 and r.random() < .5:
                p.rect(px_ - 1, py_ - 2, 2, 1, "f5" if r.random() < .5 else "f4")
    for i, (x, y, w, h, wm) in enumerate((
            (10, 6, 120, 60, 0), (92, 2, 110, 46, 0), (160, -4, 96, 34, 0), (226, -10, 90, 30, 0), (300, -14, 90, 26, 0),
            (150, 62, 64, 28, .35), (186, 50, 46, 20, .3), (120, 78, 44, 22, .4), (134, 134, 40, 18, .55), (0, 70, 50, 60, 0),
            (636, 8, 120, 66, 0), (560, 2, 120, 50, 0), (494, -6, 90, 34, 0), (500, 54, 62, 26, .2), (462, 64, 42, 18, .2),
            (532, 74, 48, 24, .25), (518, 146, 40, 18, .4), (640, 80, 44, 70, 0), (380, -16, 90, 24, 0))):
        spray(x, y, w, h, 100 + i, wm)

    # ---- ferns and dark undergrowth along the bottom edge
    def fern(x, y, n_, L, seed, cols):
        r = np.random.default_rng(seed)
        for k in range(n_):
            a = math.pi * (.12 + .76 * (k + .5) / n_) + r.uniform(-.08, .08)
            ln = L * r.uniform(.8, 1.1)
            for i in range(int(ln)):
                u = i / ln
                xx = x + math.cos(a) * i
                yy = y - math.sin(a) * i + (u ** 2) * ln * .42
                leaf = int(5 * math.sin(math.pi * min(1, u * .9 + .12)))
                c = cols[1] if math.sin(a) > .5 or u > .5 else cols[0]
                p.dot(xx, yy, cols[0])
                if i % 2 == 0:
                    for j in range(1, leaf + 1):
                        p.dot(xx - math.cos(a) * j * .3 , yy + j * .8, c if j < leaf else cols[0])
                        p.dot(xx + j * (.5 if math.cos(a) > 0 else -.5), yy - j * .5, cols[2] if j == leaf and u < .8 else c)
    for i, (x, y, k, L, c) in enumerate(((118, 352, 9, 30, ("g1", "g2", "g4")), (20, 356, 9, 40, ("g0", "g1", "g2")), (160, 364, 8, 24, ("g1", "g2", "g3")),
                                         (520, 356, 9, 32, ("g0", "g1", "g3")), (628, 360, 9, 42, ("g0", "g1", "g2")), (476, 366, 7, 24, ("g0", "g1", "g2")), (70, 366, 8, 34, ("g0", "g1", "g2")), (574, 368, 9, 34, ("g0", "g1", "g2")))):
        fern(x, y, k, L, 200 + i, c)
    for x, y in ((372, 344), (380, 348), (226, 348), (104, 330), (508, 330)):   # toadstools
        p.rect(x, y - 4, 2, 5, "l3"), p.rect(x - 2, y - 6, 6, 2, "r2"), p.rect(x - 1, y - 7, 4, 1, "r3"), p.dot(x - 1, y - 6, "l3")

    # fireflies
    for x, y in ((214, 236), (356, 226), (388, 262), (172, 214), (486, 232), (142, 256), (330, 282), (524, 250), (238, 206), (402, 204), (294, 252), (196, 262)):
        p.dot(x, y, "l2", True)
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            p.dot(x + dx, y + dy, "g4", True)
    p.save("camp")


def isles():
    """Islands adrift in a clear morning sky: a windmill, a waterfall with nowhere to land, and high cloud all around."""
    p = Pixels(71,
               k0="#1f4e96", k1="#2a62ac", k2="#3978bf", k3="#478ac9", k4="#6bacda", k5="#93c8e2", k6="#c2e3e8",
               c0="#6e93c4", c1="#a3c1df", c2="#d8e8f0", c3="#fffdf2",
               g0="#1d4a45", g1="#2c6b4a", g2="#4d9448", g3="#8cbf4a", g4="#d0df6a",
               r0="#39304f", r1="#59496a", r2="#84687a", r3="#b38f86", r4="#dcbd9b",
               w0="#5c2f3a", w1="#a8493f", w2="#e2714a", w3="#f6a65c", l0="#f9e3b0", l1="#ffffff",
               b0="#5a3a35", b1="#8a5c42", b2="#bd8a56")
    q = np.random.default_rng(4)
    p.ramp((YY / 352.0) ** 1.5, ["k0", "k1", "k2", "k3", "k4", "k5", "k6"], None, .26)
    # a pale moon still up
    m = disc(116, 44, 11) & ~disc(110, 40, 11)
    p.put(m, "k4")
    # high thin cloud
    for x, y, w in ((380, 30, 130), (410, 34, 80), (30, 92, 90), (52, 96, 110), (470, 104, 120), (500, 108, 70), (236, 20, 70), (560, 60, 70)):
        for k, (f, o) in enumerate(((.5, .22), (1, 0), (.7, .24))):
            mm = np.zeros((PH, PW), bool)
            mm[y + k, int(x + w * o):int(x + w * (o + f))] = True
            p.swap(mm, {"k0": "k1", "k1": "k2", "k2": "k3", "k3": "k4", "k4": "k5"})

    # ---- cloud: far banks first, bluer; the near ones white. The sun is up on the right
    far = ("k3", "k4", "k5", "k6")
    cumulus(p, 356, 590, 372, 124, far, 3, 1, 3, 7, False)
    cumulus(p, 60, 300, 372, 112, far, 14, 1, 3, 7, False)
    cumulus(p, 190, 440, 372, 74, far, 23, 1, 3, 8, False)
    cumulus(p, -70, 160, 372, 172, ("c0", "c1", "c2", "c3"), 6, 1, 3, 10, False, 5)
    cumulus(p, 492, 730, 372, 176, ("c0", "c1", "c2", "c3"), 9, 1, 3, 10, False, 5)

    # ---- islands
    def island(cx, top, w, depth, seed, grass=True, d=1.0):
        """Grassy lid over hanging rock. Returns the ground line."""
        r = np.random.default_rng(seed)
        n = int(w)
        x0 = int(cx - w / 2)
        xs = np.arange(n + 1)
        u = xs / n * 2 - 1
        bump = Noise(seed)
        g = top + (np.abs(u) ** 3 * 5 * d + bump(xs / 23.0, .5) * 4 * d - (1 - u * u) * 2)
        # underside: a few hanging spires under a rounded hull
        low = np.zeros(n + 1)
        for _ in range(int(5 + w / 26)):
            c, ww, hh = r.uniform(-.75, .75), r.uniform(.10, .30), r.uniform(.45, 1)
            hh *= (1 - abs(c) ** 1.6)
            low = np.maximum(low, hh * np.clip(1 - np.abs(u - c) / ww, 0, 1) ** .8)
        hull = (1 - np.abs(u) ** 2.2) ** .9
        b = g + 3 + hull * depth * .46 + low * depth * .56 * np.clip(hull * 1.4, 0, 1)
        rock = np.zeros((PH, PW), bool)
        G, B = np.full(PW, 999.0), np.full(PW, -999.0)
        for i in range(n + 1):
            if 0 <= x0 + i < PW:
                G[x0 + i], B[x0 + i] = g[i], b[i]
        rock = (YY >= G[None]) & (YY <= B[None])
        # facets, cut by strata, lit from the right
        v = np.full((PH, PW), 2.0)
        yy = 0
        while yy < depth + 20:
            th = int(r.integers(10, 21) * (.6 + .4 * d))
            x = x0 - n // 2
            while x < x0 + n * 1.5 + 4:
                ww = int(r.integers(7, 21) * (.6 + .4 * d))
                o, tilt = int(r.integers(-5, 6)), r.uniform(-.25, .35)
                y0 = top + yy + o
                sx = XX + (XX - cx) * np.clip((YY - top) / (depth * 1.5), 0, .75) + (YY - top) * .06
                cell = (sx >= x) & (sx < x + ww) & (YY >= y0 + (sx - x) * tilt) & (YY < y0 + th + 8)
                cut = r.uniform(.25, .55)
                uu = (x + ww / 2 - cx) / (w / 2)
                tone = 2.1 + uu * 1.1 + r.uniform(-.7, .7) - yy / (depth + 20) * 1.3
                v[cell] = tone
                v[cell & (sx < x + ww * cut)] = tone - 1
                v[cell & (YY < y0 + 1 + (sx - x) * tilt) & (sx >= x + ww * cut)] = tone + 1
                x += ww
            yy += th
        edge = rock & ~shift(rock, -2, 0)
        v[edge] += .9
        v[rock & ~shift(rock, 2, 0)] -= .8
        v = np.clip(np.floor(v + .3), 0, 4).astype(int)
        v[(YY - G[None] < 6 * d + 3)] -= 1
        for i in range(5):
            p.put(rock & (np.clip(v, 0, 4) == i), "r%d" % i)
        # turf: a thick lid with hanging fringe
        for i in range(n + 1):
            X = x0 + i
            if not 0 <= X < PW:
                continue
            fr = int((3 + 1.8 * math.sin(i * .37 + seed) + 1.6 * math.sin(i * .9) + r.integers(0, 3)) * d * min(1, (.25 + min(i, n - i) / 9)) + 1)
            y = int(g[i])
            t = i / n
            p.rect(X, y, 1, fr + 2, "g0")
            p.rect(X, y, 1, fr, "g1")
            p.rect(X, y, 1, max(1, int(fr * .65)), "g2")
            p.rect(X, y, 1, 1 + (t > .45 and d > .7), "g3")
            if t > .5 and (i * 7) % 11 < 6:
                p.dot(X, y, "g4")
        for _ in range(int(w / 16)):  # hanging roots
            i = int(r.integers(4, n - 4))
            for k in range(int(r.integers(4, 13) * d)):
                p.dot(x0 + i + int(math.sin(k * .5) * 1.2), g[i] + 6 + k, "g1" if k % 3 else "g2")
        return lambda X: g[int(np.clip(X - x0, 0, n))]

    def tree(x, y, h, seed, cols=("g0", "g1", "g2", "g3", "g4"), d=1.0):
        """A round-headed tree from leaf clumps, sunlit from the upper right."""
        r = np.random.default_rng(seed)
        th = int(h * .42)
        tw = max(2, int(h / 13))
        for k in range(th + 4):
            ww = tw + (2 if k < 2 else 0)
            p.rect(x - ww // 2, y - k, ww, 1, "b0")
            p.rect(x + ww - ww // 2 - 1, y - k, 1, 1, "b2" if k < th - 5 else "b1")
        R = h * .31
        cy = y - h + R
        clumps = [(x, cy, R)] + [(x + math.cos(a) * R * .78, cy + math.sin(a) * R * .62 + R * .12, R * r.uniform(.42, .62))
                                 for a in np.linspace(0, 2 * math.pi, 9)[:-1] + r.uniform(0, .6)]
        S = blobs(clumps)
        p.put(S, cols[1])
        p.put(S & ~shift(S, 1, -max(1, int(R * .22))), cols[0])
        clumps.sort(key=lambda c: -c[1])
        for cx, cc, rr in clumps:
            C = blobs([(cx, cc, rr)])
            p.put(C & ~shift(C, 1, -1) & S, cols[0])
            p.put(blobs([(cx + rr * .18, cc - rr * .20, rr * .74)]) & S, cols[2])
            p.put(blobs([(cx + rr * .34, cc - rr * .38, rr * .46)]) & S, cols[3])
            if rr > 3.4:
                p.put(blobs([(cx + rr * .46, cc - rr * .54, rr * .20)]) & S, cols[4])
        # ragged edge: leaves breaking the outline, and gaps in the shade
        rim = np.argwhere(S & ~(shift(S, 1, 0) & shift(S, -1, 0) & shift(S, 0, 1) & shift(S, 0, -1)))
        for yy, xx in rim[r.random(len(rim)) < .30]:
            dx, dy = np.sign(xx - x), np.sign(yy - cy)
            c = cols[3] if dx > 0 and dy < 0 else cols[2] if dy < 0 else cols[0]
            p.rect(xx + dx, yy + dy, 2, 1, c)
        for _ in range(int(R * R / 9)):
            a, k = r.uniform(0, 2 * math.pi), r.random() ** .5 * R * .85
            xx, yy = int(x + math.cos(a) * k), int(cy + math.sin(a) * k)
            p.rect(xx, yy, 2, 1, cols[1] if yy < cy else cols[0])
            p.dot(xx + 1, yy + 1, cols[1] if yy < cy else cols[0])

    # distant islets, hazed by the air
    before = p.a.copy()
    island(262, 262, 34, 26, 5, d=.5), tree(258, 262, 15, 3), tree(268, 263, 11, 4)
    island(404, 236, 26, 20, 6, d=.45), tree(404, 236, 12, 5)
    island(300, 296, 20, 14, 7, d=.4)
    new = p.a != before
    p.swap(new, {"g0": "k2", "g1": "k2", "g2": "k3", "g3": "k5", "g4": "k6", "r0": "k2", "r1": "k2", "r2": "k3", "r3": "k4", "r4": "k5", "b0": "k2", "b1": "k3", "b2": "k4"})

    # ---- the large island, left (drawn, then moved over as one piece to keep its waterfall off the icons)
    before = p.a.copy()
    gl = island(122, 214, 196, 112, 12)
    # pond that spills over the edge
    px0, px1 = 142, 186
    wy = int(gl(164)) + 1
    for k in range(5):
        p.rect(px0 + k * 2, wy + k, px1 - px0 - k * 2 + 4, 1, ("k5", "k4", "k3", "k3", "k2")[k])
    p.rect(px0 + 9, wy + 1, 16, 1, "k6"), p.rect(px0 + 20, wy + 3, 9, 1, "k5")
    fxs = range(186, 199)
    for x in fxs:
        L = 96 - abs(x - 192) * 3
        for y in range(wy, wy + L):
            t = (y - wy) / L
            if t > .55 and (B4[y % PH, x] + .02) < (t - .55) / .45:
                continue
            s = (x * 5 + (y // (9 + x % 4))) % 5
            c = "l1" if x in (190, 191, 195) and s < 3 else ("k6", "k5", "k5", "c2", "k4")[s]
            if x in (186, 198):
                c = "k4"
            p.dot(x, y, c)
    p.rect(185, wy - 1, 14, 2, "k6"), p.rect(187, wy - 1, 10, 1, "l1")
    # drifting spray where it thins out
    for x, y, r_ in ((184, 296, 5), (194, 304, 7), (204, 298, 5), (190, 312, 4), (200, 312, 5)):
        p.swap(disc(x, y, r_, r_ * .7), {"k2": "k3", "k3": "k4", "k4": "k5", "k5": "k6", "c0": "c1", "c1": "c2"})
    # cottage
    cx, cy = 74, int(gl(88)) + 2
    p.rect(cx, cy - 19, 34, 20, "l0"), p.rect(cx, cy - 19, 12, 20, "r3"), p.rect(cx + 12, cy - 19, 22, 2, "r4"), p.rect(cx, cy - 1, 34, 2, "r1")
    p.put(poly([(cx - 4, cy - 17), (cx + 6, cy - 34), (cx + 30, cy - 34), (cx + 39, cy - 17)]), "w2")
    p.put(poly([(cx - 4, cy - 17), (cx + 6, cy - 34), (cx + 13, cy - 34), (cx + 11, cy - 17)]), "w1")
    for k in range(4):
        for x in range(cx + 13 - k + (k % 2) * 2, cx + 30 + k * 2, 5):
            p.rect(x, cy - 31 + k * 4, 3, 1, "w1")
    p.rect(cx + 6, cy - 34, 25, 1, "w3"), p.rect(cx - 4, cy - 17, 44, 1, "w0")
    p.rect(cx + 23, cy - 41, 6, 10, "r2"), p.rect(cx + 27, cy - 41, 2, 10, "r4"), p.rect(cx + 22, cy - 42, 8, 2, "r3")
    p.rect(cx + 3, cy - 12, 6, 7, "b0"), p.rect(cx + 4, cy - 11, 4, 5, "k3"), p.rect(cx + 6, cy - 11, 1, 5, "b0")
    p.rect(cx + 15, cy - 13, 7, 14, "b0"), p.rect(cx + 16, cy - 12, 5, 13, "k1"), p.rect(cx + 19, cy - 12, 2, 13, "k2"), p.dot(cx + 20, cy - 6, "l0")
    p.rect(cx + 25, cy - 12, 7, 7, "b0"), p.rect(cx + 26, cy - 11, 5, 5, "k4"), p.rect(cx + 26, cy - 11, 5, 2, "k6"), p.rect(cx + 28, cy - 11, 1, 5, "b0")
    p.rect(cx + 25, cy - 5, 7, 2, "b1")
    for i, x in enumerate(range(cx + 25, cx + 32, 2)):
        p.dot(x, cy - 6, ("w2", "l1", "w3")[i % 3])
    puff = [(26, -45, 1.6), (28, -49, 2.2), (26, -54, 2.8), (29, -60, 3.2), (33, -66, 3.4), (38, -71, 2.8), (43, -74, 2)]
    m = blobs([(cx + a, cy + b, c) for a, b, c in puff])
    p.put(m, "c1"), p.put(m & ~shift(m, -1, 1), "c3")
    # path
    for i in range(14):
        p.rect(cx + 15 + i, cy + 1 + i // 4, 7, 1, "r4" if i % 3 else "l0")
    tree(48, int(gl(48)) + 2, 62, 21)
    tree(126, int(gl(126)) + 1, 40, 22)
    tree(33, int(gl(33)) + 3, 34, 23, ("w0", "w1", "w2", "w3", "l0"))
    # fence, flowers
    for x in range(110, 142, 6):
        y = int(gl(x))
        p.rect(x, y - 5, 1, 6, "l0")
    for x in range(110, 140):
        p.dot(x, int(gl(x)) - 4, "r4"), p.dot(x, int(gl(x)) - 2, "r3")

    moved, D = p.a != before, 17
    after = p.a.copy()
    p.a[:] = before
    p.a[:, :-D][moved[:, D:]] = after[:, D:][moved[:, D:]]

    # ---- the mill island, right and higher
    gr = island(540, 176, 118, 86, 33)
    mx, my = 552, int(gr(552)) + 2
    for k in range(48):  # tapering tower
        hw = 11 - k * .115
        a, b = int(mx - hw), int(mx + hw)
        p.rect(a, my - k, b - a, 1, "l0"), p.rect(a, my - k, int((b - a) * .42), 1, "r3"), p.rect(a + int((b - a) * .42), my - k, 3, 1, "r4"), p.rect(b - 1, my - k, 1, 1, "l1")
        if k % 9 == 4:
            p.rect(a + 3 + k % 5, my - k, 4, 1, "r2")
    for k in range(13):  # cap
        hw = int(8.5 * (1 - (k / 13) ** 2) ** .5)
        p.rect(mx - hw, my - 48 - k, 2 * hw, 1, "w1"), p.rect(mx, my - 48 - k, hw, 1, "w2")
        if k > 1:
            p.rect(mx + hw - 3, my - 48 - k, 2, 1, "w3")
    p.rect(mx - 9, my - 48, 19, 1, "w0")
    p.rect(mx - 1, my - 11, 7, 13, "b0"), p.rect(mx, my - 10, 5, 12, "b1"), p.rect(mx + 3, my - 10, 2, 12, "b2")
    for yy in (24, 36):
        p.rect(mx - 1, my - yy, 5, 6, "b0"), p.rect(mx, my - yy + 1, 3, 4, "k3"), p.rect(mx, my - yy + 1, 3, 1, "k5")
    hx, hy = mx - 2, my - 50
    for a in (.42, .42 + math.pi / 2, .42 + math.pi, .42 + 1.5 * math.pi):  # sails
        ux, uy = math.cos(a), math.sin(a)
        nx, ny = -uy, ux
        cloth = poly([(hx + ux * 7, hy + uy * 7), (hx + ux * 36, hy + uy * 36), (hx + ux * 36 + nx * 8, hy + uy * 36 + ny * 8), (hx + ux * 7 + nx * 7, hy + uy * 7 + ny * 7)])
        p.put(cloth, "c3")
        p.put(cloth & ~shift(cloth, int(round(nx * -2)), int(round(ny * -2))), "c1")
        for k in range(11, 36, 6):
            p.line(hx + ux * k, hy + uy * k, hx + ux * k + nx * 7, hy + uy * k + ny * 7, "c1")
        p.line(hx, hy, hx + ux * 37, hy + uy * 37, "b0", 2)
    p.put(disc(hx, hy, 2.6), "b1"), p.dot(hx, hy, "b2")
    tree(514, int(gr(514)) + 2, 40, 31)
    tree(582, int(gr(582)) + 2, 30, 32)
    for x, w in ((526, 7), (572, 6), (531, 5)):  # hay
        y = int(gr(x)) + 1
        for k in range(6):
            hw = w * (1 - (k / 6) ** 2) ** .5
            p.rect(x - hw, y - k, 2 * hw, 1, "w3"), p.rect(x + hw * .2, y - k, hw * .7, 1, "l0")
    # small companions
    island(481, 250, 40, 34, 41, d=.7), tree(477, 251, 22, 42), tree(490, 251, 15, 43, ("w0", "w1", "w2", "w3", "l0"))

    # ---- near cloud across the foot, and wisps in front of the rock
    cumulus(p, -80, 210, 364, 62, ("c0", "c1", "c2", "c3"), 51, 1, 3, 7, False)
    cumulus(p, 420, 720, 364, 70, ("c0", "c1", "c2", "c3"), 52, 1, 3, 7, False)
    cumulus(p, 170, 470, 366, 36, ("c0", "c1", "c2", "c3"), 53, 1, 2, 9, False)

    # birds
    for x, y, s in ((228, 128, 0), (238, 122, 1), (247, 130, 0), (222, 118, 1), (472, 118, 0), (462, 113, 1)):
        p.sprite(x, y, (("##...##", "..#.#..", "...#...") if s else (".......", ".##.##.", "#..#..#")), {"#": "l1"})
    p.save("isles")


def dunes():
    """Desert ridges under a low sun, with a small caravan for scale."""
    w, h = size()
    n1, n2, n3 = Noise(11), Noise(12), Noise(13)

    def ridge(X, Z, L, tilt, warp, seed):
        n = (n1, n2)[seed % 2]
        ph = Z / L + X * tilt / L + warp * n(X / (L * 1.9) + seed * 5.1, Z / (L * 2.6)) \
            + .07 * n(X / (L * .6), Z / (L * .8) + seed)
        t = ph - np.floor(ph)
        a = .74
        u = np.clip(t / a, 0, 1)
        up = u * u * (2.1 - 1.1 * u)
        v = np.clip((t - a) / (1 - a), 0, 1)
        return np.where(t < a, up, (1 - v) ** 1.25)

    def ground(X, Z):
        amp = .55 + .75 * n2(X / 60 + 3, Z / 75)
        big = ridge(X, Z, 46, .62, .95, 0) * 7.5 * np.clip(amp, .12, 1.3)
        mid = ridge(X + 40, Z, 17, -.35, .8, 1) * 1.3 * np.exp(-(Z / 170) ** 2) * np.clip(.5 + n1(X / 30, Z / 30), 0, 1)
        return big + mid + n3(X / 90, Z / 120) * 7

    horizon, focal = h * .60, h * 1.35
    g = Ground(ground, w, h, horizon, focal, 15.5, 14, 900, int(5600 * max(SCALE, .5)))
    x, y = grid()
    sx, sy, sr = 1.40, .455, .118

    # sky
    t = np.clip(y / .66, 0, 1)[..., None]
    sky = mix(rgb("#4a1d33"), rgb("#8f3438"), smooth(0, .5, t))
    sky = mix(sky, rgb("#cf5f3c"), smooth(.38, .86, t))
    sky = mix(sky, rgb("#eb9250"), smooth(.74, 1.02, t))
    ds = np.hypot(x - sx, y - sy)
    sky = sky + (np.exp(-np.maximum(ds - sr, 0) / .20) * .20)[..., None] * np.array([1, .62, .30], F)
    sun = smooth(sr + 1 / h, sr - 1 / h, ds)[..., None]
    face = mix(rgb("#ffdf9e"), rgb("#ffb35e"), smooth(sy - sr, sy + sr, y)[..., None])
    sky = mix(sky, face, sun)
    img = sky

    L = np.array([.80, .34, .46], F)
    L /= np.linalg.norm(L)
    for r0 in range(0, h, 270):
        r1 = min(h, r0 + 270)
        Z = g.Z[r0:r1]
        ok = np.isfinite(Z)
        if not ok.any():
            continue
        z = np.where(ok, Z * .997, 1000).astype(F)  # a hair nearer, so crests don't show their far side
        X = g.u[None] * z
        e = np.maximum(z * .0009, .01)
        h0 = ground(X, z)
        dx = (ground(X + e, z) - h0) / e
        dz = (ground(X, z + e) - h0) / e
        # wind ripples, fading with distance before they get finer than a pixel
        rp = X * .8 + z * 1.0 + 1.6 * n3(X / 3.2, z / 3.2) + .3 * dx
        rip = np.sin(rp * 7.5) * np.exp(-(z / 46) ** 2) * .10
        inv = 1 / np.sqrt(dx * dx + dz * dz + 1)
        lam = (-dx * L[0] + L[1] - dz * L[2]) * inv
        lam = lam + rip * np.clip(lam + .35, 0, 1)
        # shadows of other crests are soft, so a quarter of the points is enough
        q = np.s_[::4, ::4]
        xq, zq, hq = X[q], z[q], h0[q]
        sh = np.zeros_like(zq)
        for k in (1.2, 2.6, 4.5, 7.5, 12, 18):
            hh = ground(xq + L[0] * k * 1.6, zq + L[2] * k * 1.6)
            sh = np.maximum(sh, np.clip((hh - hq - L[1] * k * 1.6) / (.10 + .05 * k), 0, 1))
        sh = np.asarray(Image.fromarray(sh, "F").resize((z.shape[1], z.shape[0]), Image.BILINEAR))
        li = smooth(-.10, .85, lam) * (1 - sh * .85)
        c = mix(rgb("#3a1530"), rgb("#7c2c37"), smooth(0, .28, li)[..., None])
        c = mix(c, rgb("#d3673c"), smooth(.22, .62, li)[..., None])
        c = mix(c, rgb("#ffb765"), smooth(.58, 1.0, li)[..., None])
        far = (1 - np.exp(-np.maximum(z - 40, 0) / 170))[..., None]
        haze = mix(rgb("#d9743f"), rgb("#f3a65c"), np.exp(-np.abs(x[r0:r1] - sx) / .35)[..., None])
        c = mix(c, haze, far * .88)
        img[r0:r1] = np.where(ok[..., None], c, img[r0:r1])
    img = g.soften(img)
    caravan(img, g)
    v = smooth(1.25, .55, np.hypot((x - .889) * .8, y - .45))[..., None]
    img = img * (.80 + .20 * v)
    img = img * (1 - .13 * np.exp(-((x - .889) / .55) ** 2 - ((y - .61) / .15) ** 2))[..., None]  # quieter behind the icons
    img += grain(5, 1.6 * max(SCALE, .4), .006)[..., None]
    save_big("dunes", img, 90)


CAMEL = ((6, 52), (13, 43), (25, 39), (35, 31), (45, 19), (53, 15), (61, 20), (69, 33), (79, 41), (88, 44), (94, 40),
         (98, 28), (100, 14), (104, 7), (111, 5), (119, 9), (124, 13), (122, 17), (112, 18), (108, 22), (107, 36),
         (102, 52), (93, 64), (85, 70), (85, 90), (88, 118), (82, 118), (79, 92), (76, 74), (72, 90), (71, 118),
         (65, 118), (67, 90), (65, 73), (50, 75), (34, 70), (30, 80), (31, 94), (36, 118), (30, 118), (24, 95),
         (20, 82), (16, 96), (13, 118), (7, 118), (10, 94), (10, 76), (7, 66), (4, 80), (2, 80), (3, 62))
PERSON = ((8, 118), (10, 84), (6, 64), (9, 48), (15, 42), (13, 34), (16, 27), (22, 27), (25, 34), (23, 42), (29, 50),
          (32, 70), (30, 90), (34, 118), (25, 118), (21, 94), (16, 118))


def caravan(img, g):
    """Three camels and their driver, small on a crest under the sun."""
    w, h = size()
    s = 4
    x0, x1, y0, y1 = int(w * .78), int(w * .96), int(h * .62), int(h * .80)
    near = g.Z[y0:y1, x0:x1] < CARAVAN_Z
    crest = near.argmax(0).astype(F)
    n = max(3, int(h * .012)) | 1
    crest = np.convolve(np.pad(crest, n // 2, "edge"), np.ones(n) / n, "valid")
    im = Image.new("L", ((x1 - x0) * s, (y1 - y0) * s))
    dr = ImageDraw.Draw(im)
    shade = Image.new("L", im.size)
    ds = ImageDraw.Draw(shade)
    for at, shape, k in ((.815, CAMEL, 1), (.842, CAMEL, .94), (.869, CAMEL, 1), (.889, PERSON, .78)):
        px, u = w * at - x0, h * .040 * k / 118
        pts = []
        for a, b in shape:
            q = px + (a - 60) * u
            pts.append((q * s, (np.interp(q, np.arange(x1 - x0), crest) + (b - 115) * u) * s))
        dr.polygon(pts, fill=255)
        ds.polygon([((q / s - (115 - b) * u * .75) * s, (np.interp(q / s, np.arange(x1 - x0), crest) + (115 - b) * u * .42) * s)
                    for (q, _), (_, b) in zip(pts, shape)], fill=255)
    m = np.asarray(shade.resize((x1 - x0, y1 - y0), Image.BOX)).astype(F)[..., None] / 255
    img[y0:y1, x0:x1] = mix(img[y0:y1, x0:x1], rgb("#451a31"), m * .38)
    m = np.asarray(im.resize((x1 - x0, y1 - y0), Image.BOX)).astype(F)[..., None] / 255
    img[y0:y1, x0:x1] = mix(img[y0:y1, x0:x1], rgb("#451a31"), m)


CARAVAN_Z = 95.0


def silk():
    """Draped satin: a height field folded over on itself, lit by a warm lamp and a cool window."""
    w, h = size()
    x, y = grid()
    n1, n2, n3, n4 = Noise(244), Noise(245), Noise(246), Noise(247)
    # the cloth is pulled about twice before the folds are laid in
    ax, ay = n1(x * .80 + 1, y * .80), n2(x * .80, y * .80 + 4)
    px, py = x + .52 * ax, y + .52 * ay
    bx, by = n3(px * 1.15 + 7, py * 1.15), n4(px * 1.15, py * 1.15 + 2)
    qx, qy = px + .30 * bx, py + .30 * by
    s = qx * .62 + qy * 1.05
    calm = np.exp(-(((x - .889) / .62) ** 2 + ((y - .40) / .36) ** 2) ** 1.5)  # quieter behind the clock and icons

    def fold(v, k):  # rounded top, tighter valley
        c = .5 + .5 * np.cos(v * 2 * np.pi)
        return c ** k
    z = .150 * fold(s * 1.75 + .25 * bx, .85) + .060 * fold(s * 4.1 + 1.2 * by + .3, .8) * (1 - .75 * calm) \
        + .014 * fold(s * 8.7 + 2.0 * bx, .9) * (1 - .92 * calm) * np.clip(.4 + 1.4 * n1(qx * 2, qy * 2), 0, 1)
    z = z * (1 - .45 * calm)
    gy, gx = np.gradient(z, 1 / h)
    k = 1 / np.sqrt(gx * gx + gy * gy + 1)
    nx, ny, nz = -gx * k, -gy * k, k

    def lamp(lx, ly, lz):
        l = math.sqrt(lx * lx + ly * ly + lz * lz)
        return lx / l, ly / l, lz / l
    a = lamp(-.62, -.70, .62)
    b = lamp(.85, .35, .45)
    dif = np.clip(nx * a[0] + ny * a[1] + nz * a[2], 0, 1)
    H = lamp(a[0], a[1], a[2] + 1)
    sp = np.clip(nx * H[0] + ny * H[1] + nz * H[2], 0, 1)
    H2 = lamp(b[0], b[1], b[2] + 1)
    sp2 = np.clip(nx * H2[0] + ny * H2[1] + nz * H2[2], 0, 1)
    hollow = np.clip((blur(z, .045) - z) / .06, 0, 1)
    t = np.clip(dif * .92 + .06 + .10 * nz - hollow * .34, 0, 1)
    c = mix(rgb("#260a26"), rgb("#6d1f42"), smooth(.0, .44, t)[..., None])
    c = mix(c, rgb("#b84a5a"), smooth(.36, .72, t)[..., None])
    c = mix(c, rgb("#e88f78"), smooth(.70, 1.0, t)[..., None])
    c = c + ((sp ** 26) * .42)[..., None] * rgb("#ffd9b0") + ((sp ** 120) * .22)[..., None] * rgb("#fff3e0")
    c = c + ((sp2 ** 22) * .26)[..., None] * rgb("#8f6cf0")
    c = c * (1 - .50 * calm)[..., None]
    c = c * (1 - .22 * smooth(.7, 1.2, np.hypot((x - .889) * .8, y - .5)))[..., None]
    c = c + grain(8, 1.8 * max(SCALE, .4), .006)[..., None]
    save_big("silk", c, 90)


def paper():
    """Sheets of cut paper, one behind another, opening onto a night valley with a deer in it."""
    w, h = size()
    x, y = grid()
    q = np.random.default_rng(91)
    n1, n2 = Noise(91), Noise(92)
    # paper grain: long faint fibres and a soft mottle
    fib = n1.fbm(x * 260, y * 90, 2) * .5 + n2.fbm(x * 70, y * 210, 2) * .5
    mott = n2.fbm(x * 9, y * 9, 3)
    img = np.empty((h, w, 3), F)
    img[:] = rgb("#101f3a")
    t = smooth(.02, .75, y)[..., None]
    img = mix(rgb("#0d1a33"), rgb("#1b3558"), t)
    img *= (1 + fib * .035 + mott * .03)[..., None]

    def lay(shape, col, lift, tint=0.0):
        """Glue a sheet on: its shadow first, then the sheet with a lit cut edge."""
        nonlocal img
        m = shape.mask()
        dx, dy = int(lift * .55 * h), int(lift * h)
        s = np.roll(np.roll(m, dy, 0), dx, 1)
        s[:dy] = m[:dy]
        sh = blur(s, lift * .62) * .50 + blur(m, lift * 2.6) * .26
        img *= (1 - np.clip(sh, 0, .75))[..., None]
        c = np.broadcast_to(rgb(col), img.shape).copy()
        c *= (1 + fib * .045 + mott * .035 + (y - .5) * tint)[..., None]
        e = max(1, int(round(.0011 * h)))
        rim = np.clip(m - np.roll(np.roll(m, e, 0), e, 1), 0, 1)
        c += (rim * .16)[..., None]
        img = img * (1 - m[..., None]) + c * m[..., None]

    def opening(k, rx, ry, cy, wob, bottom=None):
        """A sheet with an uneven hole in it. bottom(x) lifts the lower lip into hills."""
        s = Shape()
        s.d.rectangle((0, 0, s.im.size[0], s.im.size[1]), fill=255)
        a = np.linspace(0, 2 * np.pi, 720, endpoint=False)
        ca, sa = np.cos(a), np.sin(a)
        p = 2.6
        r = (np.abs(ca / rx) ** p + np.abs(sa / ry) ** p) ** (-1 / p)
        r = r * (1 + wob * (n1(ca * 1.3 + k * 3.1, sa * 1.3) + .35 * n2(ca * 3.4 + k, sa * 3.4 + 5)))
        px, py = .889 + ca * r, cy + sa * r
        if bottom:
            b = bottom(px)
            py = np.where(py > b, b, py)
        s.poly(list(zip(px, py)), 0)
        return s

    def fir(s, x0, y0, hh, ww=.40, v=255):
        pts, n = [], 6
        for i in range(n):
            u0, u1 = i / n, (i + 1) / n
            a, b = hh * ww / 2 * (u0 * .62), hh * ww / 2 * (.22 + .78 * u1)
            pts += [(a, y0 - hh * (1 - u0) + (.0 if i else 0)), (b, y0 - hh * (1 - u1) * .94 - hh * .02 * (i < n - 1))]
        s.poly([(x0 + a, b) for a, b in pts] + [(x0 - a, b) for a, b in pts[::-1]], v)
        s.poly([(x0 - hh * .025, y0 - hh * .05), (x0 + hh * .025, y0 - hh * .05), (x0 + hh * .03, y0 + hh * .12), (x0 - hh * .03, y0 + hh * .12)], v)

    def leafy(s, x0, y0, ang, L, bend, n, lw, v=255, fat=.30):
        """A frond: a curved stem with paired leaves."""
        pts, a, px, py = [], ang, x0, y0
        steps = 60
        for i in range(steps + 1):
            pts.append((px, py, a))
            a += bend / steps
            px += math.cos(a) * L / steps
            py += math.sin(a) * L / steps
        s.line([(p[0], p[1]) for p in pts], lw, v)
        for i in range(n):
            u = .10 + .88 * i / (n - 1)
            px, py, a = pts[int(u * steps)]
            ll = L * .30 * math.sin(math.pi * (.16 + .80 * u)) ** .8
            for sd in (-1, 1) if i < n - 1 else (0,):
                b = a + sd * (1.02 - .38 * u)
                ex, ey = math.cos(b), math.sin(b)
                e = np.linspace(0, 1, 14)
                ww = np.sin(np.pi * e ** .82) * ll * fat * .5
                bow = np.sin(np.pi * e) * ll * .07 * sd
                xs, ys = px + ex * e * ll - ey * bow, py + ey * e * ll + ex * bow
                s.poly(list(zip(xs - ey * ww, ys + ex * ww)) + list(zip(xs + ey * ww, ys - ex * ww))[::-1], v)

    def deer(s, x0, y0, k, f=1, stag=True):
        """A standing deer seen from the side; feet at x0, y0."""
        P = lambda pts: s.poly([(x0 + f * a * k, y0 - b * k) for a, b in pts])
        P(((-34, 57), (-31, 63), (-24, 66), (-10, 65), (4, 65), (14, 68), (21, 75), (26, 86), (30, 97), (35, 103), (42, 103), (49, 99), (56, 94), (56, 91),
           (48, 89), (42, 88), (39, 80), (36, 68), (32, 58), (26, 48), (18, 43), (4, 42), (-8, 45), (-16, 46), (-26, 46), (-33, 50)))
        P(((35, 102), (27, 110), (24, 107), (29, 98)))
        P(((-29, 65), (-36, 61), (-39, 53), (-36, 51), (-32, 57), (-28, 58)))
        P(((28, 54), (26, 42), (24, 30), (25, 15), (25, 0), (20, 0), (20, 15), (19, 30), (16, 44)))                       # fore legs
        P(((20, 50), (14, 40), (12, 30), (8, 15), (7, 0), (3, 0), (3, 16), (6, 30), (7, 46)))
        P(((-34, 58), (-18, 52), (-21, 40), (-28, 30), (-27, 15), (-26, 0), (-31, 0), (-32, 15), (-33, 30), (-33, 38), (-36, 48)))   # hind legs
        P(((-24, 54), (-10, 50), (-13, 39), (-19, 30), (-17, 15), (-15, 0), (-19, 0), (-22, 15), (-23, 30), (-22, 40)))
        for g in (((38, 101), (36, 111), (29, 120), (27, 132)), ((35, 112), (39, 121), (38, 130)), ((30, 119), (23, 124), (20, 131)),
                  ((41, 101), (44, 110), (52, 117), (57, 128)), ((45, 111), (44, 120), (48, 129)), ((52, 117), (59, 119), (64, 126))) if stag else ():
            s.line([(x0 + f * a * k, y0 - b * k) for a, b in g], 2.0 * k)

    # what hangs in the sky
    s = Shape()
    s.disc(1.300, .255, .052)
    lay(s, "#f6e6bd", .010)
    s = Shape()
    for a, b, r in ((1.283, .243, .011), (1.316, .268, .015), (1.297, .282, .006), (1.313, .235, .006)):
        s.disc(a, b, r)
    m = s.mask()[..., None]
    img = mix(img, img * rgb("#e6cf9f") * 1.02, m)
    s = Shape()
    for a, b, r in ((.50, .24, .011), (.585, .165, .006), (.64, .30, .005), (1.18, .145, .007), (1.215, .35, .005), (.50, .40, .006), (1.335, .42, .007), (.76, .115, .005), (1.03, .10, .006), (.455, .535, .005)):
        s.poly([(a + math.cos(t_ * math.pi / 4 - math.pi / 2) * (r if t_ % 2 == 0 else r * .28), b + math.sin(t_ * math.pi / 4 - math.pi / 2) * (r if t_ % 2 == 0 else r * .28)) for t_ in range(8)])
    lay(s, "#f2c14e", .003)

    # 1: far mountains
    peaks = ((.30, .60), (.42, .705), (.52, .625), (.60, .71), (.70, .735), (.82, .70), (.93, .755), (1.05, .712), (1.15, .745), (1.25, .64), (1.35, .72), (1.46, .60), (1.6, .7))
    mx, my = np.array(peaks).T
    lay(opening(1, .545, .385, .425, .14, lambda v: np.interp(v, mx, my)), "#1c4059", .016)
    # 2: hills with small firs
    b2 = lambda v: .775 + .022 * np.sin(v * 5.2 + .6) + .012 * np.sin(v * 11)
    s = opening(2, .605, .420, .435, .15, b2)
    for v in np.arange(.36, 1.44, .0165):
        v = v + q.uniform(-.006, .006)
        hh = q.uniform(.030, .062) * (1.1 - .5 * math.exp(-((v - .889) / .16) ** 2))
        fir(s, v, float(b2(v)) + .004, hh)
    lay(s, "#1f5d68", .017)
    # 3: larger firs, a cabin
    b3 = lambda v: .845 - .035 * np.sin(v * 4.4 + .9) + .010 * np.sin(v * 13 + 1)
    s = opening(3, .670, .455, .445, .16, b3)
    for v, hh in ((.30, .15), (.345, .19), (.392, .13), (.43, .165), (.475, .10), (.51, .075), (1.255, .085), (1.295, .13), (1.335, .175), (1.385, .14), (1.425, .20), (1.47, .15)):
        fir(s, v, float(b3(v)) + .026, hh, .44)
    cx, cy = 1.165, float(b3(1.165)) + .006
    s.poly([(cx - .032, cy), (cx - .032, cy - .034), (cx - .040, cy - .034), (cx, cy - .068), (cx + .040, cy - .034), (cx + .032, cy - .034), (cx + .032, cy)])
    s.poly([(cx + .014, cy - .050), (cx + .014, cy - .078), (cx + .024, cy - .078), (cx + .024, cy - .045)])
    for a in (-.016, .010):
        s.d.rectangle([v * s.k for v in (cx + a - .006, cy - .028, cx + a + .006, cy - .013)], fill=0)
    lay(s, "#35837c", .019)
    # warm windows, seen through the holes
    s = Shape()
    for a in (-.016, .010):
        s.d.rectangle([v * s.k for v in (cx + a - .0058, cy - .0278, cx + a + .0058, cy - .0132)], fill=255)
    m = s.mask()[..., None]
    img = mix(img, rgb("#f7c65f"), m)
    # 4: the deer's hill
    b4 = lambda v: .905 - .050 * np.exp(-((v - .60) / .16) ** 2) + .012 * np.sin(v * 7) - .02 * np.exp(-((v - 1.3) / .12) ** 2)
    s = opening(4, .735, .490, .455, .17, b4)
    deer(s, .605, float(b4(.605)) + .003, .00098, 1)
    deer(s, .705, float(b4(.705)) + .003, .00074, -1, False)
    for v in np.arange(.2, 1.6, .012):
        v += q.uniform(-.005, .005)
        g = q.uniform(.008, .022)
        s.poly([(v - .0022, float(b4(v)) + .004), (v + q.uniform(-.006, .006), float(b4(v)) - g), (v + .0022, float(b4(v)) + .004)])
    lay(s, "#86b48c", .020)
    # 5 to 7: the nearest sheets, with leaves
    b5 = lambda v: .955 + .012 * np.sin(v * 6 + 2)
    s = opening(5, .795, .525, .460, .18, b5)
    for a in ((.115, .80, -1.15, .30, .7, 9), (1.665, .78, -1.95, .33, -.7, 9), (.10, .36, -.35, .20, .8, 7), (1.68, .33, 3.5, .22, -.8, 7), (.40, .99, -1.2, .16, .5, 7), (1.36, .99, -1.9, .17, -.5, 7)):
        leafy(s, *a, .0042)
    lay(s, "#efdcaa", .022)
    s = opening(6, .855, .585, .470, .16)
    for a in ((.02, .99, -1.05, .40, .55, 10), (1.75, 1.0, -2.1, .40, -.55, 10), (.0, .60, -.62, .24, .9, 8), (1.78, .58, 3.72, .25, -.9, 8), (.26, 1.02, -1.35, .20, .6, 7), (1.53, 1.02, -1.75, .20, -.6, 7), (.02, .06, .55, .22, -.7, 7), (1.76, .05, 2.6, .24, .7, 7)):
        leafy(s, *a, .005, fat=.36)
    lay(s, "#f0a560", .024)
    s = opening(7, .945, .680, .480, .13)
    for a in ((-.02, .86, -.55, .25, .5, 7), (1.80, .84, 3.7, .26, -.5, 7), (.10, 1.04, -1.0, .26, .5, 8), (1.66, 1.04, -2.15, .27, -.5, 8), (-.02, .22, .35, .17, -.6, 6), (1.80, .24, 2.8, .17, .6, 6)):
        leafy(s, *a, .006, fat=.46)
    lay(s, "#dd6549", .026)
    save_big("paper", img, 90)


def chart():
    """An invented star chart: an engraved dial rising from the foot of the page, and constellations either side."""
    w, h = size()
    x, y = grid()
    n1 = Noise(61)
    q = np.random.default_rng(61)
    cx, cy = .889, 1.16
    d = np.hypot(x - cx, y - cy)
    img = mix(rgb("#0a1430"), rgb("#14264d"), smooth(1.25, .25, d)[..., None])
    img = img + (np.clip(n1.fbm(x * 1.7, y * 1.7, 4), -.3, .7) * .035)[..., None] * rgb("#6f8fd6")
    # the milky band, only as a slight lift
    b = (x - .15) * .42 - (y - .28)
    mw = np.exp(-(b / .15) ** 2) * (.6 + .8 * n1.fbm(x * 4, y * 4, 4))
    img = img + (np.clip(mw, 0, 1) * .05)[..., None] * rgb("#9fb4ea")
    gold, pale = rgb("#f2c14e"), rgb("#dfe7fb")

    def ink(s, col, a):
        at_, m = s.part()
        img[at_] += (col - img[at_]) * m[..., None] * a

    def at(r, a):
        return cx + r * math.sin(a), cy - r * math.cos(a)

    def arc(s, r, a0, a1, lw):
        s.line([at(r, a) for a in np.linspace(a0, a1, 500)], lw)
    F1, F2, F3 = .0010, .0016, .0026

    # ---- filled bands of the dial, slightly lifted off the page
    for r0, r1, k in ((.0, .245, .10), (.275, .345, .16), (.345, .440, .07), (.62, .665, .06)):
        m = (smooth(r0 - .0006, r0 + .0006, d) * smooth(r1 + .0006, r1 - .0006, d))[..., None]
        img = img + m * k * rgb("#3c5fae")
    s = Shape()
    for r, lw in ((.245, F3), (.275, F2), (.345, F2), (.440, F3), (.447, F1), (.62, F2), (.665, F2)):
        arc(s, r, -math.pi / 2, math.pi / 2, lw)
    # degree marks
    for i in range(-180, 181):
        a = i * math.pi / 360
        l = .016 if i % 10 == 0 else .010 if i % 5 == 0 else .006
        s.line([at(.440, a), at(.440 - l, a)], F1 if i % 10 else F2)
    for i in range(-60, 61):
        a = i * math.pi / 120
        s.line([at(.62, a), at(.62 + (.045 if i % 5 == 0 else .012), a)], F1)
    ink(s, gold, .80)
    s = Shape()
    for r in (.80, .985):
        arc(s, r, -math.pi / 2, math.pi / 2, F1)
    for i in range(-18, 19):  # spokes, fading out above the dial
        a = i * math.pi / 36
        s.line([at(.447, a), at(.62, a)], F1)
    m = s.mask()[..., None] * .26
    img = img + (rgb("#9db4ec") - img) * m
    s = Shape()  # hours round the outer circle as beads
    for i in range(-24, 25):
        a = i * math.pi / 48
        s.disc(*at(.80, a), .0030 if i % 4 == 0 else .0015)
        if i % 4 == 0:
            s.disc(*at(.985, a + math.pi / 96), .0024)
    ink(s, gold, .55)

    # ---- the moon's phases along the inner band
    for i in range(-4, 5):
        a = i * .285
        px, py = at(.310, a)
        r = .0235
        s = Shape()
        s.disc(px, py, r)
        ink(s, rgb("#1b3264"), 1)
        ph = i / 4  # -1 new, 0 full, 1 new
        t = np.linspace(-math.pi / 2, math.pi / 2, 60)
        k = 1 - 2 * abs(ph)
        lit = 1 if ph <= 0 else -1
        edge = [(lit * r * math.cos(v), r * math.sin(v)) for v in t]
        inner = [(-lit * k * r * math.cos(v), r * math.sin(v)) for v in t]
        s = Shape()
        ca, sa = math.cos(a), math.sin(a)
        if abs(ph) < 1:
            s.poly([(px + u * ca - v * sa, py + u * sa + v * ca) for u, v in edge + inner[::-1]])
            ink(s, rgb("#ffe9b0"), 1)
        s = Shape()
        s.line([(px + r * math.cos(v), py + r * math.sin(v)) for v in np.linspace(0, 2 * math.pi, 80)], F1)
        ink(s, gold, .9)
    # rays of the half sun at the centre
    s = Shape()
    for i in range(-12, 13):
        a = i * math.pi / 24
        r1 = .225 if i % 2 == 0 else .198
        wd = .040 if i % 2 == 0 else .030
        s.poly([at(.165, a - wd), at(r1, a), at(.165, a + wd)])
    s.disc(cx, cy, .155)
    ink(s, gold, .92)

    # ---- planets riding the outer circles
    for r, a, sz, c, ring in ((.80, -.66, .0135, "#e58b5b", 0), (.80, .50, .0100, "#9fd0d8", 0), (.985, -.80, .0165, "#e8c98a", 1), (.985, .655, .0125, "#7fa6e8", 0), (.62, -.55, .0085, "#f2c14e", 0), (.62, .98, .0105, "#d8dff2", 0)):
        px, py = at(r, a)
        s = Shape()
        s.disc(px, py, sz * 1.75)
        ink(s, rgb("#101d40"), 1)
        s = Shape()
        s.disc(px, py, sz)
        o, m = s.part()
        sh = np.clip(.72 - ((x[o] - px) + (y[o] - py)) / sz * .34, .25, 1.1)[..., None]
        img[o] = img[o] * (1 - m[..., None]) + rgb(c) * sh * m[..., None]
        s = Shape()
        if ring:
            e = np.linspace(0, 2 * math.pi, 120)
            s.line([(px + math.cos(v) * sz * 1.95 * .94 - math.sin(v) * sz * .52 * .34, py + math.cos(v) * sz * 1.95 * .34 + math.sin(v) * sz * .52 * .94) for v in e if not (math.sin(v) < -.05 and abs(math.cos(v)) < .5)], F2)
        else:
            s.line([(px + math.cos(v) * sz * 1.75, py + math.sin(v) * sz * 1.75) for v in np.linspace(0, 2 * math.pi, 90)], F1)
        ink(s, gold, .85)

    # ---- stars
    def spark(px, py, r, col, a=1.0):
        """Four long points and four short."""
        s = Shape()
        for k in range(4):
            t = k * math.pi / 2
            for tt, l, wd in ((t, r, .13), (t + math.pi / 4, r * .45, .16)):
                s.poly([(px + math.cos(tt) * l, py + math.sin(tt) * l), (px + math.cos(tt + math.pi / 2) * l * wd, py + math.sin(tt + math.pi / 2) * l * wd), (px - math.cos(tt) * l * .1, py - math.sin(tt) * l * .1), (px - math.cos(tt + math.pi / 2) * l * wd, py - math.sin(tt + math.pi / 2) * l * wd)])
        R = r * 5
        o = np.s_[max(0, int((py - R) * h)):int((py + R) * h), max(0, int((px - R) * h)):int((px + R) * h)]
        dd = np.hypot(x[o] - px, y[o] - py)
        img[o] += (np.exp(-dd / (r * .55)) * smooth(R, R * .5, dd) * .20 * a)[..., None] * col
        ink(s, col, a)
    s, s2 = Shape(), Shape()
    for _ in range(620):
        a, b = q.uniform(0, 1.778), q.uniform(0, 1) ** 1.1
        if math.hypot(a - cx, b - cy) < .68:
            continue
        inm = math.exp(-((((a - .15) * .42 - (b - .28)) / .15) ** 2))
        if q.random() > .45 + .55 * inm:
            continue
        (s if q.random() < .7 else s2).disc(a, b, q.uniform(.0005, .0013))
    ink(s, pale, .55)
    ink(s2, gold, .60)

    figures = (  # made-up constellations: points, then which are joined
        (((.135, .300), (.205, .245), (.270, .275), (.330, .215), (.385, .165), (.300, .345), (.255, .410), (.175, .395)), ((0, 1), (1, 2), (2, 3), (3, 4), (2, 5), (5, 6), (6, 7), (7, 0)), (4, 2)),
        (((.150, .560), (.215, .610), (.290, .590), (.335, .645), (.265, .690)), ((0, 1), (1, 2), (2, 3), (3, 4), (4, 1)), (2,)),
        (((1.395, .150), (1.455, .215), (1.530, .200), (1.600, .255), (1.575, .335), (1.490, .320), (1.655, .180)), ((0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 1), (3, 6)), (3, 0)),
        (((1.440, .520), (1.500, .470), (1.565, .500), (1.630, .460), (1.560, .585), (1.545, .660)), ((0, 1), (1, 2), (2, 3), (2, 4), (4, 5)), (2,)),
        (((.520, .085), (.590, .060), (.665, .100), (.745, .075)), ((0, 1), (1, 2), (2, 3)), ()),
        (((1.060, .070), (1.130, .095), (1.200, .060), (1.265, .105)), ((0, 1), (1, 2), (2, 3)), ()),
    )
    s, dots, rings = Shape(), Shape(), Shape()
    for P, J, big in figures:
        for a, b in J:
            (x0, y0), (x1, y1) = P[a], P[b]
            l = math.hypot(x1 - x0, y1 - y0)
            g = .013 / l
            s.line([(x0 + (x1 - x0) * g, y0 + (y1 - y0) * g), (x1 - (x1 - x0) * g, y1 - (y1 - y0) * g)], F1)
        for i, (a, b) in enumerate(P):
            if i not in big:
                dots.disc(a, b, .0034 if i % 2 else .0042)
                rings.line([(a + math.cos(v) * .0078, b + math.sin(v) * .0078) for v in np.linspace(0, 2 * math.pi, 50)], .0008)
    ink(s, rgb("#a9bdf0"), .60)
    ink(rings, gold, .55)
    ink(dots, rgb("#fff3d0"), 1)
    for P, J, big in figures:
        for i in big:
            spark(*P[i], .024, rgb("#ffe3a0"))
    for px, py, r in ((.075, .150, .013), (.440, .390, .010), (1.700, .400, .013), (1.340, .345, .010), (.060, .455, .010), (1.700, .075, .012)):
        spark(px, py, r, rgb("#ffd98a"), .9)
    img = img + grain(10, 1.8 * max(SCALE, .4), .004)[..., None]
    save_big("chart", img, 90)


ORDER = 'black city lake lighthouse camp isles dunes silk paper chart'.split()


def main():
    global OUT, SCALE
    args = sys.argv[1:]
    if "--out" in args:
        i = args.index("--out")
        OUT = args[i + 1]
        del args[i:i + 2]
    if "--small" in args:
        args.remove("--small")
        SCALE = .25
    bad = [a for a in args if a not in PICTURES]
    if bad:
        sys.exit("No picture called " + ", ".join(bad) + ". There are: " + ", ".join(PICTURES))
    os.makedirs(OUT, exist_ok=True)
    for name in args or PICTURES:
        PICTURES[name]()
        f = [n for n in (name + ".png", name + ".webp") if os.path.exists(os.path.join(OUT, n))][0]
        print(f"{name}: {os.path.getsize(os.path.join(OUT, f)) / 1024:.0f} KB")


PICTURES = {k: globals()[k] for k in ORDER}

if __name__ == "__main__":
    main()
