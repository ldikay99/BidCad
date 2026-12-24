"""A BidCad model for Blender (4.2 or newer), ready to render.

HOW TO USE IT
    Keep this file and the .glb file of the same name in one folder. Then either
      * double-click this file, when Python and Blender are installed: Blender opens with the
        model, its lamps, the sun, the sky and the camera in place; or
      * in Blender, open the Scripting tab, choose Text > Open, pick this file and press the
        Run button (the triangle).
    Press F12 for the picture. Its brightness is set as in BidCad's own pictures.

FROM A TERMINAL, in any folder
    blender -P model.py                                 open the model
    blender -b -P model.py -- --render out.png          render without a window
    blender -b -P model.py -- --save out.blend          save a Blender file
    python model.py --render out.png                    the same; finds Blender by itself

    After "--": --render FILE, --save FILE, --samples N, --threads N, --size WIDTHxHEIGHT,
    --camera NAME and --exposure STOPS (brighter above 0, darker below).

CAMERA TOURS
    Every tour of the drawing is a camera with its movement in the timeline, 30 frames a second:
    make it the scene's camera (View > Cameras > Set Active Object as Camera), or start with
    --tour NAME, and render the animation with Ctrl+F12. --frame N chooses one frame of it.
"""

import argparse
import glob
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile

try:
    import bpy
except ImportError:
    # Run by Python instead of Blender.
    bpy = None
if bpy:
    from mathutils import Matrix, Vector

    try:
        import numpy
    except ImportError:
        numpy = None

GLB = "@GLB@"
SETTINGS = json.loads("@SETTINGS@")


def start_blender():
    """Run by Python itself: find Blender and have it run this script, once."""
    if os.environ.get("BIDCAD_STARTED"):
        sys.exit("BidCad: Blender runs this script without its own Python modules.")
    found = shutil.which("blender")
    for place in (
        "/Applications/Blender.app/Contents/MacOS/Blender",
        os.path.join(os.environ.get("ProgramFiles", "C:\\Program Files"), "Blender Foundation", "*", "blender.exe"),
    ):
        found = found or next(iter(sorted(glob.glob(place), reverse=True)), None)
    if not found:
        print(__doc__)
        print("Blender was not found on this computer. Install it from blender.org, or open this file inside Blender.")
        if len(sys.argv) < 2 and sys.stdin and sys.stdin.isatty():
            input("Press Enter to close.")
        sys.exit(1)
    args = sys.argv[1:]
    hidden = any(a.startswith(("--render", "--save")) for a in args)
    command = [found] + (["-b"] if hidden else []) + ["-P", os.path.abspath(__file__)]
    sys.exit(subprocess.call(command + (["--"] + args if args else []), env=dict(os.environ, BIDCAD_STARTED="1")))


def fail(message):
    """Stop with a message; without a window, also with an error code."""
    if bpy.app.background:
        print("BidCad: " + message, file=sys.stderr)
        sys.stderr.flush()
        sys.exit(1)
    raise RuntimeError(message)


def options():
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser(prog="blender -b -P %s --" % os.path.splitext(GLB)[0] + ".py")
    p.add_argument("--render", metavar="FILE", help="render the picture to this file (.png, .jpg or .exr)")
    p.add_argument("--save", metavar="FILE", help="save a Blender file")
    p.add_argument("--samples", type=int, help="samples per pixel")
    p.add_argument("--threads", type=int, help="processor threads; 0 uses all")
    p.add_argument("--size", metavar="WxH", help="picture size in pixels")
    p.add_argument("--camera", metavar="NAME", help="camera to render from")
    p.add_argument("--tour", metavar="NAME", help="camera tour to follow in the timeline")
    p.add_argument("--frame", type=int, help="frame of the timeline, from 1")
    p.add_argument("--exposure", metavar="STOPS", type=float, default=0.0, help="brighter above 0, darker below")
    return p.parse_args(args)


def model_path():
    """The GLB beside this script, also when it runs from Blender's text editor."""
    places = [os.path.dirname(os.path.abspath(__file__))]
    places += [os.path.dirname(bpy.path.abspath(t.filepath)) for t in bpy.data.texts if t.filepath]
    if bpy.data.filepath:
        places.append(os.path.dirname(bpy.data.filepath))
    for folder in places:
        path = os.path.join(folder, GLB)
        if os.path.isfile(path):
            return path
    fail("%s was not found. Keep it in the same folder as this script (%s)." % (GLB, places[0]))


def new_scene():
    """An empty file, or an empty scene when the script runs inside an open Blender."""
    if any(a in ("-P", "--python") for a in sys.argv):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        scene = bpy.context.scene
        scene.name = SETTINGS["name"]
    else:
        scene = bpy.data.scenes.new(SETTINGS["name"])
        bpy.context.window.scene = scene
    return scene


def import_model(path):
    before = set(bpy.data.objects)
    try:
        bpy.ops.import_scene.gltf(filepath=path)
    except (AttributeError, RuntimeError) as error:
        fail("%s could not be imported: %s" % (GLB, error))
    objects = [o for o in bpy.data.objects if o not in before]
    if not objects:
        fail("%s holds no objects." % GLB)
    return objects


def plain(value):
    """A custom property as ordinary Python data."""
    return value.to_dict() if hasattr(value, "to_dict") else value


def collection(scene, name):
    found = next((c for c in scene.collection.children if c.get("bidcad") == name), None)
    if not found:
        found = bpy.data.collections.new(name)
        found["bidcad"] = name
        scene.collection.children.link(found)
    return found


def sort_objects(scene, objects):
    """One collection per category instead of the file's tree of empty nodes."""
    bpy.context.view_layer.update()
    places = {o: o.matrix_world.copy() for o in objects}
    kept = []
    for o in objects:
        if o.type == "EMPTY" and "bidcad_group" in o:
            continue
        if o.type == "LIGHT":
            name = "Lights"
        elif o.type == "CAMERA":
            name = "Cameras"
        else:
            name = o.get("bidcad_category", "generic")
            name = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", name)
            name = name[:1].upper() + name[1:]
        # Leaves and drawers stay with their door or cabinet.
        if not opens(o):
            o.parent = None
            o.matrix_world = places[o]
        for c in list(o.users_collection):
            c.objects.unlink(o)
        collection(scene, name).objects.link(o)
        kept.append(o)
    for o in objects:
        if o not in kept:
            bpy.data.objects.remove(o)
    return kept


def opens(o):
    return "bidcad_opens" in o and o.parent is not None


def straighten(objects):
    """Local Z upwards, as modelled: glTF holds meshes lying on their side."""
    turn = Matrix.Rotation(-math.pi / 2, 4, "X")
    for mesh in {o.data for o in objects if o.type == "MESH"}:
        # Turned by hand: Blender loses the normals of very thin faces.
        normals = numpy.empty(len(mesh.loops) * 3, dtype=numpy.float32)
        mesh.corner_normals.foreach_get("vector", normals)
        custom = mesh.has_custom_normals
        mesh.transform(turn)
        if custom:
            mesh.normals_split_custom_set((normals.reshape(-1, 3) @ numpy.array(turn.to_3x3()).T).tolist())
    bpy.context.view_layer.update()
    places = {o: o.matrix_world @ turn.inverted() for o in objects if o.type == "MESH"}
    # What opens comes last: it lies in the object it belongs to.
    for leaf in (False, True):
        for o in objects:
            if o in places and opens(o) == leaf:
                if leaf:
                    o.animation_data_clear()
                    o.rotation_mode = "QUATERNION"
                    o.matrix_parent_inverse.identity()
                    o.matrix_basis = o.parent.matrix_world.inverted() @ places[o]
                else:
                    o.matrix_world = places[o]
        bpy.context.view_layer.update()


def set_lights(objects):
    """Lamps with their exact power and shape: glTF has no area lights. By day they are dimmed,
    as for a photograph, so that the light of the windows still shapes the room."""
    for o in objects:
        if o.type != "LIGHT" or "bidcad_light" not in o:
            continue
        d = plain(o["bidcad_light"])
        kind = d["kind"].upper()
        light = bpy.data.lights.new(o.data.name, kind)
        power = d["power"] * SETTINGS["lamps"]
        light.energy = power
        light.color = list(d["color"])
        x, y = (max(float(v), 0.0) for v in d["size"])
        if kind == "AREA":
            light.shape = "RECTANGLE"
            light.size = max(x, 0.001)
            light.size_y = max(y, 0.001) if y > 0 else light.size
        elif kind == "SUN":
            light.angle = max(d["angle"], 0.0)
        else:
            light.shadow_soft_size = x if x > 0 else 0.03
        if kind == "SPOT":
            angle = min(max(d["angle"], 0.02), math.pi)
            outer = math.cos(angle / 2)
            inner = math.cos(angle / 2 * (1 - min(max(d["blend"], 0.0), 1.0)))
            light.spot_size = angle
            light.spot_blend = min((inner - outer) / (1 - outer), 1.0)
            # Blender cuts a cone out of the light of a bulb; here all the power goes into the cone.
            light.energy = power / max((1 - (inner + outer) / 2) / 2, 1e-5)
        old = o.data
        o.data = light
        if old.users == 0:
            bpy.data.lights.remove(old)
        # What is lit there is modelled; the lamp itself is only seen as a shine on smooth things.
        o.visible_camera = False


def sky_picture():
    """The sky as a picture of all directions, from the table of BidCad's own sky: rows from the
    horizon to straight up, columns from the side of the sun to the opposite one."""
    table = numpy.array(SETTINGS["sky"], dtype=numpy.float32).reshape(SETTINGS["skyRows"], -1, 3)
    rows, columns = table.shape[:2]
    width, height = 1024, 512
    to_sun = SETTINGS["sunDirection"]
    around = (0.5 - (numpy.arange(width) + 0.5) / width) * 2 * math.pi - math.atan2(to_sun[1], to_sun[0])
    x = numpy.abs((around + math.pi) % (2 * math.pi) - math.pi) / math.pi * (columns - 1)
    up = numpy.sin(((numpy.arange(height) + 0.5) / height - 0.5) * math.pi)
    y = numpy.sqrt(numpy.maximum(up, 0)) * (rows - 1)
    i, j = numpy.minimum(y.astype(int), rows - 2), numpy.minimum(x.astype(int), columns - 2)
    fy, fx = (y - i)[:, None, None], (x - j)[None, :, None]
    low = table[i][:, j] * (1 - fx) + table[i][:, j + 1] * fx
    high = table[i + 1][:, j] * (1 - fx) + table[i + 1][:, j + 1] * fx
    sky = low * (1 - fy) + high * fy
    k = numpy.clip(-up * 14, 0, 1)[:, None, None]
    k = k * k * (3 - 2 * k)
    sky = sky * (1 - k) + numpy.array(SETTINGS["ground"], dtype=numpy.float32) * k
    image = bpy.data.images.new("Sky", width, height, float_buffer=True, is_data=True)
    image.pixels.foreach_set(numpy.dstack([sky, numpy.ones((height, width))]).astype(numpy.float32).ravel())
    image.update()
    image.pack()
    return image


def set_daylight(scene):
    direction = Vector(SETTINGS["sunDirection"])
    if SETTINGS["sunLight"]:
        sun = bpy.data.lights.new("Sun", "SUN")
        sun.energy = max(SETTINGS["sunLight"])
        sun.color = [c / sun.energy for c in SETTINGS["sunLight"]]
        sun.angle = 2 * 0.00465
        o = bpy.data.objects.new("Sun", sun)
        middle = (Vector(SETTINGS["low"]) + Vector(SETTINGS["high"])) / 2
        o.location = middle + direction * max(10.0, (Vector(SETTINGS["high"]) - middle).length * 2)
        o.rotation_mode = "QUATERNION"
        o.rotation_quaternion = direction.to_track_quat("Z", "Y")
        collection(scene, "Lights").objects.link(o)
    world = bpy.data.worlds.new("Sky")
    scene.world = world
    if hasattr(world, "use_nodes") and not world.node_tree:
        world.use_nodes = True
    nodes, links = world.node_tree.nodes, world.node_tree.links
    background = next((n for n in nodes if n.type == "BACKGROUND"), None) or nodes.new("ShaderNodeBackground")
    output = next((n for n in nodes if n.type == "OUTPUT_WORLD"), None) or nodes.new("ShaderNodeOutputWorld")
    links.new(background.outputs[0], output.inputs[0])
    sky = nodes.new("ShaderNodeTexEnvironment")
    sky.image = sky_picture()
    links.new(sky.outputs[0], background.inputs[0])
    background.inputs[1].default_value = 1.0


# Glass thinner than this, in metres, is a pane: light goes straight through it.
PANE = 0.045


def glass_thickness(mesh, slot):
    """Twice the volume over the surface of what is made of a material: 0 for a single sheet."""
    mesh.calc_loop_triangles()
    n = len(mesh.loop_triangles)
    corners, slots = numpy.empty(n * 3, dtype=numpy.int32), numpy.empty(n, dtype=numpy.int32)
    mesh.loop_triangles.foreach_get("vertices", corners)
    mesh.loop_triangles.foreach_get("material_index", slots)
    points = numpy.empty(len(mesh.vertices) * 3, dtype=numpy.float32)
    mesh.vertices.foreach_get("co", points)
    t = points.reshape(-1, 3).astype(float)[corners.reshape(-1, 3)[slots == slot]]
    if not len(t):
        return 0.0
    t -= t.mean(axis=(0, 1))
    across = numpy.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])
    area = numpy.linalg.norm(across, axis=1).sum() / 2
    return abs((t[:, 0] * across).sum()) / 6 * 2 / area if area > 0 else 0.0


def linear(c):
    c = min(max(c, 0.0), 1.0)
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def pane(material, d, sheet):
    """Clear thin glass: straight through, tinted, with a sharp reflection on every face."""
    nodes, links = material.node_tree.nodes, material.node_tree.links
    output = next((n for n in nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
    if not output:
        return
    through = nodes.new("ShaderNodeBsdfTransparent")
    # Each of its two faces gives half of the colour.
    tint = [linear(c) if sheet else math.sqrt(linear(c)) for c in d.get("color", (1, 1, 1))]
    through.inputs[0].default_value = (*tint, 1)
    shine = nodes.new("ShaderNodeBsdfGlossy")
    shine.inputs["Color"].default_value = (1, 1, 1, 1)
    shine.inputs["Roughness"].default_value = 0.0
    ior = min(max(d.get("ior", 1.5), 1.01), 4.0)
    # The light behind a face is still in the air: a pane does not mirror it as solid glass would.
    side = nodes.new("ShaderNodeNewGeometry")
    index = nodes.new("ShaderNodeMath")
    index.operation = "MULTIPLY_ADD"
    links.new(side.outputs["Backfacing"], index.inputs[0])
    index.inputs[1].default_value = 1 / ior - ior
    index.inputs[2].default_value = ior
    fresnel = nodes.new("ShaderNodeFresnel")
    links.new(index.outputs[0], fresnel.inputs["IOR"])
    amount = fresnel.outputs[0]
    if sheet:
        # Two faces at once: 2 f / (1 + f).
        above, below, both = (nodes.new("ShaderNodeMath") for _ in range(3))
        above.operation, below.operation, both.operation = "MULTIPLY", "ADD", "DIVIDE"
        links.new(amount, above.inputs[0])
        links.new(amount, below.inputs[0])
        above.inputs[1].default_value, below.inputs[1].default_value = 2, 1
        links.new(above.outputs[0], both.inputs[0])
        links.new(below.outputs[0], both.inputs[1])
        amount = both.outputs[0]
    mix = nodes.new("ShaderNodeMixShader")
    links.new(amount, mix.inputs[0])
    links.new(through.outputs[0], mix.inputs[1])
    links.new(shine.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], output.inputs["Surface"])
    if hasattr(material, "surface_render_method"):
        material.surface_render_method = "BLENDED"


def light_through(material, d):
    """Solid glass bends what is seen through it, but lets light pass instead of casting a solid
    shadow: caustics are far too noisy."""
    nodes, links = material.node_tree.nodes, material.node_tree.links
    output = next((n for n in nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
    if not output or not output.inputs["Surface"].links:
        return
    surface = output.inputs["Surface"].links[0].from_socket
    path = nodes.new("ShaderNodeLightPath")
    either = nodes.new("ShaderNodeMath")
    either.operation = "MAXIMUM"
    links.new(path.outputs["Is Shadow Ray"], either.inputs[0])
    links.new(path.outputs["Is Diffuse Ray"], either.inputs[1])
    clear = nodes.new("ShaderNodeBsdfTransparent")
    clear.inputs[0].default_value = (*[0.92 * math.sqrt(linear(c)) for c in d.get("color", (1, 1, 1))], 1)
    mix = nodes.new("ShaderNodeMixShader")
    links.new(either.outputs[0], mix.inputs[0])
    links.new(surface, mix.inputs[1])
    links.new(clear.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], output.inputs["Surface"])


def set_glowing():
    """Bulbs and diffusers are dimmed like the lamps, and do not cast a shadow of the lamp that
    sits inside them."""
    for m in bpy.data.materials:
        d = plain(m.get("bidcad_material"))
        if not d or not m.node_tree:
            continue
        lamp = d.get("emissionStrength", 0) > 0 and max(d.get("emission", (0,))) > 0
        if not lamp and not any(l.get("glow") for l in d.get("layers", ())):
            continue
        nodes, links = m.node_tree.nodes, m.node_tree.links
        for n in nodes:
            if "Emission Strength" in n.inputs:
                n.inputs["Emission Strength"].default_value *= SETTINGS["lamps"]
        output = next((n for n in nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
        if not output or not output.inputs["Surface"].links:
            continue
        surface = output.inputs["Surface"].links[0].from_socket
        mix = nodes.new("ShaderNodeMixShader")
        links.new(nodes.new("ShaderNodeLightPath").outputs["Is Shadow Ray"], mix.inputs[0])
        links.new(surface, mix.inputs[1])
        links.new(nodes.new("ShaderNodeBsdfTransparent").outputs[0], mix.inputs[2])
        links.new(mix.outputs[0], output.inputs["Surface"])


def set_glass():
    """Window panes, sheets and solid glass, each as it lets light through."""
    made = {}
    for mesh in list(bpy.data.meshes):
        for slot, m in enumerate(list(mesh.materials)):
            d = plain(m.get("bidcad_material")) if m else None
            if not d or d.get("transmission", 0) < 0.5 or not m.node_tree:
                continue
            thick = glass_thickness(mesh, slot)
            clear = d.get("roughness", 0) < 0.22
            kind = "solid" if thick >= PANE or not clear else "sheet" if thick < 1e-5 else "pane"
            if (m, kind) not in made:
                new = m.copy()
                new.name = "%s (%s)" % (m.name, kind)
                if kind == "solid":
                    light_through(new, d)
                else:
                    pane(new, d, kind == "sheet")
                    new["bidcad_pane"] = True
                made[m, kind] = new
            mesh.materials[slot] = made[m, kind]
    for m in {m for m, _ in made}:
        if m.users == 0:
            bpy.data.materials.remove(m)


def picture_size(args):
    """Width and height of the picture in pixels."""
    if not args.size:
        return SETTINGS["width"], SETTINGS["height"]
    size = re.fullmatch(r"(\d{1,5})[xX](\d{1,5})", args.size)
    if not size or not all(16 <= int(v) <= 32768 for v in size.groups()):
        fail("--size must look like 1920x1080.")
    return int(size[1]), int(size[2])


def share_across(args):
    """How much of what a camera sees across is in the picture: one narrower than 4:3 is the middle of
    the view, and does not see more above and below."""
    width, height = picture_size(args)
    return min(1.0, width / height * 3 / 4)


def narrowed(angle, share):
    return 2 * math.atan(math.tan(angle / 2) * share)


def set_cameras(scene, objects, wanted, moving, share):
    """Exact lenses, and the camera to render from. Returns its brightness in stops."""
    cameras = [o for o in objects if o.type == "CAMERA"]
    low, high = Vector(SETTINGS["low"]), Vector(SETTINGS["high"])
    size = max((high - low).length, 1.0)
    for o in cameras:
        d = {} if o in moving else plain(o.get("bidcad_camera")) or {}
        o.data.sensor_fit = "HORIZONTAL"
        if d.get("ortho", 0) > 0:
            o.data.type = "ORTHO"
            o.data.ortho_scale = d["ortho"] * share
        elif d:
            o.data.type = "PERSP"
            o.data.angle_x = narrowed(min(max(d["fov"], 0.01), 3.1), share)
        o.data.clip_start = 0.02
        o.data.clip_end = max(1000.0, size * 30)
    if wanted:
        chosen = next((o for o in cameras if o.name.lower() == wanted.lower()), None)
        if not chosen:
            fail("there is no camera named %s. Cameras: %s" % (wanted, ", ".join(o.name for o in cameras) or "none"))
    else:
        still = [o for o in cameras if o not in moving]
        chosen = next((o for o in still if o.get("bidcad_handle") == SETTINGS["camera"]), (still or cameras or [None])[0])
    if not chosen:
        # No camera in the model: look at all of it from above a corner.
        data = bpy.data.cameras.new("Camera")
        data.sensor_fit = "HORIZONTAL"
        data.angle_x = math.radians(50)
        data.clip_end = max(1000.0, size * 30)
        chosen = bpy.data.objects.new("Camera", data)
        view = Vector((0.55, -0.72, 0.42)).normalized()
        chosen.location = (low + high) / 2 + view * size * 1.15
        chosen.rotation_mode = "QUATERNION"
        chosen.rotation_quaternion = view.to_track_quat("Z", "Y")
        collection(scene, "Cameras").objects.link(chosen)
    scene.camera = chosen
    exposure = (plain(chosen.get("bidcad_camera")) or {}).get("exposure", 1.0)
    return math.log2(exposure) if exposure > 0 else 0.0


def read_tours(path):
    """The movement of the tours as BidCad wrote it: seconds, places, turns and angles by camera,
    and what opens: seconds and values of each part by its object and number.
    Read here and not by the importer, which turns the axes of every node of the file."""
    with open(path, "rb") as file:
        data = file.read()
    size = int.from_bytes(data[12:16], "little")
    doc = json.loads(data[20:20 + size])
    start = 20 + size + 8

    def numbers(index, wide):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        got = numpy.frombuffer(data, "<f4", a["count"] * wide, start + view.get("byteOffset", 0))
        return got.reshape(-1, wide).tolist()

    tours = {}
    for a in doc.get("animations", []):
        place, turn = (a["samplers"][c["sampler"]] for c in a["channels"][:2])
        leaves = {}
        for c in a["channels"][2:]:
            own = doc["nodes"][c["target"]["node"]].get("extras", {})
            s, path = a["samplers"][c["sampler"]], c["target"]["path"]
            key = (own.get("bidcad_handle"), own.get("bidcad_opens", {}).get("piece"))
            values = numbers(s["output"], 4 if path == "rotation" else 3)
            leaves.setdefault(key, []).append((path, [t[0] for t in numbers(s["input"], 1)], values))
        extras = doc["nodes"][a["channels"][0]["target"]["node"]].get("extras", {})
        if extras.get("bidcad_role") == "tour":
            tours[extras["bidcad_handle"]] = (
                [t[0] for t in numbers(place["input"], 1)],
                numbers(place["output"], 3),
                numbers(turn["output"], 4),
                extras.get("bidcad_angles", []),
                {**{key: extras.get("bidcad_" + key, []) for key in ("focus", "exposure", "sun")}, "leaves": leaves},
            )
    return tours


def move_leaf(o, paths, rate):
    """A door, a drawer or a lid opens and closes in the timeline."""
    for path, times, values in paths:
        for time, v in zip(times, values):
            if path == "rotation":
                name, o.rotation_quaternion = "rotation_quaternion", (v[3], v[0], v[1], v[2])
            elif path == "scale":
                name, o.scale = "scale", v
            else:
                name, o.location = "location", v
            o.keyframe_insert(name, frame=1 + time * rate)


def set_tours(scene, objects, path, args):
    """The cameras of the tours move in the timeline. Returns those cameras."""
    moving = [o for o in objects if o.type == "CAMERA" and o.get("bidcad_role") == "tour"]
    tours = read_tours(path) if moving else {}
    rate, share = 30, share_across(args)
    if moving:
        scene.render.fps, scene.render.fps_base = rate, 1.0
        scene.frame_start = 1
    ends = {}
    for o in moving:
        times, places, turns, angles, more = tours[o["bidcad_handle"]]
        o.animation_data_clear()
        # The importer numbers names that nodes of the file share.
        o.name = o.data.name
        o.rotation_mode = "QUATERNION"
        o.scale = (1, 1, 1)
        o.data.sensor_fit = "HORIZONTAL"
        for i, (time, place, turn) in enumerate(zip(times, places, turns)):
            frame = 1 + time * rate
            o.location = place
            o.rotation_quaternion = (turn[3], turn[0], turn[1], turn[2])
            o.keyframe_insert("location", frame=frame)
            o.keyframe_insert("rotation_quaternion", frame=frame)
            if i < len(angles):
                o.data.angle_x = narrowed(angles[i], share)
                if len(angles) > 1:
                    o.data.keyframe_insert("lens", frame=frame)
            if i < len(more["focus"]):
                sharp, stop = more["focus"][i]
                o.data.dof.use_dof = True
                # Nothing turns the blur off for a moment: an opening this small does.
                o.data.dof.focus_distance, o.data.dof.aperture_fstop = max(sharp, 0.01), stop if stop > 0 else 128.0
                o.data.dof.keyframe_insert("focus_distance", frame=frame)
                o.data.dof.keyframe_insert("aperture_fstop", frame=frame)
        # The last position is where the tour ends: the frame before it is the last one shown.
        ends[o] = max(1, round(times[-1] * rate))
    if moving:
        wanted = next((o for o in moving if args.tour and o.name.lower() == args.tour.lower()), None)
        scene.frame_end = ends[wanted] if wanted else max(ends.values())
        # One sun and one exposure: those of the tour that was asked for.
        times, _, _, _, more = tours[(wanted or moving[0])["bidcad_handle"]]
        sun = next((o for o in scene.objects if o.type == "LIGHT" and o.name == "Sun"), None)
        for time, direction in zip(times, more["sun"] if sun else []):
            sun.rotation_quaternion = Vector(direction).to_track_quat("Z", "Y")
            sun.keyframe_insert("rotation_quaternion", frame=1 + time * rate)
        for o in objects:
            if opens(o):
                move_leaf(o, more["leaves"].get((o.get("bidcad_handle"), plain(o["bidcad_opens"]).get("piece")), []), rate)
        for time, stops in zip(times, more["exposure"]):
            scene.view_settings.exposure = stops - SETTINGS["exposure"]
            scene.view_settings.keyframe_insert("exposure", frame=1 + time * rate)
    if args.frame is not None:
        scene.frame_set(min(max(args.frame, scene.frame_start), scene.frame_end))
    elif moving:
        scene.frame_set(1)
    return moving


def set_render(scene, args):
    r = scene.render
    r.engine = "CYCLES"
    r.resolution_x, r.resolution_y = picture_size(args)
    r.resolution_percentage = 100
    if args.threads:
        r.threads_mode = "FIXED"
        r.threads = max(1, min(args.threads, 1024))
    c = scene.cycles
    c.samples = max(1, args.samples or SETTINGS["samples"])
    c.preview_samples = min(c.samples, 64)
    c.use_adaptive_sampling = True
    c.use_denoising = True
    try:
        c.denoiser = "OPENIMAGEDENOISE"
    except TypeError:
        # A build without a denoiser: the picture keeps its grain.
        c.use_denoising = False
    c.max_bounces, c.diffuse_bounces, c.glossy_bounces = 12, 6, 6
    c.transmission_bounces, c.transparent_max_bounces = 12, 64
    c.sample_clamp_indirect = 8.0
    c.caustics_reflective = c.caustics_refractive = False
    scene.unit_settings.system = "METRIC"


def seen_through(scene, panes):
    """For every pixel of the picture, rows from the top: whether it shows the open air (the sky,
    or what is behind one of `panes`), whether it shows the sky, and how many faces of `panes`
    are in between."""
    r, camera = scene.render, scene.camera
    width, height = r.resolution_x, r.resolution_y
    outside, sky, faces = (numpy.zeros((height, width), dtype=t) for t in (bool, bool, int))
    graph = bpy.context.evaluated_depsgraph_get()
    place, turn = camera.matrix_world.translation, camera.matrix_world.to_3x3()
    flat = camera.data.type == "ORTHO"
    half = camera.data.ortho_scale / 2 if flat else math.tan(camera.data.angle_x / 2)
    for y in range(height):
        for x in range(width):
            across, up = ((x + 0.5) * 2 / width - 1) * half, (1 - (y + 0.5) * 2 / height) * half * height / width
            start = place + turn @ Vector((across, up, 0)) if flat else place
            way = (turn @ Vector((0, 0, -1) if flat else (across, up, -1))).normalized()
            for _ in range(32):
                hit, at, _, face, thing, _ = scene.ray_cast(graph, start, way)
                if not hit:
                    outside[y, x] = sky[y, x] = True
                    break
                slot = thing.data.polygons[face].material_index if thing.type == "MESH" else 0
                if (thing.name, slot) in panes:
                    outside[y, x] = True
                    faces[y, x] += 1
                elif not is_clear(thing, slot):
                    break
                start = at + way * 2e-4
    return outside, sky, faces


def is_clear(thing, slot):
    m = thing.material_slots[slot].material if slot < len(thing.material_slots) else None
    return bool(m and m.get("bidcad_pane"))


# Most faces of glass in one mesh that are looked at.
MOST_FACES = 60000


def panes(mesh, slot):
    """The single panes of one material of a mesh, each as its middle and its direction: faces
    that share corners belong together. (A wall may hold the glass of all its windows.)"""
    faces = [p for p in mesh.polygons if p.material_index == slot][:MOST_FACES]
    group, first = list(range(len(faces))), {}

    def root(i):
        while group[i] != i:
            group[i] = group[group[i]]
            i = group[i]
        return i

    for i, face in enumerate(faces):
        for v in face.vertices:
            # (Half a millimetre.)
            a, b = root(i), root(first.setdefault(tuple(round(x * 2000) for x in mesh.vertices[v].co), i))
            group[max(a, b)] = min(a, b)
    parts = {}
    for i, face in enumerate(faces):
        parts.setdefault(root(i), []).append(face)
    for part in parts.values():
        normal = max(part, key=lambda f: f.area).normal
        points = [mesh.vertices[v].co for f in part for v in f.vertices]
        side = Vector((-normal.y, normal.x, 0.0))
        if side.length < 0.1:
            continue
        side.normalize()
        up = normal.cross(side)
        spans = [(min(d), max(d)) for d in ([p.dot(axis) for p in points] for axis in (normal, side, up))]
        thick, wide, high = (b - a for a, b in spans)
        if min(wide, high) < 0.1 or thick > 0.2 * min(wide, high):
            continue
        yield sum((axis * ((a + b) / 2) for axis, (a, b) in zip((normal, side, up), spans)), Vector()), normal


def windows(scene, objects):
    """The panes in outer walls: they see far on one side and hardly on the other. Names of
    objects with the number of the material."""
    graph = bpy.context.evaluated_depsgraph_get()

    def free(at, n):
        """How many of twenty rays meet nothing where a room would have walls."""
        flat = Vector((n.x, n.y, 0)).normalized()
        side = Vector((-flat.y, flat.x, 0))
        return sum(
            not scene.ray_cast(graph, at + n * 0.03, (flat * a + side * b) * c + Vector((0, 0, up)), distance=far)[0]
            for a, b in ((1, 0), (0.87, -0.5), (0.94, 0.34), (0.5, 0.87), (0.5, -0.87))
            for c, up, far in ((0.98, -0.2, 12), (0.99, 0.14, 12), (0.9, 0.44, 5), (0.64, 0.77, 3.5)))

    found = set()
    for o in objects:
        if o.type != "MESH":
            continue
        for slot in range(len(o.material_slots)):
            if not is_clear(o, slot):
                continue
            for middle, normal in panes(o.data, slot):
                n = (o.matrix_world.to_3x3() @ normal).normalized()
                if abs(n.z) > 0.9:
                    continue
                at = o.matrix_world @ middle
                counts = free(at, n), free(at, -n)
                if max(counts) >= 5 and min(counts) * 2 <= max(counts):
                    found.add((o.name, slot))
                    break
    return found


def small_picture(scene):
    """Light and the colours of things without it, rows from the top, in a small picture."""
    import OpenImageIO

    r, c, layer = scene.render, scene.cycles, bpy.context.view_layer
    kept = [(o, k, getattr(o, k)) for o, k in (
        (r, "resolution_x"), (r, "resolution_y"), (r, "filepath"), (r, "use_file_extension"), (c, "samples"), (c, "use_adaptive_sampling"),
        (layer.cycles, "denoising_store_passes"), (r.image_settings, "media_type"), (r.image_settings, "file_format"),
        (r.image_settings, "color_depth")) if hasattr(o, k)]
    folder = tempfile.mkdtemp(prefix="bidcad-")
    try:
        k = 192 / max(r.resolution_x, r.resolution_y)
        r.resolution_x, r.resolution_y = max(16, round(r.resolution_x * k)), max(16, round(r.resolution_y * k))
        c.samples, c.use_adaptive_sampling = 48, False
        layer.cycles.denoising_store_passes = True
        if hasattr(r.image_settings, "media_type"):
            r.image_settings.media_type = "MULTI_LAYER_IMAGE"
        r.image_settings.file_format, r.image_settings.color_depth = "OPEN_EXR_MULTILAYER", "32"
        r.filepath, r.use_file_extension = os.path.join(folder, "light.exr"), False
        bpy.ops.render.render(write_still=True)
        image = OpenImageIO.ImageInput.open(r.filepath)
        if not image:
            raise OSError(OpenImageIO.geterror())
        spec = image.spec()
        pixels = numpy.asarray(image.read_image(OpenImageIO.FLOAT)).reshape(spec.height, spec.width, spec.nchannels)
        image.close()

        def layer_of(name):
            return pixels[:, :, [next(i for i, n in enumerate(spec.channelnames) if n.endswith(name + end)) for end in (".R", ".G", ".B")]]

        return layer_of("Combined").astype(float), layer_of("Denoising Albedo").astype(float)
    finally:
        for o, name, value in kept:
            setattr(o, name, value)
        shutil.rmtree(folder, ignore_errors=True)


# How BidCad balances and exposes a picture. The same numbers as in its own renderer.
# How much of the colour of the light is taken out, and how much of that outside.
BALANCE = 0.8
OPEN = 0.35
MOST = 6.0
# How much brighter than the room the view through a window stays, and what is taken of the rest.
VIEW = 0.45
VIEW_TAKEN = 0.9
# Light so far above the usual is held back, by so much.
FREE = 0.9
TAKEN = 0.55
# Brightness of a picture, of what is lit in a room, and how much of a difference is made up for.
KEY = 0.34
NORMAL = 0.5
ROOM = 0.76
LAMPLIGHT = 0.4
ADAPT = 0.88
FIXED = 0.62
# Tones are as they are up to the first, and reach white at the second.
BEND = 0.70
WHITE = 9.0


def develop(scene, objects):
    """What BidCad finds for a picture, measured in a small one, as a photographer would: the
    colour of the light, most of which is taken away so that white walls look white; the
    brightness; and the light behind the windows, which is brought closer to that of the room.
    Returns the factor for light, the factors for red, green and blue, the brightness (as a
    logarithm) beyond which light is held back, and the colour of the view."""
    even = (1.0, 1.0, 1.0)
    plain_result = FIXED, even, math.inf, None
    weights = numpy.array((0.2126, 0.7152, 0.0722))
    panes = windows(scene, objects)
    try:
        light, own = small_picture(scene)
    except (ImportError, RuntimeError, OSError, StopIteration, ValueError) as error:
        print("BidCad: the brightness could not be measured: %s" % error, file=sys.stderr)
        return plain_result
    r = scene.render
    size = r.resolution_x, r.resolution_y
    r.resolution_x, r.resolution_y = light.shape[1], light.shape[0]
    try:
        outside, sky, faces = seen_through(scene, panes)
    finally:
        r.resolution_x, r.resolution_y = size
    graph = bpy.context.evaluated_depsgraph_get()
    indoors = scene.ray_cast(graph, scene.camera.matrix_world.translation, Vector((0, 0, 1)), distance=12)[0]
    light = numpy.where(numpy.isfinite(light), numpy.maximum(light, 0), 0)
    lum = light @ weights
    logs = numpy.log(numpy.maximum(lum, 1e-12))
    share = outside.mean()
    known = indoors and 1e-4 < share < 0.9
    counted = numpy.sort(logs[(lum > 0) & ~(outside & known)])
    if not len(counted):
        return plain_result
    middle = counted[len(counted) // 10:max(len(counted) - len(counted) // 4, len(counted) // 10 + 1)].mean()
    if known:
        part = outside.astype(float)
    else:
        part = numpy.clip(logs - middle - 1, 0, 1)
        part = part * part * (3 - 2 * part)
    # The colour of the light: that of the picture with the colour of the things divided out.
    # Dark things show reflections, and saturated ones hide it.
    usable = ~sky & (own.max(axis=2) >= 0.06) & (own.min(axis=2) >= 0.01)
    falling = light / numpy.maximum(own, 0.01)
    bright = falling @ weights
    usable &= bright > 1e-9
    sure = numpy.where(usable, own.min(axis=2) / numpy.maximum(own.max(axis=2), 1e-6), 0)
    chroma = falling / numpy.maximum(bright, 1e-9)[:, :, None]

    def gain(weight):
        weight = weight * sure
        if weight.sum() <= 0.004 * weight.size:
            return None
        color = (chroma * weight[:, :, None]).sum(axis=(0, 1)) / weight.sum()
        g = numpy.clip(numpy.maximum(color, 1e-4) ** -(BALANCE * (1 if indoors else OPEN)), 1 / MOST, MOST)
        return g * (color @ weights) / (color * g @ weights)

    near, far = gain(1 - part), gain(part)
    near = next((g for g in (near, far) if g is not None), numpy.ones(3))
    far = near if far is None else far
    # How much too bright the view is.
    view = VIEW_TAKEN * max((logs * part).sum() / part.sum() - middle - VIEW, 0) if known else 0
    over = numpy.maximum(logs - middle - FREE, 0)
    over = TAKEN * over * over / (over + 0.4)
    held = view * part + over * (1 - part) if known else over
    light = light * (near * (1 - part[:, :, None]) + far * part[:, :, None]) * numpy.exp(-held)[:, :, None]
    lum = light @ weights

    def usual(values):
        """The logarithmic mean without the darkest and brightest parts."""
        values = numpy.sort(values[numpy.isfinite(values) & (values > 0)])
        values = values[len(values) // 10:max(len(values) - len(values) // 8, len(values) // 10 + 1)]
        return math.exp(numpy.log(numpy.maximum(values, 1e-7)).mean())

    # A room is measured by the light on things, so that a dark room stays dark; everything else
    # by its own brightness.
    of_things = own @ weights
    lit = ~outside & (of_things > 0.08) & (lum > 0)
    if indoors and lit.sum() * 20 >= lit.size:
        factor = ROOM / LAMPLIGHT * (LAMPLIGHT / usual((lum / numpy.maximum(of_things, 0.08))[lit])) ** ADAPT
    else:
        factor = KEY / NORMAL * (NORMAL / usual(lum)) ** ADAPT
    if known and faces.any():
        # Every face of a pane gives its share.
        color = (far / near * math.exp(-view)) ** (1 / max(numpy.median(faces[faces > 0]), 1))
        view = panes, color
    else:
        view = None
    return factor, near, middle, view


def set_view(objects, panes, color):
    """What the camera sees in the windows, through the glass and mirrored in it, takes on a
    colour; the light that comes in and every other reflection stay as they are."""
    made = {}
    for o in objects:
        for slot in range(len(o.material_slots)):
            if (o.name, slot) not in panes:
                continue
            old = o.material_slots[slot].material
            if old not in made:
                m = made[old] = old.copy()
                m.name = old.name + " view"
                nodes, links = m.node_tree.nodes, m.node_tree.links
                seen = nodes.new("ShaderNodeLightPath").outputs["Is Camera Ray"]
                for n in [n for n in nodes if n.type in ("BSDF_TRANSPARENT", "BSDF_GLOSSY")]:
                    own = n.inputs["Color"].default_value[:3]
                    # own + (own * color - own) for rays of the camera.
                    mixed = nodes.new("ShaderNodeVectorMath")
                    mixed.operation = "MULTIPLY_ADD"
                    links.new(seen, mixed.inputs[0])
                    mixed.inputs[1].default_value = [a * b - a for a, b in zip(own, color)]
                    mixed.inputs[2].default_value = own
                    links.new(mixed.outputs[0], n.inputs["Color"])
            # The mesh may be shared with a window inside the house.
            o.material_slots[slot].link = "OBJECT"
            o.material_slots[slot].material = made[old]


def set_brightness(scene, factor, balance=(1.0, 1.0, 1.0), middle=math.inf):
    """Exposure, white balance and the curve of BidCad's pictures: tones as they are up to `BEND`,
    then bent to reach white at `WHITE`. Light far above `middle`, a logarithm of the light
    in the scene, is held back first."""
    end = 24.0
    exposure = min(max(factor, 1e-4), 10.0)
    scene.cycles.film_exposure = exposure
    view = scene.view_settings
    try:
        view.view_transform = "Standard"
        view.look = "None"
    except TypeError:
        # Another colour configuration: only the exposure can be set.
        return
    view.exposure, view.gamma = 0.0, 1.0
    view.use_curve_mapping = True
    curves = view.curve_mapping
    curves.use_clip = False
    curves.extend = "HORIZONTAL"
    # Bright colours keep their hue instead of turning yellow.
    curves.tone = "FILMLIKE"
    curves.black_level = (0, 0, 0)
    curves.white_level = [end * exposure / factor / g for g in balance]
    curve = curves.curves[3]

    def tone(x):
        over = max(math.log(max(x, 1e-9) / factor) - middle - FREE, 0)
        x *= math.exp(-TAKEN * over * over / (over + 0.4))
        if x <= BEND:
            return x
        t, w = (x - BEND) / (1 - BEND), (WHITE - BEND) / (1 - BEND)
        return min(BEND + (1 - BEND) * t * (1 + t / (w * w)) / (1 + t), 1.0)

    curve.points[0].location, curve.points[-1].location = (0, 0), (1, 1)
    for x in (0.4, 0.5, 0.6, 0.7, 0.75, 0.8, 0.85, 0.9, 1.0, 1.1, 1.25, 1.4, 1.6, 1.9, 2.3, 3.0, 4.0, 5.5, 7.5, 10.0, 14.0, 19.0):
        curve.points.new(x / end, tone(x))
    for p in curve.points:
        p.handle_type = "VECTOR"
    curves.update()


def target(path, suffixes):
    """A full path in a folder that exists."""
    path = os.path.abspath(os.path.expanduser(path))
    if os.path.splitext(path)[1].lower() not in suffixes:
        fail("%s: the file name must end in %s." % (path, " or ".join(suffixes)))
    if not os.path.isdir(os.path.dirname(path)):
        fail("the folder %s does not exist." % os.path.dirname(path))
    return path


def show(scene):
    """In a window, look through the camera."""
    for window in getattr(bpy.context.window_manager, "windows", []):
        for area in window.screen.areas:
            if area.type == "VIEW_3D":
                area.spaces.active.region_3d.view_perspective = "CAMERA"
                area.spaces.active.shading.type = "MATERIAL"


def main():
    args = options()
    picture = target(args.render, (".png", ".jpg", ".exr")) if args.render else None
    blend = target(args.save, (".blend",)) if args.save else None
    path = model_path()
    if numpy is None:
        fail("this Blender has no numpy, which its glTF importer needs. Use the Blender of blender.org, or install numpy for Python.")
    scene = new_scene()
    objects = sort_objects(scene, import_model(path))
    straighten(objects)
    set_lights(objects)
    set_daylight(scene)
    set_glass()
    set_glowing()
    moving = set_tours(scene, objects, path, args)
    stops = set_cameras(scene, objects, args.tour or args.camera, moving, share_across(args)) + SETTINGS["exposure"] + args.exposure
    set_render(scene, args)
    factor, balance, middle, view = develop(scene, objects)
    if view:
        set_view(objects, *view)
    set_brightness(scene, factor * 2 ** min(max(stops, -20), 20), balance, middle)
    if blend:
        bpy.ops.wm.save_as_mainfile(filepath=blend)
        print("BidCad: saved " + blend)
    if picture:
        scene.render.image_settings.file_format = {".png": "PNG", ".jpg": "JPEG", ".exr": "OPEN_EXR"}[os.path.splitext(picture)[1].lower()]
        scene.render.filepath = picture
        scene.render.use_file_extension = False
        bpy.ops.render.render(write_still=True)
        if not os.path.isfile(picture):
            fail("the picture could not be written to " + picture)
        print("BidCad: rendered " + picture)
    if not bpy.app.background:
        show(scene)


if bpy is None:
    start_blender()
main()
