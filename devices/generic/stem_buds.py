# Stem earbuds, a generic premium pair: each a glossy white pebble of a head that flows into a
# slender straight stem with a chrome foot, a matte silicone tip on the head's nozzle, and black
# mesh vents and a sensor window let into the shell. Each part is a signed distance field in
# millimetres, meshed at real size in metres. The camera looks along +Y. The left bud is built with
# its tip along +X; the right is it mirrored, so the tips face.
import math

import numpy
from mathutils import Vector

from shapes import field_body, mat

MM = 0.001
STEP = 0.15

# The head's centre is the bud's origin. The stem leaves its lower back, leaning out and back a little.
STEM_TOP = numpy.array([-4.3, 0.7, -1.2])
STEM_DOWN = numpy.array([-0.085, 0.035, -1.0]) / numpy.linalg.norm([-0.085, 0.035, -1.0])
STEM_LENGTH = 22.4
# The chrome foot's length, at the stem's end.
FOOT = 1.1
# The tip points in, a little forward and down.
AIM = numpy.array([1.0, -0.2, -0.2]) / numpy.linalg.norm([1.0, -0.2, -0.2])
NOZZLE = numpy.array([3.4, -0.6, -1.3])


def material(name, colour, roughness, metallic=0.0):
    """A plain material; its roughness also set on the BSDF itself, which is what the export keeps."""
    made = mat(name, colour, roughness, metallic=metallic)
    made.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = roughness
    return made


def materials():
    return {
        "shell": material("gloss white", (0.86, 0.86, 0.85), 0.16),
        "silicone": material("white silicone", (0.7, 0.7, 0.69), 0.5),
        "grille": material("black mesh", (0.018, 0.018, 0.02), 0.6),
        "chrome": material("chrome", (0.92, 0.92, 0.94), 0.14, metallic=1.0),
    }


def length(v):
    return numpy.sqrt((v * v).sum(axis=1))


def ellipsoid(p, centre, radii):
    """A bound on the distance to an ellipsoid, exact on its surface."""
    radii = numpy.asarray(radii)
    q = (p - centre) / radii
    k0 = length(q)
    return k0 * (k0 - 1.0) / numpy.maximum(length(q / radii), 1e-9)


def blend(a, b, k):
    """The smooth union of two fields, filleted over `k`."""
    h = numpy.clip(0.5 + 0.5 * (b - a) / k, 0.0, 1.0)
    return b + (a - b) * h - k * h * (1.0 - h)


def carve(a, b, k):
    """`a` with `b` cut out of it, its edges softened over `k`."""
    h = numpy.clip(0.5 - 0.5 * (a + b) / k, 0.0, 1.0)
    return a + (-b - a) * h + k * h * (1.0 - h)


def frame(p, origin, axis, across):
    """`p` along `axis`, along `across` (made square to it) and along the third, from `origin`."""
    across = across - axis * (across @ axis)
    across = across / numpy.linalg.norm(across)
    third = numpy.cross(axis, across)
    q = p - origin
    return q @ axis, q @ across, q @ third


def oval(u, v, half_u, half_v):
    """A near-distance to an oval of half-sizes `half_u` by `half_v`, in its plane."""
    return (numpy.sqrt((u / half_u) ** 2 + (v / half_v) ** 2) - 1.0) * numpy.minimum(half_u, half_v)


def rod(t, radial, start, end, round_start, round_end):
    """A straight rod from `start` to `end` along `t`, `radial` from its side, its two end edges
    rounded by their own radius."""

    def rounded(across, along, radius):
        qx, qy = across + radius, along + radius
        outside = numpy.sqrt(numpy.maximum(qx, 0.0) ** 2 + numpy.maximum(qy, 0.0) ** 2)
        return outside + numpy.minimum(numpy.maximum(qx, qy), 0.0) - radius

    return numpy.maximum(
        rounded(radial, numpy.maximum(start - t, t - end - 10.0), round_start),
        rounded(radial, numpy.maximum(start - 10.0 - t, t - end), round_end),
    )


def stem_section(t):
    """The stem's oval half-sizes `t` down it: a touch fuller where it leaves the head."""
    taper = numpy.clip(t / STEM_LENGTH, 0.0, 1.0)
    return 2.6 - 0.25 * taper, 2.35 - 0.2 * taper


def stem(p, start, end, round_start, round_end, shrink=0.0):
    t, u, v = frame(p, STEM_TOP, STEM_DOWN, numpy.array([1.0, 0.0, 0.0]))
    half_u, half_v = stem_section(t)
    return rod(t, oval(u, v, half_u - shrink, half_v - shrink), start, end, round_start, round_end)


def head(p):
    """The head alone: a pebble, fuller toward the nozzle, the stem blended out of its lower back."""
    pebble = ellipsoid(p, numpy.array([0.0, 0.0, 0.0]), (7.7, 7.0, 7.2))
    fuller = ellipsoid(p, NOZZLE, (5.2, 5.3, 5.0))
    shape = blend(pebble, fuller, 2.5)
    return blend(shape, stem(p, -6.0, STEM_LENGTH - FOOT, 0.0, 0.25), 3.2)


def surface(field, origin, direction):
    """Where a ray from inside `field` along `direction` leaves it, and the outward normal there."""
    direction = numpy.asarray(direction, dtype=numpy.float64)
    direction = direction / numpy.linalg.norm(direction)
    near, far = 0.0, 30.0
    for _ in range(48):
        middle = (near + far) / 2
        if field(numpy.array([origin + direction * middle]))[0] < 0.0:
            near = middle
        else:
            far = middle
    point = origin + direction * near
    offsets = numpy.eye(3) * 0.01
    normal = numpy.array([field(numpy.array([point + o]))[0] - field(numpy.array([point - o]))[0] for o in offsets])
    return point, normal / numpy.linalg.norm(normal)


class Slot:
    """A recess let into the shell: an oval or a pill, `depth` deep, its floor following the shell."""

    def __init__(self, direction, along, half_length, half_width, depth, pill=False):
        self.centre, self.normal = surface(head, numpy.zeros(3), direction)
        self.along = numpy.asarray(along, dtype=numpy.float64)
        self.half_length, self.half_width, self.depth, self.pill = half_length, half_width, depth, pill

    def footprint(self, p):
        _, a, b = frame(p, self.centre, self.normal, self.along)
        if self.pill:
            return numpy.sqrt(numpy.maximum(numpy.abs(a) - self.half_length + self.half_width, 0.0) ** 2 + b**2) - self.half_width
        return oval(a, b, self.half_length, self.half_width)

    def cutter(self, p, shell):
        return numpy.maximum(self.footprint(p), -(shell + self.depth))

    def floor(self, p, shell):
        return (self.footprint(p) < -0.04) & (shell < -self.depth * 0.5)


def slots():
    return [
        # The long vent on top of the head.
        Slot((-0.3, -0.3, 0.9), (1.0, 0.0, -0.2), 2.5, 0.72, 0.32, pill=True),
        # The small vent on its front, by the nozzle.
        Slot((0.55, -0.8, 0.12), (0.6, 0.0, 0.8), 1.05, 0.62, 0.28),
        # The skin sensor facing the ear.
        Slot((0.3, 0.8, -0.35), (1.0, 0.0, 0.0), 0.95, 0.7, 0.22),
    ]


def body(m):
    recesses = slots()

    def field(p):
        shell = head(p)
        out = shell
        for slot in recesses:
            out = carve(out, slot.cutter(p, shell), 0.12)
        return out

    def paint(p):
        shell = head(p)
        floor = numpy.zeros(len(p), dtype=bool)
        for slot in recesses:
            floor |= slot.floor(p, shell)
        return floor.astype(numpy.int32)

    return part("bud", field, (-11.5, -9.0, -25.0), (11.5, 9.0, 8.5), [m["shell"], m["grille"]], paint)


def foot(m):
    """The chrome foot closing the stem, with the microphone's mesh let into its end."""
    end = STEM_LENGTH

    def field(p):
        band = stem(p, end - FOOT - 0.03, end, 0.25, 0.55)
        t, u, v = frame(p, STEM_TOP, STEM_DOWN, numpy.array([1.0, 0.0, 0.0]))
        mic = numpy.maximum(oval(u, v, 1.45, 1.25), end - 0.22 - t)
        return carve(band, mic, 0.1)

    def paint(p):
        t, u, v = frame(p, STEM_TOP, STEM_DOWN, numpy.array([1.0, 0.0, 0.0]))
        return ((t > end - 0.3) & (oval(u, v, 1.45, 1.25) < -0.05)).astype(numpy.int32)

    low = STEM_TOP + STEM_DOWN * (end - FOOT) - 4.0
    high = STEM_TOP + STEM_DOWN * end + 4.0
    return part("stem foot", field, numpy.minimum(low, high), numpy.maximum(low, high), [m["chrome"], m["grille"]], paint)


def tip(m):
    """The silicone tip: a soft dome on a core sunk into the nozzle, its skirt clear of the head,
    with the speaker's mesh at the bottom of its bore."""
    base, _ = surface(head, NOZZLE, AIM)
    origin = base + AIM * 0.5
    up = numpy.array([0.0, 0.0, 1.0])

    def local(p):
        t, u, v = frame(p, origin, AIM, up)
        return t, u, v

    def field(p):
        t, u, v = local(p)
        core = rod(t, oval(u, v, 3.0, 2.75), -2.8, 3.0, 0.4, 0.4)
        dome = rod(t, oval(u, v, 5.4, 4.9), 0.8, 6.0, 0.9, 2.4)
        bore = numpy.maximum(oval(u, v, 2.05, 1.85), 4.9 - t)
        return carve(numpy.minimum(core, dome), bore, 0.35)

    def paint(p):
        t, u, v = local(p)
        return ((t < 5.2) & (t > 3.5) & (oval(u, v, 2.05, 1.85) < -0.1)).astype(numpy.int32)

    return part("ear tip", field, origin - 8.0, origin + 8.0, [m["silicone"], m["grille"]], paint)


def part(name, field, low, high, materials, paint):
    return field_body(
        name,
        lambda points: field(points / MM) * MM,
        numpy.asarray(low) * MM,
        numpy.asarray(high) * MM,
        STEP * MM,
        materials,
        lambda centres: paint(centres / MM),
    )


def bud(m):
    """The left bud, its parts parented to its shell."""
    shell = body(m)
    parts = [shell, tip(m), foot(m)]
    for each in parts[1:]:
        each.parent = shell
    return parts


def mirrored(parts):
    """A copy of a bud, each part with its own mesh, to stand mirrored as the other."""
    copies = {}
    for each in parts:
        twin = each.copy()
        twin.data = each.data.copy()
        twin.name = each.name + " right"
        each.users_collection[0].objects.link(twin)
        copies[each] = twin
    for each, twin in copies.items():
        if each.parent in copies:
            twin.parent = copies[each.parent]
    return list(copies.values())


def build():
    m = materials()
    left = bud(m)
    right = mirrored(left)
    for side, shell in ((-1, left[0]), (1, right[0])):
        shell.location = Vector((0.0128 * side, 0.0, 0.0))
        shell.scale = (-1, 1, 1) if side > 0 else (1, 1, 1)
        shell.rotation_euler = (0.0, math.radians(-6 * side), math.radians(-18 * side))
    return left + right
