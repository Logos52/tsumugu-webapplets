//! Very small pictures of the applets for the README: `cargo xtask thumbs [applet ...]`.

use crate::browser::{Browser, base64, serve};
use crate::{build, look};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

/// The window, and the width of the picture. The README shows it at half that width.
const WINDOW: (u32, u32) = (360, 640);
const WIDTH: f64 = 240.0;

/// Repeats the recorded steps of each applet up to the screen that shows most of it, and
/// writes that screen to `docs/thumbs/{slug}.webp`.
pub fn thumbs(root: &Path, names: &[String]) -> Result<(), String> {
    let chosen: Vec<_> = build::chosen(root, names)?.into_iter().filter(|c| c.dir.join("play.json").is_file()).collect();
    let mut args: Vec<String> = chosen.iter().map(|c| c.name.clone()).collect();
    args.push("--play".into());
    build::build(root, &args)?;
    let out = root.join("docs/thumbs");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let port = serve(build::dist(root), 0)?;
    let mut b = Browser::launch()?;
    for c in chosen {
        let file = c.dir.join("play.json");
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let plan: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        b.size(WINDOW.0, WINDOW.1, 2.0, true)?;
        b.media(false, true)?;
        let id = look::begin(&mut b, &format!("http://127.0.0.1:{port}/{}/", c.slug), &plan)?;
        let steps = plan["steps"].as_array().cloned().unwrap_or_default();
        // After the first answer both the exercise and its feedback are on the screen. An
        // applet without answers is shown in the middle of its recording.
        let last = steps.iter().position(|s| s["results"].as_u64() > Some(0)).unwrap_or(steps.len() / 2);
        for s in steps.iter().take(last + 1).filter(|s| s["act"] != "device") {
            look::act(&mut b, s).map_err(|e| format!("{}: {e}", c.slug))?;
            look::settle(&mut b, s["state"].as_str().unwrap_or_default())?;
        }
        sleep(Duration::from_millis(500));
        let (w, h) = WINDOW;
        // A picture is cut from the whole page, so it has to start where the window does.
        let y = b.eval("scrollY")?;
        let clip = json!({ "x": 0, "y": y, "width": w, "height": h, "scale": WIDTH / f64::from(w) / 2.0 });
        let r = b.call("Page.captureScreenshot", json!({ "format": "webp", "quality": 84, "clip": clip }))?;
        let bytes = base64(r["data"].as_str().unwrap_or_default());
        println!("{:>3} {:<36} {:>3} KB", c.no, c.slug, bytes.len().div_ceil(1024));
        fs::write(out.join(format!("{}.webp", c.slug)), bytes).map_err(|e| e.to_string())?;
        b.call("Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": id }))?;
    }
    Ok(())
}
