use super::*;
use crate::plotstyle::{BUILTIN_PLOT_STYLE_TABLES, DEFAULT_STB, MONOCHROME_CTB, NORMAL_STYLE};
use proptest::prelude::*;

/// A compressed table file built by hand from `text` (the test's own synthetic data).
fn compressed(header: &[u8], text: &str) -> Vec<u8> {
    let data = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6);
    let mut out = header.to_vec();
    out.extend_from_slice(&adler32(&data).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// A small synthetic colour-dependent table text: style 0 (colour 1) prints dark blue,
/// screened 60 %, grayscale off, dithering off, lineweight index 9 (0.25 mm), Dashed, round ends,
/// bevel joins, crosshatch fill, pen 3; style 1 is all object properties; style 2 is grayscale.
fn synthetic_ctb_text() -> String {
    let style = |i: usize, name: &str, body: &str| format!(" {i}{{\n  name=\"{name}\"\n  localized_name=\"{name}\"\n{body} }}\n");
    let mut s = String::from(
        "description=\"Synthetic test table\"\naci_table_available=TRUE\nscale_factor=2.5\napply_factor=TRUE\ncustom_lineweight_display_units=1\nvendor_flag=7\naci_table{\n 0=\"Color_1\"\n 1=\"Color_2\"\n}\nplot_style{\n",
    );
    // 0xC3000080 = dark blue
    s += &style(
        0,
        "Color_1",
        "  description=\"first\"\n  color=-1023410048\n  mode_color=-1023410048\n  color_policy=4\n  physical_pen_number=3\n  virtual_pen_number=7\n  screen=60\n  linepattern_size=0.75\n  linetype=1\n  adaptive_linetype=FALSE\n  lineweight=9\n  fill_style=66\n  end_style=2\n  join_style=1\n  unknown_key=\"kept\"\n",
    );
    s += &style(
        1,
        "Color_2",
        "  color=-1006632961\n  color_policy=1\n  screen=100\n  linetype=31\n  lineweight=0\n  fill_style=73\n  end_style=4\n  join_style=5\n",
    );
    s += &style(2, "Color_3", "  color=-1\n  color_policy=3\n  screen=100\n  linetype=31\n  lineweight=0\n");
    s += "}\ncustom_lineweight_values{\n";
    for (i, w) in STANDARD_LINEWEIGHTS.iter().enumerate() {
        s += &format!(" {i}={w}\n");
    }
    s += "}\n";
    s
}

#[test]
fn reads_a_synthetic_compressed_colour_dependent_table() {
    let bytes = compressed(CTB_HEADER, &synthetic_ctb_text());
    assert_eq!(detect_format(&bytes), Some(TableFileFormat::Binary));
    let t = read_table_file(&bytes, "folder/Office Pens.ctb").unwrap();
    assert_eq!(t.name, "Office Pens.ctb");
    assert!(t.is_color_dependent());
    assert_eq!(t.styles.len(), CTB_STYLES, "a colour-dependent table always has 255 styles");
    assert_eq!(t.description, "Synthetic test table");
    assert_eq!((t.scale_factor, t.apply_factor), (2.5, true));
    assert_eq!(t.extra.get("vendor_flag").map(String::as_str), Some("7"));
    assert_eq!(t.extra.get("custom_lineweight_display_units").map(String::as_str), Some("1"));
    let s = t.by_color(1).unwrap();
    assert_eq!(s.color, Some(Rgb(0, 0, 128)));
    assert_eq!(s.description, "first");
    assert!(!s.dither && !s.grayscale);
    assert_eq!((s.pen, s.virtual_pen, s.screening), (3, 7, 60));
    assert_eq!(s.linetype.as_deref(), Some("DASHED"));
    assert!(!s.adaptive);
    assert_eq!(s.lineweight, Some(25), "1-based index 9 of the list is 0.25 mm");
    assert_eq!((s.fill, s.end, s.join), (FillStyle::Crosshatch, EndStyle::Round, JoinStyle::Bevel));
    assert_eq!(s.extra.get("unknown_key").map(String::as_str), Some("\"kept\""));
    assert_eq!(s.extra.get("linepattern_size").map(String::as_str), Some("0.75"));
    assert_eq!(s.extra.get(POLICY_BITS).map(String::as_str), Some("4"));
    let o = t.by_color(2).unwrap();
    assert!(o.keeps_color() && o.dither && o.linetype.is_none() && o.lineweight.is_none());
    assert_eq!((o.fill, o.end, o.join), (FillStyle::Object, EndStyle::Object, JoinStyle::Object));
    let g = t.by_color(3).unwrap();
    assert!(g.grayscale && g.color.is_none());
    // Styles the file leaves out keep object properties.
    assert!(t.by_color(200).unwrap().keeps_color());
}

#[test]
fn colour_dependent_table_survives_binary_and_text_round_trips() {
    let t = read_table_file(&compressed(CTB_HEADER, &synthetic_ctb_text()), "pens.ctb").unwrap();
    let bin = write_table_binary(&t);
    assert!(bin.starts_with(CTB_HEADER));
    assert_eq!(read_table_file(&bin, "pens.ctb").unwrap(), t, "binary");
    let text = write_table_text(&t);
    assert!(text.contains("aci_table_available=TRUE") && text.contains("unknown_key=\"kept\"") && text.contains("vendor_flag=7"));
    assert!(text.contains("color_policy=4"), "unmodelled policy bits are written back: {text}");
    assert_eq!(read_table_file(text.as_bytes(), "pens.ctb").unwrap(), t, "text");
    // Second write is byte-identical (deterministic).
    assert_eq!(write_table_binary(&read_table_file(&bin, "pens.ctb").unwrap()), bin);
}

#[test]
fn named_table_round_trips_and_keeps_normal_first() {
    let mut t = PlotStyleTable::named(
        "office.stb",
        "Named pens",
        vec![
            PlotStyle { name: "White".into(), color: Some(Rgb(255, 255, 255)), ..PlotStyle::default() },
            PlotStyle { name: "Thick red".into(), color: Some(Rgb(255, 0, 0)), lineweight: Some(70), end: EndStyle::Square, ..PlotStyle::default() },
            PlotStyle { name: "Odd width".into(), lineweight: Some(33), linetype: Some("ISO Dash".into()), ..PlotStyle::default() },
        ],
    );
    t.styles[0].description = "keeps \"quotes\" out".into();
    let bin = write_table_binary(&t);
    assert!(bin.starts_with(STB_HEADER));
    let back = read_table_file(&bin, "office.stb").unwrap();
    assert!(!back.is_color_dependent());
    assert_eq!(back.styles.first().unwrap().name, NORMAL_STYLE);
    assert_eq!(back.by_name("White").unwrap().color, Some(Rgb(255, 255, 255)), "white is not the object colour");
    assert_eq!(back.by_name("Thick red").unwrap().lineweight, Some(70));
    assert_eq!(back.by_name("Odd width").unwrap().lineweight, Some(33), "widths outside the usual list are added to it");
    assert_eq!(back.by_name("Odd width").unwrap().linetype.as_deref(), Some("ISO Dash"));
    assert_eq!(back.styles[0].description, "keeps 'quotes' out");
    let mut expected = t.clone();
    expected.styles[0].description = "keeps 'quotes' out".into();
    assert_eq!(back, expected);
    let text = write_table_text(&t);
    assert!(text.contains("aci_table_available=FALSE") && !text.contains("aci_table{"));
    assert!(binary_losses(&t).is_empty());
}

#[test]
fn linetypes_the_format_cannot_name_are_reported() {
    let t = PlotStyleTable::named("x.stb", "", vec![PlotStyle { name: "Hidden".into(), linetype: Some("HIDDEN".into()), ..PlotStyle::default() }]);
    let losses = binary_losses(&t);
    assert_eq!(losses.len(), 1, "{losses:?}");
    assert!(read_table_file(&write_table_binary(&t), "x.stb").unwrap().by_name("Hidden").unwrap().linetype.is_none());
}

#[test]
fn every_builtin_round_trips_through_every_form() {
    for name in BUILTIN_PLOT_STYLE_TABLES {
        let t = PlotStyleTable::builtin(name).unwrap();
        for format in [TableFileFormat::Binary, TableFileFormat::Text, TableFileFormat::Json] {
            let bytes = write_table_file(&t, format);
            assert_eq!(detect_format(&bytes), Some(format), "{name} {format:?}");
            assert_eq!(read_table_file(&bytes, name).unwrap(), t, "{name} {format:?}");
        }
    }
    let mono = read_table_file(&write_table_binary(&PlotStyleTable::builtin(MONOCHROME_CTB).unwrap()), "m.ctb").unwrap();
    assert_eq!(mono.by_color(1).unwrap().apply_color(Rgb(255, 0, 0)), Rgb(0, 0, 0));
    assert!(PlotStyleTable::builtin(DEFAULT_STB).unwrap().by_name("Thick").is_some());
}

/// BidCad's default tables ship with the web app (`apps/web/public/plotstyles/`) in the compressed
/// form, so people can download them or use them elsewhere. They are generated from the built-in
/// definitions: run this test with `BIDCAD_WRITE_PLOTSTYLES=1` to write them again.
#[test]
fn shipped_default_tables_are_the_builtin_tables() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/public/plotstyles");
    if std::env::var_os("BIDCAD_WRITE_PLOTSTYLES").is_some() {
        std::fs::create_dir_all(&dir).unwrap();
        for name in BUILTIN_PLOT_STYLE_TABLES {
            std::fs::write(dir.join(name), write_table_binary(&PlotStyleTable::builtin(name).unwrap())).unwrap();
        }
    }
    for name in BUILTIN_PLOT_STYLE_TABLES {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(detect_format(&bytes), Some(TableFileFormat::Binary), "{name}");
        assert_eq!(read_table_file(&bytes, name).unwrap(), PlotStyleTable::builtin(name).unwrap(), "{name}");
    }
}

#[test]
fn kind_comes_from_the_header_or_the_name_when_the_text_does_not_say() {
    let text = "plot_style{\n 0{\n  name=\"Normal\"\n }\n 1{\n  name=\"Pen\"\n  color=-1023410176\n }\n}\n";
    let t = read_table_file(&compressed(STB_HEADER, text), "x").unwrap();
    assert!(!t.is_color_dependent());
    assert_eq!(t.by_name("Pen").unwrap().color, Some(Rgb(0, 0, 0)));
    assert!(!read_table_file(text.as_bytes(), "y.stb").unwrap().is_color_dependent());
    assert!(read_table_file(text.as_bytes(), "y.ctb").unwrap().is_color_dependent());
}

#[test]
fn plotter_configurations_and_other_files_are_refused() {
    let pc3 = compressed(b"PIAFILEVERSION_2.0,PC3VER1,compress\r\npmzlibcodec", "meta{\n}\n");
    assert!(matches!(read_table_file(&pc3, "a.pc3"), Err(PlotStyleFileError::NotATable(_))));
    for bad in [&b""[..], b"x", b"PIAFILEVERSION_", b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec", b"hello world", b"{\"a\":1}"] {
        assert!(read_table_file(bad, "a.ctb").is_err(), "{bad:?}");
    }
    // A text file with no plot styles.
    assert!(read_table_file(b"description=\"x\"\n", "a.ctb").is_err());
}

#[test]
fn hostile_files_are_errors_not_crashes() {
    // Oversized input.
    assert!(matches!(read_table_file(&vec![b'x'; MAX_TABLE_FILE + 1], "a.ctb"), Err(PlotStyleFileError::TooLarge(_))));
    // A megabyte of one byte.
    assert!(read_table_file(&vec![b'{'; 1 << 20], "a.ctb").is_err());
    // Deep nesting.
    let deep = format!("plot_style{{\n{}", "a{\n".repeat(1000));
    assert!(matches!(read_table_file(deep.as_bytes(), "a.ctb"), Err(PlotStyleFileError::Damaged(_))));
    // A compression bomb: far more text than the cap.
    let zeros = vec![b' '; MAX_DECOMPRESSED + 1024];
    let data = miniz_oxide::deflate::compress_to_vec_zlib(&zeros, 9);
    let mut bomb = CTB_HEADER.to_vec();
    bomb.extend_from_slice(&[0; 4]);
    bomb.extend_from_slice(&0u32.to_le_bytes());
    bomb.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bomb.extend_from_slice(&data);
    assert!(matches!(read_table_file(&bomb, "a.ctb"), Err(PlotStyleFileError::TooLarge(_))));
    // A declared text length above the cap is refused before inflating.
    let mut lying = compressed(CTB_HEADER, "plot_style{\n}\n");
    let at = CTB_HEADER.len() + 4;
    lying[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_table_file(&lying, "a.ctb").is_err());
    // Absurd values clamp; huge index keys do not allocate.
    let wild = "aci_table_available=FALSE\nscale_factor=1e400\nplot_style{\n 4294967295{\n  name=\"Wild\"\n  screen=-5\n  physical_pen_number=99999999999\n  virtual_pen_number=-3\n  lineweight=999999\n  linetype=-1\n  fill_style=9223372036854775807\n  end_style=-9223372036854775808\n  color=99999999999999\n }\n}\ncustom_lineweight_values{\n 0=NaN\n 1=inf\n}\n";
    let t = read_table_file(wild.as_bytes(), "w.stb").unwrap();
    let w = t.by_name("Wild").unwrap();
    assert_eq!((w.screening, w.pen, w.virtual_pen, w.lineweight, w.linetype.as_deref()), (0, 32, 0, None, None));
    assert_eq!(t.scale_factor, 1.0);
    // Many styles are capped.
    let mut many = String::from("aci_table_available=FALSE\nplot_style{\n");
    for i in 0..(MAX_NAMED_STYLES + 50) {
        many += &format!(" {i}{{\n  name=\"S{i}\"\n }}\n");
    }
    many += "}\n";
    assert_eq!(read_table_file(many.as_bytes(), "m.stb").unwrap().styles.len(), MAX_NAMED_STYLES);
}

#[test]
fn truncation_at_every_offset_never_panics() {
    let bytes = write_table_binary(&read_table_file(&compressed(CTB_HEADER, &synthetic_ctb_text()), "p.ctb").unwrap());
    for n in 0..bytes.len() {
        let _ = read_table_file(&bytes[..n], "p.ctb");
    }
    let text = synthetic_ctb_text();
    for n in (0..text.len()).step_by(7) {
        let _ = read_table_file(&text.as_bytes()[..n], "p.ctb");
    }
}

#[test]
fn bit_flips_with_a_fixed_seed_never_panic() {
    let bytes = write_table_binary(&PlotStyleTable::builtin(DEFAULT_STB).unwrap());
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..2000 {
        let mut b = bytes.clone();
        for _ in 0..4 {
            let i = (next() % b.len() as u64) as usize;
            b[i] ^= 1 << (next() % 8);
        }
        if let Ok(t) = read_table_file(&b, "f.stb") {
            let _ = write_table_binary(&t);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = read_table_file(&bytes, "a.ctb");
        let mut with_header = CTB_HEADER.to_vec();
        with_header.extend_from_slice(&bytes);
        let _ = read_table_file(&with_header, "a.ctb");
    }

    #[test]
    fn arbitrary_text_lines_never_panic(lines in proptest::collection::vec("[a-z_0-9{}=\" .-]{0,24}", 0..200)) {
        let text = format!("plot_style{{\n{}", lines.join("\n"));
        if let Ok(t) = read_table_file(text.as_bytes(), "a.stb") {
            prop_assert!(!t.is_color_dependent() || t.styles.len() == CTB_STYLES);
            let _ = write_table_text(&t);
        }
    }

    #[test]
    fn generated_named_tables_round_trip(
        styles in proptest::collection::vec(
            ("[A-Za-z][A-Za-z0-9 ]{0,12}", proptest::option::of(any::<(u8, u8, u8)>()), 0u8..=100, proptest::option::of(0u16..=211), any::<bool>(), any::<bool>(), 0u16..=32),
            0..20,
        )
    ) {
        let styles: Vec<PlotStyle> = styles
            .into_iter()
            .map(|(name, c, screening, lineweight, grayscale, dither, pen)| PlotStyle {
                name,
                color: c.map(|(r, g, b)| Rgb(r, g, b)),
                screening,
                lineweight,
                grayscale,
                dither,
                pen,
                ..PlotStyle::default()
            })
            .collect();
        let t = PlotStyleTable::named("gen.stb", "generated", styles);
        let back = read_table_file(&write_table_binary(&t), "gen.stb").unwrap();
        prop_assert_eq!(back, t);
    }
}
