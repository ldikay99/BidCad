//! Light is neither made nor lost.

use bidcad_doc::{LightKind, Material3d, Pattern3d, Scene3d};
use bidcad_raytrace::{Environment, Exposure, Options, SUN_IRRADIANCE};

use crate::util::*;

fn furnace(m: Material3d, flat: bool) -> [f64; 3] {
    let mut b = Build::dark();
    let m = b.material(m);
    let mesh = b.mesh(if flat { square(4.0) } else { sphere(1.0, 64) }, m);
    b.place(mesh, shift(0.0, 0.0, 0.0));
    let o = Options { environment: Environment::Uniform([1.0; 3]), ..options(spot(v(1.0, -2.0, 2.5), v(0.0, 0.0, 0.0), 1.2), 16, 256) };
    radiance(b.scene, o)
}

/// Inside light that is the same from everywhere, a surface that absorbs nothing cannot be seen.
#[test]
fn white_surfaces_vanish_in_even_light() {
    let white = Material3d { color: [1.0; 3], color2: [1.0; 3], ..Material3d::default() };
    let mut kinds: Vec<(String, Material3d)> = Vec::new();
    for r in [0.0, 0.15, 0.4, 0.7, 1.0] {
        kinds.push((format!("matte {r}"), Material3d { roughness: r, ..white.clone() }));
        kinds.push((format!("metal {r}"), Material3d { roughness: r, metallic: 1.0, ..white.clone() }));
        kinds.push((format!("half metal {r}"), Material3d { roughness: r, metallic: 0.5, ..white.clone() }));
        kinds.push((format!("coated {r}"), Material3d { roughness: r, clearcoat: 1.0, ..white.clone() }));
        kinds.push((format!("glass {r}"), Material3d { roughness: r, transmission: 1.0, ior: 1.5, ..white.clone() }));
        kinds.push((format!("half glass {r}"), Material3d { roughness: r, transmission: 0.5, ..white.clone() }));
    }
    for r in [0.1, 0.5, 0.9] {
        kinds.push((format!("brushed metal {r}"), Material3d { roughness: r, metallic: 1.0, anisotropy: 0.9, ..white.clone() }));
        kinds.push((format!("rough coat {r}"), Material3d { coat_roughness: r, clearcoat: 1.0, ..white.clone() }));
        kinds.push((format!("thin {r}"), Material3d { thin: r, roughness: 0.6, ..white.clone() }));
    }
    kinds.push(("see-through".into(), Material3d { opacity: 0.4, ..white.clone() }));
    for (name, m) in kinds {
        for flat in [true, false] {
            let l = furnace(m.clone(), flat);
            // Light caught inside a ball that is half glass and half white, or a white one that lets
            // some through, scatters longer than paths are followed.
            let low = if !flat && (m.transmission == 0.5 || m.thin > 0.0) { 0.94 } else { 0.98 };
            // What a brushed one loses between its grooves is only given back about right.
            let (low, high) = if m.anisotropy != 0.0 { (0.9, 1.06) } else { (low, 1.02) };
            assert!(l.iter().all(|x| (low..=high).contains(x)), "{name}, flat {flat}: {l:?}");
        }
    }
}

/// Cloth, thin films and every kind of layer may take light, and never give more.
#[test]
fn living_surfaces_return_no_more_light_than_they_get() {
    let white = Material3d { color: [1.0; 3], roughness: 0.6, ..Material3d::default() };
    let mut kinds = vec![
        ("cloth".to_string(), Material3d { sheen: 1.0, ..white.clone() }),
        ("pearl".to_string(), Material3d { iridescence: 1.0, clearcoat: 1.0, ..white.clone() }),
        ("thin cloth".to_string(), Material3d { sheen: 1.0, thin: 0.5, ..white.clone() }),
    ];
    for k in bidcad_doc::LAYER_KINDS {
        let l = bidcad_doc::Layer3d { amount: Some(1.0), color: Some([1.0; 3]), ..bidcad_doc::Layer3d::new(k.kind) };
        kinds.push((k.name.to_string(), Material3d { layers: vec![l], ..white.clone() }));
    }
    for (name, m) in kinds {
        // A room keeps most of what comes in through its window. The least is a flat without curtains: 0.04
        // from the pane head on, and four fifths of the 0.029 that `rooms_give_back_what_their_colours_say` has.
        let low = if m.layers.iter().any(|l| l.kind == bidcad_doc::LayerKind3d::Room) { 0.06 } else { 0.3 };
        for flat in [true, false] {
            let l = furnace(m.clone(), flat);
            assert!(l.iter().all(|x| (low..=1.02).contains(x)), "{name}, flat {flat}: {l:?}");
        }
    }
    // Cloth gives back about what it gets: what the hairs take from the body they send themselves.
    let l = furnace(Material3d { sheen: 1.0, ..white }, false);
    assert!(l.iter().all(|x| *x > 0.95), "{l:?}");
}

/// What windows of a building give back on the mean, in light that is the same from everywhere: many rooms
/// of a use, seen from every side.
fn windows_give_back(used: u32, m: &Material3d) -> f64 {
    // A bay of each use, and where its glass is.
    let ([wide, high], [a, b, low, top]) = [
        ([1.6, 3.9], [0.0, 1.0, 0.2, 1.0]),
        ([2.7, 3.4], [0.24, 0.76, 0.26, 0.8]),
        ([3.2, 3.6], [0.08, 0.92, 0.2, 1.0]),
        ([5.6, 4.5], [0.05, 0.95, 0.1, 0.76]),
    ][used as usize];
    let n = 600;
    (0..n)
        .map(|k| {
            let r = |m: f64| (f64::from(k) * m + 0.5).fract();
            let mut b_ = Build::dark();
            let m = b_.material(m.clone());
            let cell = [3.0 * (8.0 * f64::from(k)), 3.0 * f64::from(256 + used + (k as u32 % 64) * 4)];
            let corner = |x: f64, y: f64| ([(x * wide) as f32, (y * high) as f32, 0.0], [(cell[0] + 3.0 * x) as f32, (cell[1] + 3.0 * y) as f32]);
            let all = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
            let mesh = bidcad_scene::SceneMesh { positions: all.map(|c| c.0).to_vec().into(), uvs: all.map(|c| c.1).to_vec().into(), ..square(1.0) };
            let mesh = b_.mesh(mesh, m);
            b_.place(mesh, shift(0.0, 0.0, 0.0));
            let (d, turn) = (r(0.618_033_988).sqrt() * 0.99, r(0.414_213_562) * std::f64::consts::TAU);
            let at = v((a + (b - a) * r(0.754_877_666)) * wide, (low + (top - low) * r(0.569_840_29)) * high, 0.0);
            let eye = at + v(d * turn.cos(), d * turn.sin(), (1.0 - d * d).sqrt()) * 4.0;
            let o = Options { environment: Environment::Uniform([1.0; 3]), ..options(spot(eye, at, 0.01), 1, 64) };
            radiance(b_.scene, o)[1] / f64::from(n)
        })
        .sum()
}

#[test]
fn rooms_give_back_what_their_colours_say() {
    let glass = Material3d { color: [1.0; 3], roughness: 0.05, ..Material3d::default() };
    let with = |tint: f32| {
        let l = bidcad_doc::Layer3d { amount: Some(1.0), color: Some([tint; 3]), ..bidcad_doc::Layer3d::new(bidcad_doc::LayerKind3d::Room) };
        Material3d { layers: vec![l], ..glass.clone() }
    };
    let mut wrong = Vec::new();
    for used in 0..4 {
        let (all, pane) = (windows_give_back(used, &with(1.0)), windows_give_back(used, &with(0.0)));
        // So much gives a box of the colours of the room back through a hole as large as the glass, after what
        // the pane takes on the way in and out: `rooms_by_day_give_back_what_their_colours_say` follows it.
        let due = [0.067, 0.029, 0.055, 0.050][used as usize];
        let room = all - pane;
        println!("use {used}: {all:.4}, of it the pane mirrors {pane:.4}, the room {room:.4} of {due:.4}");
        // Curtains and blinds give more back than a room, up to the half.
        if !(due * 0.8..due + 0.3).contains(&room) {
            wrong.push(format!("use {used}: {room:.4} comes back of {due:.4}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_surface_returns_more_light_than_it_gets() {
    for pattern in [Pattern3d::WoodPlanks, Pattern3d::Bricks, Pattern3d::Gravel, Pattern3d::Fabric, Pattern3d::Brushed, Pattern3d::Water] {
        for (metallic, transmission) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            let m = Material3d {
                pattern,
                metallic,
                transmission,
                color: [1.0; 3],
                color2: [1.0; 3],
                roughness: 0.3,
                bump: 3.0,
                pattern_size: [0.1, 0.3],
                ..Material3d::default()
            };
            let l = furnace(m, true);
            assert!(l.iter().all(|x| *x <= 1.02), "{pattern:?} {metallic} {transmission}: {l:?}");
        }
    }
    // Everything at once, in a closed bright room lit from outside through a hole.
    let mut b = Build::dark();
    let m = b.material(Material3d { color: [1.0; 3], clearcoat: 1.0, roughness: 0.2, ..Material3d::default() });
    b.cuboid(v(-2.0, -2.0, -0.1), v(2.0, 2.0, 0.0), m);
    b.cuboid(v(-2.0, 1.9, 0.0), v(2.0, 2.0, 2.0), m);
    b.cuboid(v(-2.0, -2.0, 0.0), v(-1.9, 2.0, 2.0), m);
    let o =
        Options { environment: Environment::Uniform([1.0; 3]), max_bounces: 64, ..options(spot(v(0.0, 0.0, 1.5), v(-1.0, 1.0, 0.0), 1.0), 8, 256) };
    let l = radiance(b.scene, o);
    assert!(l.iter().all(|x| (0.97..=1.02).contains(x)), "{l:?}");
}

/// Radiance of a white matte floor is its irradiance over pi; the reflection at its surface is
/// taken out by an index of refraction close to one.
fn chalk(b: &mut Build) -> u32 {
    b.material(Material3d { color: [1.0; 3], roughness: 1.0, ior: 1.0001, ..Material3d::default() })
}

#[test]
fn sunlight_on_a_floor_is_as_calculated() {
    for altitude in [90.0f64, 50.0, 20.0] {
        let mut b = Build::dark();
        let m = chalk(&mut b);
        b.scene.settings = Scene3d { sun: true, sun_altitude: altitude.to_radians(), sky_strength: 0.0, ground: false, ..Scene3d::default() };
        let mesh = b.mesh(square(2.0), m);
        b.place(mesh, shift(0.0, 0.0, 0.0));
        let got = radiance(b.scene.clone(), options(spot(v(0.3, 0.2, 2.0), v(0.0, 0.0, 0.0), 0.5), 8, 16));
        let lum = 0.2126 * got[0] + 0.7152 * got[1] + 0.0722 * got[2];
        let top = f64::from(SUN_IRRADIANCE) * altitude.to_radians().sin() / std::f64::consts::PI;
        assert!(lum < top * 1.01 && lum > top * if altitude > 80.0 { 0.985 } else { 0.6 }, "{altitude}: {lum} of {top}");

        // The same sun as a light of known strength.
        b.scene.settings.sun = false;
        let (s, c) = (std::f64::consts::FRAC_PI_2 - altitude.to_radians()).sin_cos();
        let mut at = shift(0.0, 0.0, 5.0);
        (at.m[0][0], at.m[0][2], at.m[2][0], at.m[2][2]) = (c, s, -s, c);
        b.light(LightKind::Sun, at, 3.0, [0.0; 2]);
        let got = radiance(b.scene, options(spot(v(0.3, 0.2, 2.0), v(0.0, 0.0, 0.0), 0.5), 8, 64))[1];
        let want = 3.0 * altitude.to_radians().sin() / std::f64::consts::PI;
        assert!((got / want - 1.0).abs() < 0.01, "{altitude}: {got} {want}");
    }
}

#[test]
fn lamps_light_a_floor_as_calculated() {
    let floor = |kind: LightKind, size: [f64; 2], angle: f64, h: f64| {
        let mut b = Build::dark();
        let m = chalk(&mut b);
        let mesh = b.mesh(square(3.0), m);
        b.place(mesh, shift(0.0, 0.0, 0.0));
        let l = b.light(kind, shift(0.0, 0.0, h), 10.0, size);
        l.angle = angle;
        radiance(b.scene, options(spot(v(0.0, 1.0, 1.0), v(0.0, 0.0, 0.0), 0.02), 4, 1024))[1] * std::f64::consts::PI
    };
    let pi = std::f64::consts::PI;
    let near = |got: f64, want: f64, what: &str| assert!((got / want - 1.0).abs() < 0.02, "{what}: {got} instead of {want}");
    near(floor(LightKind::Point, [0.05, 0.0], 0.0, 2.0), 10.0 / (4.0 * pi * 4.0), "point");
    // A spot sends the same watts into its cone.
    let half = 0.5f64;
    near(floor(LightKind::Spot, [0.02, 0.0], 2.0 * half, 2.0), 10.0 / (2.0 * pi * (1.0 - half.cos()) * 4.0), "spot");
    // Under the centre of a rectangle a x b: four times the form factor of its quarter.
    let (a, b, h) = (0.6f64, 0.4f64, 1.0f64);
    let (x, y) = (a / h, b / h);
    let quarter =
        (x / (1.0 + x * x).sqrt() * (y / (1.0 + x * x).sqrt()).atan() + y / (1.0 + y * y).sqrt() * (x / (1.0 + y * y).sqrt()).atan()) / (2.0 * pi);
    near(floor(LightKind::Area, [2.0 * a, 2.0 * b], 0.0, h), 10.0 / (4.0 * a * b) * 4.0 * quarter, "area");
}

/// A plate over a floor that gives `strength` of this colour: the light on the floor, and what a camera
/// under the plate sees of it.
fn plate(color: [f32; 3], strength: f32, layers: Vec<bidcad_doc::Layer3d>) -> [[f64; 3]; 2] {
    let mut b = Build::dark();
    let m = chalk(&mut b);
    let mesh = b.mesh(square(3.0), m);
    b.place(mesh, shift(0.0, 0.0, 0.0));
    let glow = b.material(Material3d { color: [0.0; 3], emission: color, emission_strength: strength, ior: 1.0001, layers, ..Material3d::default() });
    let plate = b.mesh(square(0.5), glow);
    b.place(plate, shift(0.0, 0.0, 1.0));
    let floor = options(spot(v(0.0, 2.0, 0.5), v(0.0, 0.0, 0.0), 0.02), 4, 1024);
    let up = options(spot(v(0.0, 0.1, 0.2), v(0.0, 0.0, 1.0), 0.02), 4, 64);
    [radiance(b.scene.clone(), floor), radiance(b.scene, up)]
}

/// A glowing plate gives the light its emission says, found directly or by chance.
#[test]
fn glowing_surfaces_light_like_lamps() {
    let got = plate([1.0; 3], 2.0, Vec::new())[0][1];
    // Four quarters of 0.5 x 0.5 at height 1.
    let k = 0.5f64 / 1.25f64.sqrt();
    let want = 2.0 * 4.0 * 2.0 * k * k.atan() / (2.0 * std::f64::consts::PI);
    assert!((got / want - 1.0).abs() < 0.02, "{got} instead of {want}");
}

/// A bright sign lights the street with all it has and still shows its colour to who looks at it.
#[test]
fn bright_signs_keep_their_colour() {
    let red = [1.0, 0.3, 0.3];
    let sign = bidcad_doc::Layer3d { amount: Some(0.01), ..bidcad_doc::Layer3d::new(bidcad_doc::LayerKind3d::Glow) };
    let ([lamp, burnt], [lit, seen]) = (plate(red, 20.0, Vec::new()), plate(red, 20.0, vec![sign]));
    assert!((lit[0] / lamp[0] - 1.0).abs() < 0.03, "{lit:?} instead of {lamp:?}");
    assert!(burnt[0] > 19.0 && (1.2..1.4).contains(&seen[0]), "{burnt:?} {seen:?}");
    assert!((seen[1] / seen[0] - burnt[1] / burnt[0]).abs() < 0.01, "{burnt:?} {seen:?}");
}

#[test]
fn fixed_exposure_shows_a_sunlit_wall_white() {
    let mut b = Build::dark();
    b.scene.settings = Scene3d { ground: false, ..Scene3d::default() };
    let m = b.paint([0.92; 3], 0.8);
    let mesh = b.mesh(square(2.0), m);
    b.place(mesh, shift(0.0, 0.0, 0.0));
    // A picture of nothing but white is taken as a mid tone; a real one has darker parts.
    for (exposure, low) in [(Exposure::Fixed, 180), (Exposure::Automatic, 150)] {
        let o = Options { exposure, ..options(spot(v(0.0, 0.0, 2.0), v(0.0, 0.0, 0.0), 0.5), 8, 32) };
        let i = bidcad_raytrace::render(b.scene.clone().into(), o, &|_| true).unwrap();
        let p = &i.rgba[..3];
        assert!(p.iter().all(|c| (low..=252).contains(c)), "{exposure:?}: {p:?}");
    }
}
