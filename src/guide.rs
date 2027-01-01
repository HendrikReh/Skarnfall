//! The player's guide quotes these numbers. When a test here fails, it prints the rows to paste.

use skarnfall_core::data::*;

fn check(page: &str, rows: Vec<String>) {
    let text = std::fs::read_to_string(format!("{}/{page}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let missing: Vec<_> = rows.iter().filter(|r| !text.contains(r.as_str())).collect();
    assert!(missing.is_empty(), "{page} needs:\n{}", rows.join("\n"));
}

#[test]
fn towers() {
    let use_for = [
        "the first waves, ground and air",
        "nibs, veils, everyday work",
        "crowds on the ground, not flyers",
        "slowing, ground and air",
        "tight groups",
        "Bulwarks, Cathedrals, long straight roads",
        "veils: 2.5 times the damage to flyers",
        "Sextons, and anything else on foot",
        "holding creatures where your guns reach them",
    ];
    let three = |f: &dyn Fn(usize) -> f32| [0, 1, 2].map(|l| format!("{:.0}", f(l))).join(" / ");
    let rows = TOWERS.iter().zip(use_for).map(|(d, u)| {
        let shots = crate::ui::volley(d.kind);
        let damage = if d.kind == TowerKind::Barricade { "none".into() } else { three(&|l| d.damage[l] * d.rate[l] * shots) };
        format!(
            "        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td class=\"wide\">{u}</td></tr>",
            d.name, three(&|l| d.cost[l] as f32), damage, three(&|l| d.range[l] * 4.0)
        )
    });
    check("pages/guide.html", rows.collect());
    let last = |v: [String; 3]| format!("{}, {} or {}", v[0], v[1], v[2]);
    let supply = TowerKind::Minefield
        .def()
        .rate
        .map(|r| format!("{:.1}", 1.0 / r));
    check(
        "pages/guide.html",
        vec![
            format!("It holds {} mines", last(MINES.map(|m| m.to_string()))),
            format!("a new mine every {} seconds", last(supply)),
        ],
    );
    let built = ["1, barbed wire", "2, steel hedgehogs", "3, concrete teeth"];
    let slows = SNAG.iter().zip(built).map(|(s, b)| {
        let cells = s.map(|v| {
            if v > 0.0 {
                format!("<td>{:.0}%</td>", v * 100.0)
            } else {
                "<td>not at all</td>".into()
            }
        });
        format!("        <tr><th>{b}</th>{}</tr>", cells.concat())
    });
    check("pages/guide.html", slows.collect());
    check(
        "pages/guide.html",
        vec![format!(
            "never drops below {:.0}% of its usual speed",
            MIN_PACE * 100.0
        )],
    );
    check(
        "pages/index.html",
        TOWERS
            .iter()
            .map(|d| {
                format!(
                    "<h3>{}</h3>\n          <p class=\"cost\">{} ore</p>",
                    d.name, d.cost[0]
                )
            })
            .collect(),
    );
}

#[test]
fn creatures() {
    let know = [
        "Fast, and always in swarms",
        "Walks in long columns",
        "Flies in a wide arc and ignores the road. Mortars cannot hit it.",
        "Bursts into five nibs when it dies",
        "Heals every Skarn within 18 m by 13% about every two seconds, except Cathedrals",
        "Slow and very tough. Bring a Lance or mortars.",
        "Calls a drudge and three nibs every five and a half seconds",
        "Digs under most of the road. <a href=\"#sexton\">Down there, only mines hurt it.</a>",
    ];
    let rows = BUGS.iter().zip(know).map(|(b, k)| {
        format!("        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"wide\">{k}</td></tr>", b.name, b.hp, b.armor, b.bounty, b.bite)
    });
    check("pages/guide.html", rows.collect());
}

#[test]
fn maps_and_difficulty() {
    let expect = [
        "One road with six bends. The first Sexton in wave 5, three Bulwarks at the end.",
        "Two roads that meet before the Beacon, Choristers, Sextons, and Veils in numbers.",
        "Two roads from two hives, every kind of Skarn and three Cathedrals.",
    ];
    let rows = MAPS.iter().zip(expect).map(|(m, e)| {
        format!(
            "        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{e}</td></tr>",
            m.name,
            m.waves.len(),
            m.lanes.len(),
            m.start_ore
        )
    });
    check("pages/guide.html", rows.collect());
    let who = [
        "A first look, or a quiet evening",
        "The way the maps are meant",
        "You know your towers and want to sweat",
    ];
    let rows = Difficulty::ALL.iter().zip(who).map(|(d, w)| {
        format!(
            "        <tr><th>{}</th><td>{:.0}%</td><td>{w}</td></tr>",
            d.name(),
            d.hp() * 100.0
        )
    });
    check("pages/guide.html", rows.collect());
    assert!(
        MAPS.iter().map(|m| m.waves.len()).sum::<usize>() == 41,
        "the landing page says 41 waves"
    );
}
