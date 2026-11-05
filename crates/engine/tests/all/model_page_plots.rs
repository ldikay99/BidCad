//! W7: model space previews and plots with its own page setup. PREVIEW of model space uses the
//! model page setup (paper, orientation, scale or fit, centring, plot area) exactly as PLOT does,
//! and PLOT's device resolution reads the model page setup's device and keeps its paper: a
//! device's default paper only applies to model space without a page setup of its own.

use bidcad_doc::{Drawing, Space};
use bidcad_engine::Session;
use bidcad_engine::cmd::file::{IoHooks, base64_decode, set_io};
use bidcad_engine::cmd::plotters::{PlotterStore, set_plotter_store};
use serde_json::{Value, json};

/// The plot hook echoes the options it gets.
fn echo_plot(_: &Drawing, _: &Space, opts: &Value) -> Result<Vec<u8>, String> {
    Ok(opts.to_string().into_bytes())
}

fn plotted(r: Value) -> Value {
    let bytes = base64_decode(r["data"].as_str().unwrap()).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn drawing() -> Session {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [100, 0], [100, 60]]})).unwrap();
    s.execute("circle", &json!({"center": [30, 30], "radius": 10})).unwrap();
    s
}

fn preview(s: &mut Session, p: Value) -> Value {
    s.execute("preview", &p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn image(s: &mut Session, p: Value) -> String {
    preview(s, p)["data"].as_str().unwrap().to_string()
}

#[test]
fn model_preview_uses_the_model_page_setup() {
    let mut s = drawing();
    // No page setup of its own: the default page (A4 or ANSI A by MEASUREMENT, fitted).
    let default_paper = s.doc().unwrap().default_model_page().paper;
    let r = preview(&mut s, json!({"layout": "Model", "width": 200}));
    assert_eq!(r["paper"], json!(default_paper));
    let fitted = image(&mut s, json!({"layout": "Model", "width": 200}));

    // A page setup of its own: its paper, orientation and scale.
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A3", "landscape": false, "scaleToFit": false, "scale": "1:10"})).unwrap();
    let r = preview(&mut s, json!({"layout": "Model", "width": 200}));
    assert_eq!(r["paper"], "ISO A3 (297.00 x 420.00 MM)");
    assert_eq!(r["landscape"], false);
    assert!(r["height"].as_u64().unwrap() > 200, "portrait A3 is taller than wide");
    let scaled = image(&mut s, json!({"layout": "Model", "width": 200}));
    assert_eq!(
        scaled,
        image(&mut s, json!({"layout": "Model", "width": 200, "paper": "A3", "landscape": false, "fit": false, "scale": 0.1})),
        "the page setup's values, as if given"
    );
    assert_ne!(scaled, image(&mut s, json!({"layout": "Model", "width": 200, "fit": true})), "the scale is used");
    assert_ne!(fitted, scaled);
}

#[test]
fn model_preview_plots_the_page_setup_area_and_centring() {
    let mut s = drawing();
    s.execute("pagesetup", &json!({"layout": "Model", "paper": "A4", "plotArea": "window", "window": [[0, 0], [50, 50]]})).unwrap();
    let windowed = image(&mut s, json!({"layout": "Model", "width": 200}));
    assert_eq!(windowed, image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "window", "window": [[0, 0], [50, 50]]})));
    assert_eq!(windowed, image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "window"})), "the stored window");
    let extents = image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "extents"}));
    assert_ne!(windowed, extents, "a window is not the extents");
    // Limits and display resolve too; not centred starts at the printable corner.
    image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "limits"}));
    image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "display"}));
    let corner = image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "extents", "center": false, "fit": false, "scale": 0.5}));
    let centred = image(&mut s, json!({"layout": "Model", "width": 200, "plotArea": "extents", "center": true, "fit": false, "scale": 0.5}));
    assert_ne!(corner, centred);
    assert_ne!(
        corner,
        image(
            &mut s,
            json!({"layout": "Model", "width": 200, "plotArea": "extents", "center": false, "fit": false, "scale": 0.5, "offset": [20, 20]})
        )
    );
    // Hostile or empty areas are refused, never a crash.
    for bad in [
        json!({"layout": "Model", "plotArea": "layout"}),
        json!({"layout": "Model", "plotArea": "window", "window": [[1, 1], [1, 1]]}),
        json!({"layout": "Model", "plotArea": "window", "window": "nope"}),
        json!({"layout": "Model", "plotArea": "window", "window": [[0, 0], [1, null]]}),
    ] {
        assert!(s.execute("preview", &bad).is_err(), "{bad}");
    }
    // Extreme but finite values answer (a picture or a refusal), never a crash.
    for extreme in [
        json!({"layout": "Model", "width": 64, "plotArea": "window", "window": [[0, 0], [1e308, 1e308]], "fit": false, "scale": 1e300}),
        json!({"layout": "Model", "width": 64, "plotArea": "window", "window": [[-1e300, -1e300], [1e300, 1e300]]}),
        json!({"layout": "Model", "width": 64, "center": false, "offset": [1e308, -1e308], "fit": false, "scale": 1e-300}),
    ] {
        let _ = s.execute("preview", &extreme);
    }
    // A malformed window without `plotArea` is ignored (the page setup's area is used).
    assert_eq!(windowed, image(&mut s, json!({"layout": "Model", "width": 200, "window": [[0, 0]], "offset": ["x"]})));
}

#[test]
fn model_plot_keeps_the_page_setup_paper_with_its_device() {
    set_plotter_store(PlotterStore::memory());
    set_io(IoHooks { read: |_, _| Err("no reader in this test".into()), write: |_, _| Err("no writer in this test".into()), plot: Some(echo_plot) });
    let mut s = drawing();
    s.execute("plottermanager", &json!({"action": "new", "name": "Model Raster", "output": "png", "resolution": 120})).unwrap();

    // No model page setup: a device given plots on its default paper and orientation.
    let o = plotted(s.execute("plot", &json!({"layout": "Model", "device": "Model Raster"})).unwrap());
    assert_eq!(o["output"], "png");
    assert!(o.get("width").is_some() && o.get("landscape").is_some(), "{o}");

    // The model page setup names the device and an A3 paper: PLOT uses both, and the device's
    // default paper does not replace the page setup's.
    s.execute("pagesetup", &json!({"layout": "Model", "device": "Model Raster", "paper": "A3", "landscape": false})).unwrap();
    let o = plotted(s.execute("plot", &json!({"layout": "Model"})).unwrap());
    assert_eq!(o["output"], "png", "the page setup's device");
    assert_eq!(o["resolution"], 120);
    assert!(o.get("width").is_none() && o.get("height").is_none() && o.get("landscape").is_none(), "the page setup's paper: {o}");
    // The current space is model space: the same without `layout`.
    let o = plotted(s.execute("plot", &json!({})).unwrap());
    assert_eq!(o["output"], "png");
    assert!(o.get("width").is_none(), "{o}");
    // A device given for this plot still keeps the page setup's paper; a paper given wins.
    let o = plotted(s.execute("plot", &json!({"layout": "Model", "device": "BidCad PDF"})).unwrap());
    assert_eq!(o["output"], "pdf");
    assert!(o.get("width").is_none(), "{o}");
    let o = plotted(s.execute("plot", &json!({"layout": "Model", "paper": "A2"})).unwrap());
    assert_eq!((o["width"].as_f64(), o["height"].as_f64()), (Some(420.0), Some(594.0)));
    // "None" plots without a device.
    let o = plotted(s.execute("plot", &json!({"layout": "Model", "device": "None"})).unwrap());
    assert!(o.get("output").is_none(), "{o}");
}
