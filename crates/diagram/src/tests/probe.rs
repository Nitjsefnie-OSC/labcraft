
use super::{drawing_of, preview};

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as i64) % n
    }
}

fn program(rng: &mut Rng) -> (String, Vec<(usize, Vec<String>, bool)>) {
    let mut values: Vec<String> = vec!["a".into(), "b".into()];
    let mut nodes = Vec::new();
    let mut lines = String::new();
    let mut structures: Vec<String> = Vec::new();
    let count = 12 + rng.below(16) as usize;
    for k in 0..count {
        let mut pick = |rng: &mut Rng| -> String {
            if !structures.is_empty() && rng.below(3) == 0 {
                structures[structures.len() - 1 - rng.below(structures.len().min(3) as i64) as usize].clone()
            } else {
                values[values.len() - 1 - rng.below(values.len().min(6) as i64) as usize].clone()
            }
        };
        let (one, two) = (pick(rng), pick(rng));
        let kind = rng.below(10);
        let (text, reads, structure) = match kind {
            0 | 1 => (format!("loop carry v{k} = {one} {{\n        w{k} = core.neg(v{k})\n        next v{k} = w{k}\n        until c\n    }}"), vec![one], true),
            2 => (
                format!("match c {{\n        true => {{\n            w{k} = core.neg({one})\n            u{k} = core.mul(w{k}, 2.0)\n            yield u{k}\n        }}\n        false => {{\n            t{k} = core.neg({two})\n            yield t{k}\n        }}\n    }}"),
                vec![one, two],
                true,
            ),
            3..=5 => (format!("core.add({one}, {two})"), vec![one, two], false),
            _ => (format!("core.neg({one})"), vec![one], false),
        };
        lines += &format!("    n{k} = {text}\n");
        nodes.push((k, reads, structure));
        values.push(format!("n{k}"));
        if structure {
            structures.push(format!("n{k}"));
        }
    }
    (format!("labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, c: bool) -> (y: f64) {{\n{lines}    y = n{}\n}}\n", count - 1), nodes)
}

#[test]
fn probe() {
    println!("CASE 100000");
    let drawing = drawing_of(BESIDE_ANOTHER);
    let origin = drawing.bodies[0].origin;
    for group in &drawing.groups {
        let Some(wire) = group.wire.as_ref().filter(|wire| wire.body == 0) else { continue };
        for (input, points) in &wire.readers {
            let points: Vec<(i64, i64)> = points.iter().map(|&(x, y)| (x - origin.0, y - origin.1)).collect();
            println!("ROUTE 100000 issue {} {} {points:?}", wire.value, input.as_deref().unwrap_or("-"));
        }
    }
    for seed in 0..1500u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) + 1);
        rng.below(2);
        let (text, nodes) = program(&mut rng);
        println!("SILENT");
        let auto = drawing_of(&text);
        let place = |name: &str| {
            let at = preview::node(&auto, name);
            let (x, y) = auto.in_frame(at).unwrap();
            let placed = &auto.placed[at];
            (x / 100, y / 100, placed.width / 100, placed.height / 100)
        };
        let round = |x: i64| (x + 4).div_euclid(8) * 8;
        let mut entries: std::collections::BTreeMap<usize, (i64, i64)> = Default::default();
        for (k, reads, structure) in &nodes {
            if *structure {
                continue;
            }
            let of = reads.iter().filter_map(|name| name.strip_prefix('n')?.parse::<usize>().ok()).find(|&k| nodes[k].2);
            if let Some(of) = of.filter(|_| rng.below(10) < 7) {
                let (x, y, width, height) = place(&format!("n{of}"));
                let (x, y) = (round(x), round(y));
                entries.insert(of, (x, y));
                let left = round(x + width) - 8 * (1 + rng.below(16));
                let top = if rng.below(4) == 0 { y - 40 - 8 * (2 + rng.below(8)) } else { round(y + height) + 8 * (2 + rng.below(16)) };
                entries.insert(*k, (left, top));
            } else if rng.below(8) == 0 {
                let (x, y, ..) = place(&format!("n{k}"));
                entries.insert(*k, (round(x) + 8 * (rng.below(9) - 4), round(y) + 8 * (rng.below(17) - 8)));
            }
        }
        if entries.is_empty() {
            continue;
        }
        let layout: String = entries.iter().map(|(k, at)| format!("    node n{k} at {at:?}\n")).collect();
        let text = format!("{text}\nlayout {{\n{layout}}}\n");
        println!("CASE {seed}");
        let drawing = drawing_of(&text);
        println!("DRAWN {seed}");
        let origin = drawing.bodies[0].origin;
        for group in &drawing.groups {
            let Some(wire) = group.wire.as_ref().filter(|wire| wire.body == 0) else { continue };
            for (input, points) in &wire.readers {
                let reader = input.as_deref().unwrap_or("").split('.').next().unwrap_or("").to_owned();
                let of = |name: &str| drawing.placed.iter().find(|placed| placed.name == name).map(|placed| (placed.x, placed.width));
                let rule = of(&wire.value).zip(of(&reader)).is_some_and(|((x, width), (to, _))| {
                    let back = x + width - to;
                    0 < back && back < 25_000.min(width / 2 + width % 2)
                });
                let points: Vec<(i64, i64)> = points.iter().map(|&(x, y)| (x - origin.0, y - origin.1)).collect();
                println!("ROUTE {seed} {} {} {} {points:?}", if rule { "rule" } else { "other" }, wire.value, input.as_deref().unwrap_or("-"));
            }
        }
    }
}

const BESIDE_ANOTHER: &str = "labcraft 1

use core
use time

fn main(x: f64, u: f64, n: i64) -> (r0: f64, r1: f64) {
    n1 = core.neg(x)
    n2 = core.mul(x, 2.5)
    n3 = core.neg(n2)
    n4 = core.neg(u)
    n5 = match n {
        0 => {
            n6 = core.neg(n4)
            n7 = core.neg(n2)
            n8 = core.add(n2, n1)
            yield n8
        }
        _ => {
            n9 = core.sub(n4, n1)
            yield n9
        }
    }
    n10 = core.neg(n3)
    n11 = core.mul(n10, 2.5)
    n12 = core.neg(n5)
    n13 = match n {
        0 => {
            n14 = core.add(n10, n12)
            n15 = core.neg(n11)
            yield n15
        }
        _ => {
            n16 = core.mul(n12, 2.5)
            n17 = core.add(n11, n12)
            n18 = core.sub(n12, n12)
            yield n18
        }
    }
    n19 = core.neg(n11)
    n20 = loop carry c21 = n13 {
        n23 = core.sub(c21, n13)
        d22 = core.gt(n23, 5.0)
        next c21 = n23
        until d22
    }
    n24 = core.neg(n2)
    n25 = core.neg(n13)
    n26 = core.neg(n20)
    r0 = n26
    r1 = n13
}

layout {
    node n13 at (472, 112)
    node n20 at (712, 408)
    node n25 at (672, 72)
    node n26 at (720, 584)
}
";
