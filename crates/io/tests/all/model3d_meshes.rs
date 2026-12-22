//! OBJ and STL: written and read back, files of other programs, and hostile ones.

use bidcad_doc::{Model3d, Shape3d};
use bidcad_geom::Vec3;
use bidcad_io::model3d::{ImportOptions, Imported, ObjOptions, StlOptions, UpAxis, read_3d, read_obj, read_stl, write_obj, write_stl};

use crate::model3d_scene::{scene, textures};

fn metres() -> ImportOptions {
    ImportOptions { drawing_unit: 1.0, ..ImportOptions::default() }
}

fn corners(m: &Model3d) -> Vec<[Vec3; 3]> {
    let Shape3d::Mesh { mesh } = &m.shape else { panic!("{:?}", m.shape) };
    let p = |i: u32| mesh.points[i as usize].map(f64::from);
    mesh.triangles.iter().map(|t| t.map(p).map(|[x, y, z]| m.placement.apply(Vec3::new(x, y, z)))).collect()
}

fn area(t: &[[Vec3; 3]]) -> f64 {
    t.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a).len() / 2.0).sum()
}

/// Six times the volume a closed surface holds: positive when it faces out.
fn volume(t: &[[Vec3; 3]]) -> f64 {
    t.iter().map(|[a, b, c]| a.dot(b.cross(*c))).sum()
}

/// All triangles of the scene in the world, in metres.
fn world() -> Vec<[Vec3; 3]> {
    let s = scene();
    let mut out = Vec::new();
    for n in &s.nodes {
        let m = &s.meshes[n.mesh as usize];
        let at = |i: u32| {
            let [x, y, z] = m.positions[i as usize].map(f64::from);
            n.transform.apply(Vec3::new(x, y, z))
        };
        out.extend(m.indices.as_chunks::<3>().0.iter().map(|t| t.map(at)));
    }
    out
}

fn all(i: &Imported) -> Vec<[Vec3; 3]> {
    i.objects.iter().flat_map(corners).collect()
}

fn near(a: f64, b: f64) {
    assert!((a / b - 1.0).abs() < 1e-4, "{a} is not {b}");
}

#[test]
fn an_obj_read_back_is_the_same_model() {
    let s = scene();
    for (unit, up) in [(1.0, UpAxis::Y), (0.0254, UpAxis::Z)] {
        let files = write_obj(&s, &ObjOptions { name: "My house", unit, up, textures: Some(&textures) }).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["My_house.obj", "My_house.mtl", "My_house_Tiles_color.png", "My_house_Tiles_normal.png"]);
        let (obj, mtl) = (std::str::from_utf8(&files[0].1).unwrap(), std::str::from_utf8(&files[1].1).unwrap());
        assert!(
            obj.starts_with("mtllib My_house.mtl\n") && obj.contains("\ng A-FURN decoration\n") && obj.contains("\nusemtl Red_lacquer\n"),
            "{}",
            &obj[..300]
        );
        assert!(mtl.contains("map_Kd My_house_Tiles_color.png") && !obj.contains("NaN"));
        let opts = ImportOptions { file_unit: Some(unit), up: Some(up), ..metres() };
        let got = read_3d(&files[0].1, "x.OBJ", Some(mtl), &opts).unwrap();
        assert!(got.notes.is_empty(), "{:?}", got.notes);
        // Objects of two materials become two; equal names join.
        assert_eq!(got.objects.len(), 8);
        let (a, b) = (all(&got), world());
        assert_eq!(a.len(), b.len());
        near(area(&a), area(&b));
        near(volume(&a), volume(&b));
        for (a, b) in corners(&got.objects[0]).iter().flatten().zip(b.iter().flatten()) {
            assert!((*a - *b).len() < 1e-5);
        }
        assert_eq!(got.materials.len(), 7);
        for m in &got.materials {
            let w = s.materials.iter().find(|w| w.name.replace(' ', "_") == m.name).unwrap();
            let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
            assert!(m.color.iter().zip(w.color).all(|(a, b)| close(*a, b)), "{m:?}");
            assert!(
                close(m.roughness, w.roughness)
                    && close(m.metallic, w.metallic)
                    && close(m.opacity, w.opacity)
                    && close(m.transmission, w.transmission),
                "{m:?} {w:?}"
            );
            assert!(close(m.clearcoat, w.clearcoat) && close(m.emission_strength, w.emission_strength), "{m:?}");
        }
    }
}

#[test]
fn obj_files_of_other_programs() {
    // An L-shaped face, corners counted from the end, a line carried on, no normals.
    let obj = "# a comment\nmtllib a.mtl\no Plate one\nusemtl Blue paint\nv 0 0 0\nv 4 0 0\nv 4 0 -1\nv 1 0 -1\nv 1 0 -3 1.0\nv 0 0 -3\nf -6 -5 -4 \\\n -3 -2 -1\ng other\nusemtl\nf 1//1 2 3/7\nf 1 2\nf 1 2 99\nf 0 1 2\n";
    let got = read_obj(obj.as_bytes(), Some("newmtl Blue paint\nKd 0 0.25 1\nNs 6\nTr 0.5\nmap_Kd a.png\nnewmtl Unused\n"), &metres()).unwrap();
    let names: Vec<(&str, &str)> = got.objects.iter().map(|o| (o.name.as_str(), o.material.as_str())).collect();
    assert_eq!(names, [("Plate one (Blue paint)", "Blue paint"), ("Plate one", "")]);
    let c = corners(&got.objects[0]);
    assert_eq!((c.len(), area(&c)), (4, 6.0));
    assert!(c.iter().flatten().all(|p| p.z == 0.0 && p.y >= 0.0), "+Y up became +Z up");
    let m = &got.materials[0];
    assert_eq!((got.materials.len(), m.color, m.roughness, m.opacity), (1, [0.0, 0.25, 1.0], 0.5, 0.5));
    assert_eq!(got.notes, ["3 faces were not imported: they have fewer than three corners or use vertices that do not exist."]);
    // Without the material file the names stay, and the user is told.
    let bare = read_obj(obj.as_bytes(), None, &metres()).unwrap();
    assert_eq!((bare.materials[0].name.as_str(), bare.materials.len()), ("Blue paint", 1));
    assert!(bare.notes[0].contains(".mtl"));
}

#[test]
fn an_stl_read_back_is_the_same_surface() {
    let s = scene();
    for unit in [0.001, 0.0254, 1.0] {
        let bytes = write_stl(&s, &StlOptions { unit }).unwrap();
        let want = world();
        // 80 bytes of header, the count and 50 bytes each; the poles of the ball have no area.
        let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 84 + 50 * n);
        assert!(n <= want.len() && n >= want.len() - 64);
        let got = read_3d(&bytes, "x.stl", None, &ImportOptions { file_unit: Some(unit), ..metres() }).unwrap();
        assert_eq!((got.objects.len(), got.objects[0].name.as_str()), (1, "Mesh"));
        near(area(&all(&got)), area(&want));
        near(volume(&all(&got)), volume(&want));
    }
    assert!(write_stl(&s, &StlOptions { unit: f64::NAN }).is_err());
}

#[test]
fn text_stl_and_binary_that_says_solid() {
    let t = "solid Bracket 7\nfacet normal 0 0 1\n outer loop\n  vertex 0 0 0\n  vertex 2 0 0\n  vertex 0 2 0\n endloop\nendfacet\n\
             facet normal 0 0 1\nouter loop\nvertex 2 0 0\nvertex 2e0 2 0\nvertex 0 2 0\nendloop\nendfacet\nfacet\nvertex 0 0 x\nvertex 1 1 1\nvertex 2 2 2\nendfacet\nendsolid\n";
    let got = read_stl(t.as_bytes(), &metres()).unwrap();
    let Shape3d::Mesh { mesh } = &got.objects[0].shape else { panic!() };
    // Shared corners are one point; millimetres by default.
    assert_eq!((got.objects[0].name.as_str(), mesh.points.len(), mesh.triangles.len()), ("Bracket 7", 4, 2));
    near(area(&all(&got)), 4e-6);
    assert_eq!(got.notes, ["1 triangles were not imported: their corners are damaged."]);
    let mut b = write_stl(&scene(), &StlOptions::default()).unwrap();
    b[..5].copy_from_slice(b"solid");
    assert_eq!(read_stl(&b, &metres()).unwrap().objects.len(), 1);
}

#[test]
fn hostile_meshes_never_panic() {
    let stl = write_stl(&scene(), &StlOptions::default()).unwrap();
    for n in (0..200).chain((200..stl.len()).step_by(997)) {
        assert!(read_stl(&stl[..n], &metres()).is_err(), "{n}");
    }
    let mut huge = stl.clone();
    huge[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_stl(&huge, &metres()).is_err());
    let mut nan = stl;
    for b in nan[84..].iter_mut().step_by(3) {
        *b = 0xFF;
    }
    let _ = read_stl(&nan, &metres());

    let obj = &write_obj(&scene(), &ObjOptions::default()).unwrap()[0].1;
    for n in (0..obj.len()).step_by(311) {
        let _ = read_obj(&obj[..n], None, &metres());
    }
    let mut x = 77u32;
    for _ in 0..200 {
        let mut b = obj.clone();
        for _ in 0..20 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = x as usize % b.len();
            b[at] = b" \n/-9ef\\\xff"[(x >> 24) as usize % 9];
        }
        let _ = read_obj(&b, None, &metres());
    }
    for t in [
        "",
        "   \n",
        "v",
        "v 1 2",
        "v nan 0 0",
        "v 1e300 0 0",
        "f 1 2 3",
        "f -1 -2 -3",
        "v 0 0 0\nf 1 1 1\n",
        "v 0 0 0\nf -9223372036854775808 1 9223372036854775807\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/-9223372036854775808/5 2//// 3\n",
        "\\\n\\\n\\\n",
        "hello there",
        "solid",
        "solid x\nfacet\nendfacet\n",
    ] {
        for r in [read_obj(t.as_bytes(), Some("newmtl\nKd\nNs nan\nd -5\nKe 1e300 0 0\nKd x"), &metres()), read_stl(t.as_bytes(), &metres())]
            .into_iter()
            .flatten()
        {
            assert!(all(&r).iter().flatten().all(|p| p.is_finite()));
        }
    }
    // One face with a great many corners.
    let mut many = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\nf");
    (0..200_000).for_each(|i| many.push_str([" 1", " 2", " 3"][i % 3]));
    let _ = read_obj(many.as_bytes(), None, &metres());
}
