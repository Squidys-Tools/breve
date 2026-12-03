# A generic portable speaker: a fabric-wrapped cylinder lying on its side between raised rubber
# bumpers, each holding a passive radiator in a recess, with a rubber button strip along the top, a
# badge on the front and a webbing loop at one end. Real size, in metres; the camera looks along +Y.
import math

import bmesh
from mathutils import Vector

from shapes import loft, mat, mesh_object, oval, rounded_rect, sweep

RADIUS = 0.034
# The bumper, from where it rises out of the fabric to the recess the radiator sits in, as (offset
# from the middle along the length, radius).
BUMPER = [
    (0.0748, 0.0326),
    (0.0754, 0.0333),
    (0.0757, 0.0349),
    (0.0764, 0.0359),
    (0.0778, 0.0362),
    (0.0855, 0.0362),
    (0.0878, 0.0356),
    (0.0895, 0.0338),
    (0.0904, 0.0312),
    (0.0906, 0.0292),
    (0.0902, 0.0280),
    (0.0890, 0.0272),
    (0.0872, 0.0268),
]
# The radiator's rubber surround, a half roll, and the diaphragm inside it.
SURROUND = [
    (0.0874, 0.0276),
    (0.0884, 0.0268),
    (0.0892, 0.0258),
    (0.0895, 0.0244),
    (0.0892, 0.0230),
    (0.0885, 0.0222),
    (0.0880, 0.0214),
]
DIAPHRAGM = [(0.0882, 0.0226), (0.0886, 0.0218), (0.0888, 0.0208), (0.0889, 0.0190), (0.0890, 0.0110)]
# The logo plate on the radiator: a raised metal disc with a rolled edge.
CENTRE = [(0.0886, 0.0092), (0.0893, 0.0090), (0.0896, 0.0085), (0.0897, 0.0040), (0.0897, 0.0)]

# The fabric, round the middle and where it tucks under the bumpers.
BODY = [(0.0790, 0.0310), (0.0782, 0.0326), (0.0766, 0.0331), (0.0750, 0.0335), (0.0725, RADIUS)]

# A saturated colourway: an all-dark speaker disappears on the black notch at the card's size, and
# one tone everywhere reads as a can. The rubber is the fabric's colour, deeper.
FABRIC = (0.045, 0.16, 0.36)
RUBBER = (0.018, 0.06, 0.15)


def materials():
    return {
        "fabric": mat("woven fabric", FABRIC, 0.9, sheen=0.4, bump=(4000, 0.3)),
        "rubber": mat("rubber", RUBBER, 0.45, bump=(3000, 0.08)),
        "diaphragm": mat("radiator", (0.012, 0.014, 0.02), 0.3, coat=0.3),
        # Satin, not mirror metal: a mirror reflects the dark studio and reads as a hole.
        "metal": mat("satin silver", (0.62, 0.63, 0.66), 0.3),
        "webbing": mat("webbing", RUBBER, 0.85, bump=(2500, 0.4)),
    }


def turned(name, profile, side, material, segments=48):
    """A round part about the length, through `profile` of (offset, radius), at the end `side`."""
    return loft(
        name,
        [(side * offset, radius, radius) for offset, radius in profile],
        "X",
        segments=segments,
        material=material,
        n=2.0,
        closed=True,
    )


def on_body(name, outlines, x, angle, material):
    """A part lying on the fabric: `outlines`, each a closed loop of (along, around) points and
    its lift off the fabric, from its buried base to its top, wrapped round the body at `x`;
    `angle` is from the top toward the front."""
    count = len(outlines[0][0])

    def place(along, around, lift):
        turn = angle + around / RADIUS
        r = RADIUS + lift
        return Vector((x + along, -r * math.sin(turn), r * math.cos(turn)))

    verts, faces = [], []
    for loop, lift in outlines:
        verts += [place(along, around, lift) for along, around in loop]
    for ring in range(len(outlines) - 1):
        for k in range(count):
            i, j = ring * count + k, ring * count + (k + 1) % count
            faces.append((i, j, j + count, i + count))
    top = (len(outlines) - 1) * count
    verts.append(place(0, 0, outlines[-1][1]))
    faces += [(top + k, top + (k + 1) % count, len(verts) - 1) for k in range(count)]
    verts.append(place(0, 0, outlines[0][1]))
    faces += [((k + 1) % count, k, len(verts) - 1) for k in range(count)]
    return mesh_object(name, verts, faces, material)


def pill(length, width, inset, steps=6):
    return rounded_rect(length - 2 * inset, width - 2 * inset, width * 0.45 - inset, steps)


def disc(diameter, inset, count=28):
    radius = diameter / 2 - inset
    return [oval(2 * math.pi * k / count, radius, radius, 2.0) for k in range(count)]


def strap(material):
    """A webbing loop sewn into the back of the right bumper's rim: its two layers stacked where
    they go in, parted round a hole seen from the front and the back."""
    back, far, bend = 0.0318, 0.1010, 0.0050
    path = [(0.083, 0.0011), (0.0905, 0.0011), (0.0945, 0.0030), (0.0975, 0.0046)]
    for k in range(13):
        turn = math.radians(90 - 180 * k / 12)
        path.append((far + bend * math.cos(turn), bend * math.sin(turn)))
    path += [(0.0975, -0.0046), (0.0945, -0.0030), (0.0905, -0.0011), (0.083, -0.0011)]
    return sweep(
        "strap",
        [Vector((x, back, z)) for x, z in path],
        rounded_rect(0.002, 0.007, 0.0008, steps=3),
        up=Vector((0, 1, 0)),
        closed=True,
        material=material,
    )


def finish(part):
    """Point every face out of the part, whichever way its rings were laid, and subdivide it
    once: the export's triangle budget holds the rest."""
    part.modifiers["subdivision"].levels = part.modifiers["subdivision"].render_levels = 1
    mesh = bmesh.new()
    mesh.from_mesh(part.data)
    bmesh.ops.recalc_face_normals(mesh, faces=mesh.faces)
    mesh.to_mesh(part.data)
    mesh.free()


def build():
    m = materials()
    body = loft(
        "body",
        [(-x, r, r) for x, r in BODY] + [(x, r, r) for x, r in reversed(BODY)],
        "X",
        segments=64,
        material=m["fabric"],
        n=2.0,
        closed=True,
    )
    parts = [body]
    for side in (-1, 1):
        parts += [
            turned(f"bumper {side}", BUMPER, side, m["rubber"]),
            turned(f"surround {side}", SURROUND, side, m["rubber"]),
            turned(f"diaphragm {side}", DIAPHRAGM, side, m["diaphragm"]),
            turned(f"radiator badge {side}", CENTRE, side, m["metal"], segments=32),
        ]
    parts.append(
        on_body(
            "button strip",
            [
                (pill(0.074, 0.013, 0), -0.0006),
                (pill(0.074, 0.013, 0), 0.0002),
                (pill(0.074, 0.013, 0.0003), 0.0007),
                (pill(0.074, 0.013, 0.0010), 0.0010),
            ],
            0.0,
            0.0,
            m["rubber"],
        )
    )
    for index, (x, diameter) in enumerate(
        [(-0.027, 0.0055), (-0.0135, 0.0068), (0.0, 0.0078), (0.0135, 0.0068), (0.027, 0.0055)]
    ):
        parts.append(
            on_body(
                f"button {index}",
                [
                    (disc(diameter, 0), 0.0005),
                    (disc(diameter, 0), 0.0013),
                    (disc(diameter, 0.0004), 0.0018),
                ],
                x,
                0.0,
                m["rubber"],
            )
        )
    parts.append(
        on_body(
            "badge",
            [
                (pill(0.036, 0.011, 0), -0.0005),
                (pill(0.036, 0.011, 0), 0.0004),
                (pill(0.036, 0.011, 0.0004), 0.0009),
            ],
            0.0,
            math.pi / 2,
            m["metal"],
        )
    )
    parts.append(strap(m["webbing"]))
    for part in parts:
        finish(part)
    return parts
