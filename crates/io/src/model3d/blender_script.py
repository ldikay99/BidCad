"""Opens a BidCad model in Blender (4.2 or newer), ready to render.

Keep this script and the .glb file of the same name in one folder.

    blender -P model.py                                 open the model
    blender -b -P model.py -- --render out.png          render without a window
    blender -b -P model.py -- --save out.blend          save a Blender file

After "--": --render FILE, --save FILE, --samples N, --threads N, --size WIDTHxHEIGHT and
--camera NAME.
"""

import argparse
import json
import math
import os
import re
import sys

import bpy
import numpy
from mathutils import Matrix, Vector

GLB = "@GLB@"
SETTINGS = json.loads("@SETTINGS@")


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
            light.shadow_soft_size = x
        if kind == "SPOT":
            light.spot_size = min(max(d["angle"], 0.02), math.pi)
            light.spot_blend = min(max(d["blend"], 0.0), 1.0)
        old = o.data
        o.data = light
        if old.users == 0:
            bpy.data.lights.remove(old)
        if kind == "AREA":
            # Lit panels are modelled; the lamp itself is not seen or mirrored.
            o.visible_camera = False
            o.visible_glossy = False


def warm(altitude):
    """Colour of direct sunlight: white high in the sky, orange near the horizon."""
    low = (1.0 - max(0.0, min(1.0, math.sin(altitude)))) ** 3
    return (1.0, 0.95 - 0.25 * low, 0.88 - 0.45 * low)


# The physical sky is far brighter than the lamps of a scene: this brings it to about a quarter of
# the sun's light on the ground, as on a clear day (measured with the sun 42 degrees high).
SKY_LEVEL = 0.07


def set_daylight(scene):
    direction = Vector(SETTINGS["sunDirection"])
    up = SETTINGS["sunAltitude"]
    if SETTINGS["sun"] and SETTINGS["sunPower"] > 0 and direction.z > 0:
        sun = bpy.data.lights.new("Sun", "SUN")
        sun.energy = SETTINGS["sunPower"]
        sun.angle = math.radians(0.53)
        sun.color = warm(up)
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
    sky = nodes.new("ShaderNodeTexSky")
    # The physical sky changed its name between Blender 4 and 5.
    kinds = [i.identifier for i in sky.bl_rna.properties["sky_type"].enum_items]
    sky.sky_type = next((k for k in ("MULTIPLE_SCATTERING", "NISHITA", "SINGLE_SCATTERING") if k in kinds), kinds[0])
    # The sun itself is the lamp above: sharper shadows and less noise.
    sky.sun_disc = False
    sky.sun_elevation = max(0.0, min(math.pi / 2, up))
    # Measured clockwise from +Y.
    sky.sun_rotation = math.atan2(direction.x, direction.y)
    links.new(sky.outputs[0], background.inputs[0])
    background.inputs[1].default_value = SKY_LEVEL * SETTINGS["skyStrength"]


def set_glass():
    """Glass lets sunlight through instead of casting a solid shadow."""
    for m in bpy.data.materials:
        d = plain(m.get("bidcad_material"))
        if not d or d.get("transmission", 0) < 0.5 or not m.node_tree:
            continue
        nodes, links = m.node_tree.nodes, m.node_tree.links
        output = next((n for n in nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
        if not output or not output.inputs["Surface"].links:
            continue
        surface = output.inputs["Surface"].links[0].from_socket
        path = nodes.new("ShaderNodeLightPath")
        clear = nodes.new("ShaderNodeBsdfTransparent")
        tint = [0.5 + 0.5 * (c ** 2.2) for c in d.get("color", (1, 1, 1))]
        clear.inputs[0].default_value = (*tint, 1)
        mix = nodes.new("ShaderNodeMixShader")
        links.new(path.outputs["Is Shadow Ray"], mix.inputs[0])
        links.new(surface, mix.inputs[1])
        links.new(clear.outputs[0], mix.inputs[2])
        links.new(mix.outputs[0], output.inputs["Surface"])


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


def set_render(scene, args, stops):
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
    c.transmission_bounces, c.transparent_max_bounces = 12, 24
    c.sample_clamp_indirect = 8.0
    c.caustics_reflective = c.caustics_refractive = False
    view = scene.view_settings
    for name in ("AgX", "Filmic", "Standard"):
        try:
            view.view_transform = name
            break
        except TypeError:
            continue
    view.exposure = max(-32.0, min(32.0, SETTINGS["exposure"] + stops))
    scene.unit_settings.system = "METRIC"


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
    scene = new_scene()
    objects = sort_objects(scene, import_model(path))
    straighten(objects)
    set_lights(objects)
    set_daylight(scene)
    set_glass()
    set_render(scene, args, set_cameras(scene, objects, args.camera))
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


main()
