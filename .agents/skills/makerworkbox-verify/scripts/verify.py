"""Capture a native Maker Workbox fixture and check its actual output files."""
import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import struct
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET
import zipfile

ACCESSORIES = {
    "socket-test-fit": ("socket", (40, 15.3, 2.2)),
    "socket-negative": ("negative", (36.3, 11.3, 1.2)),
    "vertical-socket-test-fit": ("vertical", (40.4, 2.4, 16.3)),
    "vertical-socket-negative": ("vertical-negative", (36.6, 1.4, 12.7)),
    "label-spacer": ("spacer", (36, 11, .2)),
}

FIXTURES = {
    **{name: ["--labels", "--accessory="+name] for name in ACCESSORIES},
    "bins": [], "hf": ["--hf"], "queue": ["--queue"],
    "labels": ["--labels"], "grid": ["--labels", "--label-grid"],
    "emboss": ["--labels", "--label-emboss"],
    "plates": ["--labels", "--label-plates"],
    "cuts": ["--cuts"], "linear": ["--cuts", "--linear"],
    "layout": ["--layout", "--hf", "--3d"], "baseplates": ["--baseplate"],
    "scad": ["--scad"], "section": ["--scad", "--section"],
    "parts": ["--scad", "--part-drag"], "files": ["--scad", "--files"],
    "check": ["--scad", "--print-check", "--focus-finding"],
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def accessory(folder, project, fixture):
    part, expected = ACCESSORIES[fixture]
    require(project["version"] == 11 and project["accessory"] ==
            {"part": part, "width": 1, "thickness": .2}, "Wrong saved accessory")
    with zipfile.ZipFile(folder / "accessory.3mf") as archive:
        model = ET.fromstring(archive.read("3D/3dmodel.model"))
    require(model.get("unit") == "millimeter", "Expected millimeters")
    obj, = model.findall("{*}resources/{*}object")
    item, = model.findall("{*}build/{*}item")
    require(item.get("objectid") == obj.get("id") and not item.get("transform"), "Unexpected assembly")
    vertices = [tuple(float(v.get(k)) for k in "xyz") for v in obj.findall(".//{*}vertex")]
    triangles = obj.findall(".//{*}triangle")
    stl = (folder / "accessory.stl").read_bytes()
    n, = struct.unpack_from("<I", stl, 80)
    require(n == len(triangles) > 0 and len(stl) == 84 + n * 50, "Incomplete STL")
    edges = Counter()
    for face, record in zip(triangles, struct.iter_unpack("<12fH", stl[84:]), strict=True):
        ids = [int(face.get(k)) for k in ("v1", "v2", "v3")]
        require(len(set(ids)) == 3 and min(ids) >= 0 and max(ids) < len(vertices), "Invalid indices")
        for j, index in enumerate(ids):
            edges[index, ids[(j+1) % 3]] += 1
            for i, value in enumerate(vertices[index]):
                require(abs(record[3+3*j+i] - value) < .0001, "STL and 3MF geometry differ")
    require(all(count == edges[b, a] == 1 for (a, b), count in edges.items()), "Open or non-manifold mesh")
    dims = [max(axis) - min(axis) for axis in zip(*vertices)]
    require(all(abs(a-b) < .001 for a,b in zip(dims, expected)), "Unexpected accessory dimensions")
    require(abs(min(z for _,_,z in vertices)) < .001, "Wrong bed height")
    print(fixture, expected, "mm,", n, "triangles, closed mesh")


def check_orca(folder, fixture):
    """Inspect the single component after applying both OrcaSlicer transforms."""
    def transform(points, node):
        matrix = list(map(float, node.attrib["transform"].split()))
        require(len(matrix) == 12 and all(map(math.isfinite, matrix)), "Invalid transform")
        return [tuple(sum(p[i] * matrix[3*i+j] for i in range(3)) + matrix[9+j]
                      for j in range(3)) for p in points]

    with zipfile.ZipFile(folder / "orca/checked.3mf") as z:
        model = ET.fromstring(z.read("3D/3dmodel.model"))
        require(model.get("unit") == "millimeter", "Unexpected slicer units")
        component, = model.findall(".//{*}component")
        item, = model.findall(".//{*}item")
        parent, = model.findall("{*}resources/{*}object")
        require(parent.get("id") == item.get("objectid"), "Unlinked build item")
        path, = [v for k, v in component.attrib.items() if k.endswith("}path")]
        obj, = ET.fromstring(z.read(path.lstrip("/"))).findall("{*}resources/{*}object")
        require(obj.get("id") == component.get("objectid"), "Unlinked component")
    vertices = [tuple(float(v.get(k)) for k in "xyz") for v in obj.findall(".//{*}vertex")]
    placed = transform(transform(vertices, component), item)
    dims = [max(axis) - min(axis) for axis in zip(*placed)]
    require(len(dims) == 3 and all(abs(a-b) < .001 for a,b in zip(dims, ACCESSORIES[fixture][1])),
            "Slicer changed the part dimensions")
    require(abs(min(p[2] for p in placed)) < .001, "Slicer part is off the bed")
    with (folder / "accessory.stl").open("rb") as source:
        count, = struct.unpack_from("<I", source.read(84), 80)
    require(count == len(obj.findall(".//{*}triangle")), "Slicer changed the triangle count")
    print("OrcaSlicer round trip", [round(v, 4) for v in dims], "mm,", count, "triangles")


def label(folder, project, fixture):
    require(project["version"] == 10 and len(project["labels"]) == 1, "Wrong label fixture")
    row = project["labels"][0]
    require(row["text1"]["text"] == "M3" and row["hardware"] == "nut_nylon"
            and row["surface"] == "flush", "Expected the saved M3 lock nut label")
    with zipfile.ZipFile(folder / "labels.3mf") as archive:
        model = ET.fromstring(archive.read("3D/3dmodel.model"))
        config = ET.fromstring(archive.read("Metadata/model_settings.config"))
        profile = json.loads(archive.read("Metadata/project_settings.config"))
    for node in model.iter():
        node.tag = node.tag.split("}")[-1]
    require(model.get("unit") == "millimeter", "Wrong print unit")
    if fixture == "emboss":
        require(profile["filament_colour"] == ["#FFFFFF"], "Expected a single material")
        obj, = model.findall("resources/object")
        item, = model.findall("build/item")
        require(item.get("objectid") == obj.get("id"), "Wrong embossed object")
        vertices = [tuple(float(v.get(k)) for k in "xyz") for v in obj.findall("mesh/vertices/vertex")]
        faces = obj.findall("mesh/triangles/triangle")
        data = (folder / "label.stl").read_bytes()
        n, = struct.unpack_from("<I", data, 80)
        require(n == len(faces) > 0 and len(data) == 84 + n * 50, "Incomplete binary STL")
        low, high = [math.inf]*3, [-math.inf]*3
        for face, record in zip(faces, struct.iter_unpack("<12fH", data[84:]), strict=True):
            for j, key in enumerate(("v1", "v2", "v3")):
                index = int(face.get(key))
                require(0 <= index < len(vertices), "Invalid 3MF triangle")
                for i, value in enumerate(vertices[index]):
                    coord = record[3 + 3*j + i]
                    require(abs(coord - value) < .001, "STL and 3MF triangles disagree")
                    low[i], high[i] = min(low[i], coord), max(high[i], coord)
        require(abs(low[2]) < .001 and all(abs(b-a-size) < .001 for a,b,size in
                zip(low, high, [36,11,1.4])), "Expected one 36 × 11 × 1.4 mm embossed label")
        print(n, "matching embossed STL and 3MF triangles")
        return
    require(not (folder / "label.stl").exists(), "Flush labels require 3MF")
    colors = ["#FFFFFF", "#333333"]
    require(profile["filament_colour"] == colors, "Wrong filament palette")
    bases = model.find("resources/basematerials")
    require([b.get("displaycolor") for b in bases] == [c+"FF" for c in colors], "Wrong base colors")
    objects = {o.attrib["id"]: o for o in model.findall("resources/object")}
    items = model.findall("build/item")
    if fixture == "plates":
        require(row["qty"] == 3 and len(config.findall("plate")) == 2, "Expected three copies on two plates")
        require([len(p.findall("model_instance")) for p in config.findall("plate")] == [2, 1],
                "Unexpected label count per plate")
        require(len({i.get("objectid") for i in items}) == 1, "Copies must share one label")
        require([[float(x) for x in i.get("transform").split()][9:] for i in items]
                == [[5,30,0], [47.5,30,0], [113,30,0]], "Wrong 6.5 mm gap or plate offsets")
        item = items[0]
    else:
        item, = items
    transform = [float(v) for v in item.attrib["transform"].split()]
    require(transform == [1, 0, 0, 0, 1, 0, 0, 0, 1, 5, 30, 0], "Wrong M3 plate placement")
    parent = objects[item.attrib["objectid"]]
    children = parent.findall("components/component")
    require(all("transform" not in c.attrib for c in children), "Unexpected component transform")
    refs = [c.attrib["objectid"] for c in children]
    require(len(set(refs)) == len(refs) == 2, "Expected body and inlay")
    parts = {p.attrib["id"]: p for p in config.findall("object/part")}
    require(config.find("object").get("id") == parent.get("id") and set(parts) == set(refs),
            "Part metadata does not match build")
    for slot, ref in enumerate(refs):
        obj = objects[ref]
        require(obj.get("pid") == bases.get("id") and obj.get("pindex") == str(slot),
                "Wrong mesh material")
        extruder = parts[ref].find("metadata[@key='extruder']")
        require(extruder.get("value") == str(slot+1), "Wrong extruder")
        matrix = parts[ref].find("metadata[@key='matrix']")
        require([float(v) for v in matrix.attrib["value"].split()] ==
                [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], "Unexpected slicer transform")
        vertices = [tuple(float(v.attrib[k]) for k in "xyz")
                    for v in obj.findall("mesh/vertices/vertex")]
        faces = obj.findall("mesh/triangles/triangle")
        require(vertices and faces and all(math.isfinite(n) for v in vertices for n in v),
                "Empty or invalid mesh")
        for triangle in faces:
            ids = {int(triangle.attrib[k]) for k in ("v1", "v2", "v3")}
            require(len(ids) == 3 and min(ids) >= 0 and max(ids) < len(vertices), "Invalid triangle")
        x, y, z = zip(*vertices)
        require(abs(min(z)) <= .01 and abs(max(z) - (.4 if slot else 1.2)) <= .01,
                "Incorrect face-down layer heights")
        if not slot:
            require(abs(max(x)-min(x)-36) <= .01 and abs(max(y)-min(y)-11) <= .01,
                    "Wrong label dimensions")
        print("Extruder", slot+1, len(faces), "triangles, Z", min(z), max(z))


def cuts(folder, project, mode):
    doc = read(folder / "plan.json")
    job = read(folder / "cuts.cutcraft.json")
    require(project["cuts"]["job"] == doc["project"] == job and job["mode"] == mode,
            "Project and cutting plan disagree")
    plan = doc["plan"]
    require(not plan["unplaced"], "Unexpected unplaced parts")
    expected = Counter((i, n) for i, p in enumerate(job["parts"]) for n in range(1, p["quantity"]+1))
    actual = Counter()
    kerf = job["settings"]["kerf"]
    trim = job["settings"]["trim"]
    used = set()
    for layout in plan["layouts"]:
        require(0 <= layout["stock"] < len(job["stock"]), "Missing stock")
        stock = job["stock"][layout["stock"]]
        ids = {stock["id"] + ":" + str(n) for n in range(1, stock["quantity"]+1)}
        require(layout["instance"] in ids - used, "Duplicate or unknown stock instance")
        used.add(layout["instance"])
        bounds = layout["initial"]
        expected_bounds = (trim, 0 if mode == "linear" else trim, stock["length"]-2*trim,
                           1 if mode == "linear" else stock["width"]-2*trim)
        require(all(abs(bounds[k]-n) <= .001 for k, n in zip("xywh", expected_bounds)),
                "Usable stock disagrees with trim or stock size")
        rects = []
        for place in layout["placements"]:
            actual[place["part"], place["copy"]] += 1
            r = place["rect"]
            part = job["parts"][place["part"]]
            require(part["material"] == stock["material"] and part["thickness"] == stock["thickness"],
                    "Part assigned to incompatible stock")
            dims = (part["length"], 1 if mode == "linear" else part["width"])
            if place["rotated"]:
                dims = dims[::-1]
            require(abs(dims[0]-r["w"]) <= .001 and abs(dims[1]-r["h"]) <= .001,
                    "Placement disagrees with part dimensions")
            for a, size in (("x", "w"), ("y", "h")):
                require(0 < r[size] and bounds[a]-.001 <= r[a]
                        and r[a]+r[size] <= bounds[a]+bounds[size]+.001, "Part outside stock")
            for q in rects:
                require(any(u[a]+u[size]+kerf <= v[a]+.001
                            for u, v in ((r,q),(q,r)) for a, size in (("x","w"),("y","h"))),
                        "Overlap or insufficient kerf")
            rects.append(r)
    require(expected and actual == expected, "Wrong part quantities")
    print(mode, "placements", sum(actual.values()))


def inspect(desktop, folder, fixture):
    png = (folder / "bin.png").read_bytes()
    require(png[:8] == bytes.fromhex("89504e470d0a1a0a") and png[-8:-4] == b"IEND", "Incomplete screenshot")
    print("Screenshot", struct.unpack(">II", png[16:24]), folder / "bin.png")
    if "--scad" in FIXTURES[fixture]:
        print("SCAD capture only. Inspect the editor, viewport, and control state.")
        return
    project = read(folder / "bin.mwb")
    if fixture in ("bins", "hf", "queue"):
        args = ["pwsh", "-NoProfile", "-File", "verify-bin.ps1", str(folder)]
        if fixture != "bins":
            args.append("-" + fixture)
        subprocess.run(args, cwd=desktop, timeout=120, check=True)
        if fixture == "queue":
            subprocess.run(["pwsh", "-NoProfile", "-File", "verify-plates.ps1", str(folder)],
                           cwd=desktop, timeout=120, check=True)
    elif fixture in ACCESSORIES:
        accessory(folder, project, fixture)
    elif fixture in ("labels", "grid", "emboss", "plates"):
        label(folder, project, fixture)
    elif fixture in ("cuts", "linear"):
        cuts(folder, project, "linear" if fixture == "linear" else "sheet")
    elif fixture == "layout":
        require(project["layout"]["case"] and project["layout"]["tiles"], "Missing HF layout")
    else:
        print("Capture only. Inspect the workbench and its behavior separately.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture", choices=FIXTURES)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument("--compact", action="store_true")
    parser.add_argument("--light", action="store_true")
    parser.add_argument("--orca", type=Path, help="Installed OrcaSlicer CLI for an accessory round trip")
    args = parser.parse_args()
    if args.orca and (args.fixture not in ACCESSORIES or not args.orca.is_file()):
        parser.error("--orca requires an accessory fixture and a local OrcaSlicer executable")
    desktop = args.root.resolve() / "desktop"
    exe = desktop / "target/debug" / ("makerworkbox-desktop.exe" if sys.platform == "win32"
                                    else "makerworkbox-desktop")
    require(exe.is_file(), "Build the current desktop debug binary first.")
    name = "verify-" + args.fixture + "-" + uuid.uuid4().hex[:10]
    folder = desktop / "target" / name
    log = folder.with_suffix(".log")
    flags = FIXTURES[args.fixture] + ["--" + k for k in ("compact", "light") if getattr(args, k)]
    print("Evidence", log, flush=True)
    with log.open("xb") as stream:
        for cmd in (["git", "rev-parse", "HEAD"], ["git", "status", "--short"],
                    ["git", "-C", "../apps/cad/source", "rev-parse", "HEAD"]):
            subprocess.run(cmd, cwd=desktop, stdout=stream, check=True, timeout=15)
        with exe.open("rb") as binary:
            digest = hashlib.file_digest(binary, "sha256").hexdigest()
        stream.write((digest + " " + " ".join(flags) + "\n").encode())
        stream.flush()
        subprocess.run([exe, "--smoke", name, *flags], cwd=folder.parent, stdout=stream,
                       stderr=subprocess.STDOUT, timeout=45, check=True)
    inspect(desktop, folder, args.fixture)
    if args.orca:
        (folder / "orca").mkdir()
        with (folder / "orca.log").open("xb") as stream:
            subprocess.run([args.orca.resolve(), "--export-3mf", "checked.3mf", "--outputdir",
                            "orca", "accessory.3mf"], cwd=folder, stdout=stream,
                           stderr=subprocess.STDOUT, check=True, timeout=30)
        check_orca(folder, args.fixture)
    print("Automated checks passed. Visual review remains open.")


if __name__ == "__main__":
    main()
