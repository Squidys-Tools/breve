# Generic over-ear headphones, after the premium noise-cancelling kind: egg-oval cups with a domed
# cap over a parting line, puffy protein-leather cushions, slim aluminium forks on steel sliders,
# and a tapering band with a padded underside. Real size, in metres; the wearer faces -Y.
import math

import bmesh
from mathutils import Matrix, Vector

from shapes import loft, mat, mesh_object, oval, rounded_rect, sweep

# The cup's outline, across the ear: half its depth front to back, and half its height.
CUP_A, CUP_B = 0.035, 0.045
# The cups are this much wider at the bottom than at the top, as a fraction.
EGG = 0.05
# From the middle of the head: each cushion's face, and where the cup's body starts behind it.
CUSHION_FACE = 0.050
CUSHION_DEPTH = 0.019
BODY = CUSHION_FACE + CUSHION_DEPTH
BODY_DEPTH = 0.017
# The fork runs round the cup this far out from its side, halfway along its body.
FORK_GAP = 0.0042
FORK_X = BODY + BODY_DEPTH / 2
HEADBAND_TOP = 0.150
# Where the band's ends stop, inside the blocks the sliders run in.
HEADBAND_FOOT = 0.080
BAND_THICKNESS = 0.0065

# Platinum: a light colourway reads on the black notch; a black one disappears at the card's size.
SHELL = (0.46, 0.45, 0.43)


def materials():
    return {
        "shell": mat("soft-touch plastic", SHELL, 0.55, bump=(900, 0.04)),
        "leather": mat(
            "protein leather",
            (0.34, 0.33, 0.315),
            0.42,
            coat=0.05,
            bump=(1800, 0.2),
            wrinkle=(140, 0.1),
        ),
        # Bead-blasted, not polished: polished metal mirrors the dark studio and goes black.
        "aluminium": mat("anodised aluminium", (0.82, 0.82, 0.83), 0.5, metallic=1.0, anisotropic=0.5),
        "steel": mat("satin steel", (0.78, 0.78, 0.80), 0.45, metallic=1.0),
        "cloth": mat("speaker cloth", (0.03, 0.03, 0.032), 0.9, bump=(2600, 0.6)),
    }


def outline(t, a, b, n=2.3):
    """A point on the cups' outline, `a` by `b`: an oval a little wider at the bottom."""
    u, v = oval(t, a, b, n)
    return u * (1 - EGG * v / b), v


def cup_solid(name, side, rings, material, segments=56, levels=2):
    """A solid lofted outward along X through rings of (distance from the middle of the head, scale
    of the cup's outline), capped at both ends."""
    verts, faces = [], []
    for offset, scale in rings:
        for k in range(segments):
            u, v = outline(2 * math.pi * k / segments, CUP_A * scale, CUP_B * scale)
            verts.append((side * offset, u, v))
    for r in range(len(rings) - 1):
        for k in range(segments):
            i, j = r * segments + k, r * segments + (k + 1) % segments
            faces.append((i, j, j + segments, i + segments))
    for ring, flip in ((0, True), (len(rings) - 1, False)):
        verts.append((side * rings[ring][0], 0, 0))
        centre = len(verts) - 1
        for k in range(segments):
            i, j = ring * segments + k, ring * segments + (k + 1) % segments
            faces.append((j, i, centre) if flip else (i, j, centre))
    return mesh_object(name, verts, faces, material, levels)


def puffy_section(width, depth, steps=20):
    """A cushion's section: foam under leather, rounded and full, pinched at the back (-y) where
    the leather tucks into the plate it hangs on."""
    points = []
    for k in range(steps):
        u, v = oval(2 * math.pi * k / steps, width / 2, depth / 2, 2.6)
        back = max(0.0, -v / (depth / 2))
        points.append((u * (1 - 0.16 * back**2), v))
    return points


def cup(side, m):
    """One cup and its fork: `side` is -1 for the left (−X), 1 for the right."""
    # The body, its edges eased, bellying a little, then the cap that closes it, domed, with a
    # parting line between them as a groove.
    body = cup_solid(
        f"cup body {side}",
        side,
        [
            (BODY - 0.0010, 0.955),
            (BODY, 0.985),
            (BODY + 0.0020, 1.000),
            (BODY + 0.0085, 1.006),
            (BODY + 0.0145, 1.000),
            (BODY + 0.0162, 0.982),
            (BODY + BODY_DEPTH, 0.945),
        ],
        m["shell"],
    )
    cap = cup_solid(
        f"cup cap {side}",
        side,
        [
            (BODY + 0.0164, 0.920),
            (BODY + 0.0178, 0.955),
            (BODY + 0.0196, 0.968),
            (BODY + 0.0212, 0.952),
            (BODY + 0.0226, 0.890),
            (BODY + 0.0236, 0.750),
            (BODY + 0.0243, 0.500),
            (BODY + 0.0246, 0.250),
        ],
        m["shell"],
    )
    # The cloth over the driver, seen through the cushion and running under it.
    cloth = cup_solid(
        f"cloth {side}",
        side,
        [(BODY - 0.0018, 0.70), (BODY - 0.0004, 0.74)],
        m["cloth"],
        levels=1,
    )

    path = []
    for k in range(64):
        u, v = outline(2 * math.pi * k / 64, CUP_A - 0.008, CUP_B - 0.008)
        path.append(Vector((side * (CUSHION_FACE + (CUSHION_DEPTH + 0.0015) / 2), u, v)))
    cushion = sweep(
        f"cushion {side}",
        path,
        puffy_section(0.019, CUSHION_DEPTH + 0.0015),
        up=Vector((-side, 0, 0)),
        closed=True,
        material=m["leather"],
        levels=1,
    )
    return [body, cap, cloth, cushion] + fork(side, m)


def fork(side, m):
    """The fork: a slim aluminium band round the top of the cup, pivoting on its front and back,
    with a collar at its crown the slider runs out of."""
    reach_a, reach_b = CUP_A + FORK_GAP, CUP_B + FORK_GAP
    path = []
    for k in range(33):
        u, v = outline(math.pi * k / 32, reach_a, reach_b)
        path.append(Vector((side * FORK_X, u, v)))
    arm = sweep(
        f"fork {side}",
        path,
        rounded_rect(0.0040, 0.0080, 0.0017),
        up=Vector((1, 0, 0)),
        material=m["aluminium"],
    )
    parts = [arm]
    for end in (1, -1):
        # A stem out of the cup's side into a round eye on the arm's end, and a screw head on it.
        stem = loft(
            f"pivot {side} {end}",
            [(end * CUP_A * 0.97, 0.0030, 0.0030), (end * (reach_a - 0.0015), 0.0030, 0.0030)],
            "Y",
            segments=24,
            material=m["shell"],
            n=2.0,
            closed=True,
        )
        eye = loft(
            f"eye {side} {end}",
            [
                (end * (reach_a - 0.0026), 0.0042, 0.0042),
                (end * (reach_a - 0.0020), 0.0050, 0.0050),
                (end * (reach_a + 0.0020), 0.0050, 0.0050),
                (end * (reach_a + 0.0026), 0.0042, 0.0042),
            ],
            "Y",
            segments=32,
            material=m["aluminium"],
            n=2.0,
            closed=True,
        )
        screw = loft(
            f"screw {side} {end}",
            [
                (end * (reach_a + 0.0020), 0.0026, 0.0026),
                (end * (reach_a + 0.0029), 0.0025, 0.0025),
                (end * (reach_a + 0.0033), 0.0015, 0.0015),
            ],
            "Y",
            segments=24,
            material=m["steel"],
            n=2.0,
            closed=True,
        )
        parts += [stem, eye, screw]
    top = reach_b + 0.0020
    collar = loft(
        f"collar {side}",
        [
            (top - 0.0035, 0.0040, 0.0058),
            (top - 0.0020, 0.0050, 0.0068),
            (top + 0.0010, 0.0050, 0.0068),
            (top + 0.0026, 0.0043, 0.0060),
            (top + 0.0033, 0.0030, 0.0046),
        ],
        "Z",
        segments=32,
        material=m["aluminium"],
        n=2.6,
        closed=True,
    )
    slider = sweep(
        f"slider {side}",
        [Vector((0, 0, top + 0.0015)), Vector((0, 0, HEADBAND_FOOT - 0.002))],
        rounded_rect(0.010, 0.0028, 0.0012),
        up=Vector((1, 0, 0)),
        material=m["steel"],
    )
    # The block at the band's end the slider runs in.
    block = loft(
        f"band end {side}",
        [
            (0.0710, 0.0042, 0.0098),
            (0.0717, 0.0052, 0.0112),
            (0.0732, 0.0055, 0.0116),
            (0.0895, 0.0053, 0.0113),
            (0.0928, 0.0044, 0.0100),
            (0.0940, 0.0030, 0.0080),
        ],
        "Z",
        segments=32,
        material=m["shell"],
        n=3.2,
        closed=True,
    )
    parts += [collar, slider, block]
    # All but the arm are built on the middle of the head.
    for part in parts[1:]:
        part.data.transform(Matrix.Translation((side * FORK_X, 0, 0)))
    return parts


def arch(count=49):
    """The band's centre line, from the right foot over the top to the left: wider than tall,
    and a little flat on top, as a band on a head is."""
    rise = HEADBAND_TOP - BAND_THICKNESS / 2 - HEADBAND_FOOT
    points = []
    for k in range(count):
        t = math.pi * k / (count - 1)
        points.append(Vector((FORK_X * math.cos(t), 0, HEADBAND_FOOT + rise * math.sin(t) ** 0.8)))
    return points


def inward(path, i):
    """The direction toward the head at point `i` of a path round it in the XZ plane."""
    tangent = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
    return tangent.cross(Vector((0, 1, 0))).normalized()


def sweep_sections(name, path, sections, material, levels=2):
    """A part along `path` in the XZ plane with a section of its own at each point: loops of
    (toward the head, along Y), the same count in each. Its ends are capped."""
    verts, faces = [], []
    count = len(sections[0])
    for i, point in enumerate(path):
        across = inward(path, i)
        for x, y in sections[i]:
            verts.append(point + across * x + Vector((0, y, 0)))
    for i in range(len(path) - 1):
        for k in range(count):
            a, b = i * count + k, i * count + (k + 1) % count
            faces.append((a, b, b + count, a + count))
    faces.append(tuple(range(count))[::-1])
    last = (len(path) - 1) * count
    faces.append(tuple(range(last, last + count)))
    return mesh_object(name, verts, faces, material, levels)


def ring(a, b, n, steps=20):
    return [oval(2 * math.pi * k / steps, a, b, n) for k in range(steps)]


def headband(m):
    """The band, narrowing from its crown to its ends, and the padding under its top."""
    path = arch()
    widths = [0.020 + 0.011 * math.sin(math.pi * k / (len(path) - 1)) ** 2 for k in range(len(path))]
    band = sweep_sections(
        "headband",
        path,
        [ring(BAND_THICKNESS / 2, width / 2, 3.0) for width in widths],
        m["shell"],
    )
    first, last = 8, len(path) - 9
    pad_path, pad_sections = [], []
    for i in range(first, last + 1):
        s = (i - first) / (last - first)
        ease = min(1.0, min(s, 1 - s) / 0.22)
        ease = ease * ease * (3 - 2 * ease)
        thickness = 0.003 + 0.0065 * ease
        width = widths[i] - 0.004 - 0.003 * (1 - ease)
        pad_path.append(path[i] + inward(path, i) * (BAND_THICKNESS / 2 + thickness / 2 - 0.0012))
        pad_sections.append(ring(thickness / 2, width / 2, 2.5))
    pad = sweep_sections("headband pad", pad_path, pad_sections, m["leather"])
    return [band, pad]


def outward(obj):
    """Turns every face of a closed part outward, as the occlusion bake needs, however its loops
    were wound."""
    mesh = bmesh.new()
    mesh.from_mesh(obj.data)
    bmesh.ops.recalc_face_normals(mesh, faces=mesh.faces)
    mesh.to_mesh(obj.data)
    mesh.free()


def build():
    m = materials()
    parts = headband(m)
    for side in (-1, 1):
        parts += cup(side, m)
    for part in parts:
        outward(part)
    return parts
