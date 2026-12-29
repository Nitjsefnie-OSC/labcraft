//! Pictures of examples, for the body of the pull request.
use std::path::Path;

use labcraft::session::Session;
use labcraft_engine::view::export::{Export, Format};

#[test]
fn pictures() {
    let out = std::env::var("OSC_OUT").unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").canonicalize().unwrap();
    let mut session = Session::new(&folder, Vec::new(), &serde_json::Map::new(), None).unwrap();
    session.open(false).unwrap();
    for function in ["check_voltage", "station", "first_bench"] {
        for (dark, theme) in [(false, "light"), (true, "dark")] {
            for format in [Format::Png, Format::Svg] {
                let path = Path::new(&out).join(format!("{function}-{theme}.{}", format.extension()));
                let started = std::time::Instant::now();
                let result = session.export_at(function, &path, Export { format, dark, values: false }).unwrap();
                println!("{result} {} ms {} bytes", started.elapsed().as_millis(), std::fs::metadata(&path).unwrap().len());
            }
        }
    }
}

#[test]
fn a_picture_at_the_limit() {
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9000 9000\" width=\"9000\" height=\"9000\"><rect width=\"9000\" height=\"9000\" style=\"fill: #fff\"/>{}</svg>",
        (0..20_000).map(|i| format!("<text x=\"{}\" y=\"{}\" font-size=\"12\" font-family=\"Hack\">text {i}</text>", (i % 100) * 90, (i / 100) * 45 + 12)).collect::<String>());
    let started = std::time::Instant::now();
    let png = labcraft::picture::png(&svg).unwrap();
    println!("limit: scale {} {} ms {} bytes", png.scale, started.elapsed().as_millis(), png.bytes.len());
}
