//! What the About dialog says. `tools/package.sh` reads the constants for the Mac's own About window.

use bevy::render::renderer::RenderAdapterInfo;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TAGLINE: &str = "Hold the Beacon. A tower defence game for Apple silicon Macs.";
pub const COPYRIGHT: &str = "© 2026 Hendrik Reh";
pub const LICENCE: &str = "Free for noncommercial use under the PolyForm Noncommercial License 1.0.0.";
pub const ENGINE: &str = "Bevy 0.20.1, written in Rust";
pub const THANKS: &str = "Bevy is open source, licensed under MIT or Apache 2.0.";

/// The Mac it runs on, as far as a bug report needs it.
fn machine(graphics: Option<&RenderAdapterInfo>) -> [(&'static str, String); 2] {
    let system = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok().and_then(|s| product_version(&s));
    [
        ("System", system.map_or("macOS".into(), |v| format!("macOS {v}"))),
        ("Graphics", graphics.map_or("unknown".into(), |g| format!("{}, {:?}", g.name, g.backend))),
    ]
}

/// What "Copy for a Bug Report" puts on the clipboard. Nothing in it says who the player is.
pub fn report(graphics: Option<&RenderAdapterInfo>) -> String {
    let mut s = format!("Skarnfall {VERSION}\n");
    for (k, v) in machine(graphics) {
        s += &format!("{k}: {v}\n");
    }
    s
}

/// Technical details, the ones worth adding to a bug report first.
pub fn facts(graphics: Option<&RenderAdapterInfo>) -> Vec<(&'static str, String)> {
    let mut facts = machine(graphics).to_vec();
    facts.extend([
        ("Engine", ENGINE.into()),
        ("Made with", "Blender for the models, synthesized sound and music".into()),
        ("Progress", "~/Library/Application Support/Skarnfall".into()),
        ("Source", env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://").into()),
    ]);
    facts
}

fn product_version(plist: &str) -> Option<String> {
    let after = plist.split_once("<key>ProductVersion</key>")?.1;
    Some(after.split_once("<string>")?.1.split_once("</string>")?.0.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_version_is_the_one_we_build_with() {
        let lock = include_str!("../Cargo.lock");
        let bevy = lock.split_once("name = \"bevy\"\nversion = \"").unwrap().1.split_once('"').unwrap().0;
        assert!(ENGINE.starts_with(&format!("Bevy {bevy},")), "{ENGINE}, but Cargo.lock has {bevy}");
    }

    #[test]
    fn the_system_version_is_read_from_the_plist() {
        let plist = "<key>ProductUserVisibleVersion</key>\n<string>1</string>\n<key>ProductVersion</key>\n\t<string>15.6.1</string>";
        assert_eq!(product_version(plist).as_deref(), Some("15.6.1"));
        assert_eq!(product_version("nothing here"), None);
    }

    #[test]
    fn the_bug_report_has_version_system_and_graphics() {
        let report = report(None);
        let lines: Vec<_> = report.lines().collect();
        assert_eq!(lines.len(), 3, "{report}");
        assert_eq!(lines[0], format!("Skarnfall {}", env!("CARGO_PKG_VERSION")));
        assert!(lines[1].starts_with("System: macOS"), "{report}");
        assert_eq!(lines[2], "Graphics: unknown");
        // The dialog shows the same lines.
        let facts = facts(None);
        assert_eq!(lines[1..], facts[..2].iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>());
    }

    #[test]
    fn the_licence_is_the_one_in_the_repository() {
        let file = include_str!("../LICENSE.md");
        assert!(LICENCE.contains(file.lines().find_map(|l| l.strip_prefix("# ")).unwrap()));
        assert!(file.starts_with(&format!("Required Notice: {}", COPYRIGHT.replace('©', "Copyright"))));
        assert_eq!(env!("CARGO_PKG_LICENSE"), "PolyForm-Noncommercial-1.0.0");
    }

    /// The package script takes these lines from this file, so they have to keep their form.
    #[test]
    fn the_package_script_finds_the_texts() {
        let (me, script) = (include_str!("about.rs"), include_str!("../tools/package.sh"));
        for (name, value) in [("TAGLINE", TAGLINE), ("COPYRIGHT", COPYRIGHT), ("LICENCE", LICENCE), ("ENGINE", ENGINE), ("THANKS", THANKS)] {
            assert!(me.contains(&format!("\npub const {name}: &str = \"{value}\";\n")), "{name} moved");
            assert!(script.contains(&format!("$(about {name})")), "package.sh does not use {name}");
        }
    }
}
