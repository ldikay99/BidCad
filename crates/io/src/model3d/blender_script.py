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
    for o in objects:
        if o.type == "MESH":
            o.matrix_world = o.matrix_world @ turn.inverted()


def set_lights(objects):
    """Lamps with their exact power and shape: glTF has no area lights."""
    for o in objects:
        if o.type != "LIGHT" or "bidcad_light" not in o:
            continue
        d = plain(o["bidcad_light"])
        kind = d["kind"].upper()
        light = bpy.data.lights.new(o.data.name, kind)
        light.energy = d["power"]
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
            light.energy = d["power"] / max((1 - (inner + outer) / 2) / 2, 1e-5)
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
    """Bulbs and diffusers do not cast a shadow of the lamp that sits inside them."""
    for m in bpy.data.materials:
        d = plain(m.get("bidcad_material"))
        if not d or d.get("emissionStrength", 0) <= 0 or max(d.get("emission", (0,))) <= 0 or not m.node_tree:
            continue
        nodes, links = m.node_tree.nodes, m.node_tree.links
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
                made[m, kind] = new
            mesh.materials[slot] = made[m, kind]
    for m in {m for m, _ in made}:
        if m.users == 0:
            bpy.data.materials.remove(m)


def set_cameras(scene, objects, wanted):
    """Exact lenses, and the camera to render from. Returns its brightness in stops."""
    cameras = [o for o in objects if o.type == "CAMERA"]
    low, high = Vector(SETTINGS["low"]), Vector(SETTINGS["high"])
    size = max((high - low).length, 1.0)
    for o in cameras:
        d = plain(o.get("bidcad_camera")) or {}
        o.data.sensor_fit = "HORIZONTAL"
        if d.get("ortho", 0) > 0:
            o.data.type = "ORTHO"
            o.data.ortho_scale = d["ortho"]
        elif d:
            o.data.type = "PERSP"
            o.data.angle_x = min(max(d["fov"], 0.01), 3.1)
        o.data.clip_start = 0.02
        o.data.clip_end = max(1000.0, size * 30)
    if wanted:
        chosen = next((o for o in cameras if o.name.lower() == wanted.lower()), None)
        if not chosen:
            fail("there is no camera named %s. Cameras: %s" % (wanted, ", ".join(o.name for o in cameras) or "none"))
    else:
        chosen = next((o for o in cameras if o.get("bidcad_handle") == SETTINGS["camera"]), cameras[0] if cameras else None)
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


def set_render(scene, args):
    r = scene.render
    r.engine = "CYCLES"
    r.resolution_x, r.resolution_y, r.resolution_percentage = SETTINGS["width"], SETTINGS["height"], 100
    if args.size:
        size = re.fullmatch(r"(\d{1,5})[xX](\d{1,5})", args.size)
        if not size or not all(16 <= int(v) <= 32768 for v in size.groups()):
            fail("--size must look like 1920x1080.")
        r.resolution_x, r.resolution_y = int(size[1]), int(size[2])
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


def measured_exposure(scene):
    """The factor for light that BidCad finds for a picture: its mean brightness, without the
    darkest and brightest parts, is brought to a mid tone; dark scenes stay a little dark.
    Measured in a small picture."""
    r, c = scene.render, scene.cycles
    kept = [(o, k, getattr(o, k)) for o, k in (
        (r, "resolution_x"), (r, "resolution_y"), (r, "filepath"), (r, "use_file_extension"), (c, "samples"), (c, "use_adaptive_sampling"),
        (r.image_settings, "file_format"), (r.image_settings, "color_mode"), (r.image_settings, "color_depth"))]
    folder = tempfile.mkdtemp(prefix="bidcad-")
    image = None
    try:
        k = 192 / max(r.resolution_x, r.resolution_y)
        r.resolution_x, r.resolution_y = max(16, round(r.resolution_x * k)), max(16, round(r.resolution_y * k))
        c.samples, c.use_adaptive_sampling = 48, False
        r.image_settings.file_format, r.image_settings.color_mode, r.image_settings.color_depth = "OPEN_EXR", "RGB", "32"
        r.filepath, r.use_file_extension = os.path.join(folder, "light.exr"), False
        bpy.ops.render.render(write_still=True)
        image = bpy.data.images.load(r.filepath)
        pixels = numpy.empty(len(image.pixels), dtype=numpy.float32)
        image.pixels.foreach_get(pixels)
        light = pixels.reshape(-1, image.channels)[:, :3] @ numpy.array((0.2126, 0.7152, 0.0722))
        light = numpy.sort(light[numpy.isfinite(light) & (light > 0)])
        if not len(light):
            return 0.62
        middle = light[len(light) // 10:max(len(light) - len(light) // 8, len(light) // 10 + 1)]
        return 0.68 * (0.5 / math.exp(numpy.log(numpy.maximum(middle, 1e-7)).mean())) ** 0.88
    except (RuntimeError, OSError) as error:
        print("BidCad: the brightness could not be measured: %s" % error, file=sys.stderr)
        return 0.62
    finally:
        if image:
            bpy.data.images.remove(image)
        for o, name, value in kept:
            setattr(o, name, value)
        shutil.rmtree(folder, ignore_errors=True)


def set_brightness(scene, factor):
    """Exposure and the curve of BidCad's pictures: tones as they are up to 0.7, then bent to reach
    white at 9 times white."""
    bend, white = 0.70, 9.0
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
    curves.white_level = [white * exposure / factor] * 3
    curve = curves.curves[3]

    def tone(x):
        if x <= bend:
            return x
        t, w = (x - bend) / (1 - bend), (white - bend) / (1 - bend)
        return min(bend + (1 - bend) * t * (1 + t / (w * w)) / (1 + t), 1.0)

    curve.points[0].location, curve.points[-1].location = (0, 0), (1, 1)
    for x in (0.7, 0.75, 0.8, 0.85, 0.9, 1.0, 1.1, 1.25, 1.4, 1.6, 1.9, 2.3, 3.0, 4.0, 5.5, 7.0):
        curve.points.new(x / white, tone(x))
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
    stops = set_cameras(scene, objects, args.camera) + SETTINGS["exposure"] + args.exposure
    set_render(scene, args)
    set_brightness(scene, measured_exposure(scene) * 2 ** min(max(stops, -20), 20))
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
