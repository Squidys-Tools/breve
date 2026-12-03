# Generic stemless earbuds in a light colourway: each bud a soft oval cap in matte porcelain with a
# glossy touch panel set into its face, joined at a fine seam to a glossy inner shell that leans
# into an angled nozzle, and a pale silicone tip on the nozzle. Real size, in metres; the camera
# looks along +Y. Each bud is built facing -Y with its nozzle toward +X; the right bud is the left
# one mirrored, and the pair turns its faces out a little, as a pair lies on a table.
import math

import bpy
from mathutils import Vector

from shapes import ellipse_disc, mat, ring_shell, stick

MM = 0.001
# How far each bud turns its face out from the camera, and tips it up toward it.
TURN = 32.0
TILT = -10.0
SPACING = 0.0235


def materials():
    return {
        "shell": mat("matte porcelain", (0.58, 0.58, 0.565), 0.42),
        "inner": mat("gloss porcelain", (0.58, 0.58, 0.565), 0.2, coat=0.4),
        "touch": mat("touch panel", (0.22, 0.215, 0.21), 0.16, coat=0.8),
        "silicone": mat("pale silicone", (0.5, 0.5, 0.49), 0.55, bump=(2400, 0.1)),
        "grille": mat("dark mesh", (0.02, 0.02, 0.021), 0.6, bump=(5000, 0.5)),
        "sensor": mat("sensor glass", (0.015, 0.015, 0.016), 0.08),
        "contact": mat("contact", (0.86, 0.76, 0.56), 0.25, metallic=1.0),
    }


def ring(y, a, b, x=0.0, z=0.0):
    return (Vector((x, y, z)) * MM, a * MM, b * MM)


# The bud's shell, from the middle of its face back to the end of its nozzle: (y, half-width,
# half-height, centre x, centre z) in millimetres, and the finish of each band up to the next.
SHELL = [
    # The touch panel, a shallow dome.
    (-5.25, 1.6, 1.45, 0, 0, "touch"),
    (-5.20, 3.6, 3.25, 0, 0, "touch"),
    (-5.05, 5.4, 4.9, 0, 0, "touch"),
    (-4.88, 6.3, 5.7, 0, 0, "touch"),
    # A fine step down around the panel, onto the cap's rim.
    (-4.72, 6.45, 5.85, 0, 0, "shell"),
    (-4.70, 6.75, 6.12, 0, 0, "shell"),
    (-4.66, 7.0, 6.35, 0, 0, "shell"),
    # The rim rolls over into the cap's side.
    (-4.45, 7.9, 7.15, 0, 0, "shell"),
    (-4.0, 8.75, 7.9, 0, 0, "shell"),
    (-3.2, 9.3, 8.4, 0, 0, "shell"),
    (-2.0, 9.5, 8.6, 0, 0, "shell"),
    (-0.8, 9.4, 8.5, 0, 0, "shell"),
    (-0.25, 9.15, 8.27, 0, 0, "shell"),
    # The seam where the cap meets the inner shell.
    (0.0, 8.8, 7.95, 0, 0, "inner"),
    (0.25, 9.1, 8.22, 0, 0, "inner"),
    # The inner shell leans toward the nozzle, in and down.
    (1.2, 9.25, 8.35, 0.2, -0.1, "inner"),
    (2.6, 8.75, 7.85, 0.7, -0.4, "inner"),
    (4.0, 7.5, 6.7, 1.4, -0.8, "inner"),
    (5.3, 5.6, 5.0, 2.2, -1.2, "inner"),
    (6.3, 3.9, 3.6, 2.9, -1.6, "inner"),
    # The nozzle.
    (7.0, 3.05, 2.9, 3.4, -1.85, "inner"),
    (8.2, 2.8, 2.7, 4.1, -2.2, "inner"),
    (9.0, 2.55, 2.45, 4.6, -2.45, "inner"),
]

# The ear tip along its own axis, from the core sunk in the nozzle to the bore at its end:
# (along, radius) in millimetres, and the finish of each band.
TIP = [
    (0.0, 2.2, "silicone"),
    (0.4, 2.6, "silicone"),
    # The skirt's underside, curling back over the nozzle.
    (0.7, 3.6, "silicone"),
    (0.75, 4.6, "silicone"),
    (0.9, 5.15, "silicone"),
    (1.4, 5.55, "silicone"),
    (2.4, 5.65, "silicone"),
    (3.6, 5.35, "silicone"),
    (4.7, 4.6, "silicone"),
    (5.5, 3.6, "silicone"),
    (5.95, 2.6, "silicone"),
    # The bore, with the nozzle's mesh at its bottom.
    (6.05, 2.0, "silicone"),
    (5.85, 1.75, "silicone"),
    (5.3, 1.6, "grille"),
    (5.25, 1.5, "grille"),
]


def shell(name, rings, m, mirror, **kwargs):
    finishes = list(dict.fromkeys(finish for *_, finish in rings))
    built = [ring(y, a, b, x * mirror, z) for y, a, b, x, z, _ in rings]
    bands = [finishes.index(finish) for *_, finish in rings[:-1]]
    return ring_shell(name, built, [m[f] for f in finishes], bands, **kwargs)


def bud(side, m):
    """One bud, built for the left (`side` -1) and mirrored for the right."""
    mirror = -side
    body = shell(f"bud {side}", SHELL, m, mirror)
    bpy.context.view_layer.update()

    def centre(row):
        y, _, _, x, z, _ = row
        return Vector((x * mirror, y, z)) * MM

    nozzle_end = centre(SHELL[-1])
    aim = (nozzle_end - centre(SHELL[-3])).normalized()
    tip = shell(
        f"ear tip {side}",
        [(along, radius, radius, 0, 0, finish) for along, radius, finish in TIP],
        m,
        1,
        n=2.0,
    )
    tip.location = nozzle_end - aim * 0.6 * MM
    tip.rotation_euler = Vector((0, 1, 0)).rotation_difference(aim).to_euler()

    def detail(name, a, b, material, origin, direction, inset, n=2.4):
        part = ellipse_disc(f"{name} {side}", a * MM, b * MM, 0.3 * MM, material, segments=16, n=n)
        # A few pixels on the card: one level of smoothing is plenty.
        part.modifiers["subdivision"].levels = part.modifiers["subdivision"].render_levels = 1
        origin = Vector(origin) * MM
        origin.x *= mirror
        direction = Vector(direction)
        direction.x *= mirror
        return stick(body, part, origin, direction, inset=inset * MM)

    parts = [
        body,
        tip,
        # A pill of microphone mesh near the top of the touch panel.
        detail("mic", 1.5, 0.48, m["grille"], (0, -50, 3.7), (0, 1, 0), 0.2, n=3.0),
        # A second microphone low on the cap's rim.
        detail("low mic", 0.55, 0.55, m["grille"], (-2.5, -2.0, -50), (0, 0, 1), 0.2, n=2.0),
        # The wear sensor's window and the charging contacts on the inner shell.
        detail("sensor", 1.3, 1.0, m["sensor"], (-2.4, 50, 2.0), (0, -1, 0), 0.18),
        detail("contact", 0.5, 0.5, m["contact"], (-3.6, 50, -2.6), (0, -1, 0), 0.2, n=2.0),
        detail("contact", 0.5, 0.5, m["contact"], (-1.6, 50, -3.4), (0, -1, 0), 0.2, n=2.0),
        # The pressure vent beside the nozzle.
        detail("vent", 0.8, 0.4, m["grille"], (0.5, 50, 3.4), (0, -1, 0), 0.2, n=3.0),
    ]
    for part in parts[1:]:
        part.parent = body
    body.location = (SPACING / 2 * side, 0, 0)
    body.rotation_euler = (math.radians(TILT), 0, math.radians(TURN * side))
    return parts


def build():
    m = materials()
    return bud(-1, m) + bud(1, m)
