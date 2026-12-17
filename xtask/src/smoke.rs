//! Temporary: plays a list of steps in a browser and takes pictures.
use crate::browser::{Browser, serve};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub fn smoke(root: &Path) -> Result<(), String> {
    let file = std::env::args().nth(2).ok_or("cargo xtask smoke steps.json")?;
    let plan: Value = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let port = serve(crate::build::dist(root), 0)?;
    let mut b = Browser::launch()?;
    let out = std::path::PathBuf::from(plan["out"].as_str().unwrap_or("/tmp"));
    let slug = plan["slug"].as_str().ok_or("slug")?;
    for (i, size) in plan["sizes"].as_array().into_iter().flatten().enumerate() {
        let n = |k: usize| size[k].as_f64().unwrap_or(0.0);
        b.size(n(0) as u32, n(1) as u32, 2.0, n(0) < 600.0)?;
        b.media(size[2] == "dark", false)?;
        b.open(&format!("http://127.0.0.1:{port}/{slug}/"))?;
        std::thread::sleep(Duration::from_millis(900));
        for s in plan["steps"].as_array().into_iter().flatten() {
            let (what, arg) = (s[0].as_str().unwrap_or(""), &s[1]);
            let at = |b: &mut Browser, sel: &str| -> Result<(f64, f64, f64, f64), String> {
                let v = b.eval(&format!("(()=>{{const r=document.querySelector('[standalone]').shadowRoot.querySelector({sel:?}).getBoundingClientRect();return [r.x,r.y,r.width,r.height]}})()"))?;
                let f = |i: usize| v[i].as_f64().unwrap_or(0.0);
                Ok((f(0), f(1), f(2), f(3)))
            };
            match what {
                "click" => {
                    let (x, y, w, h) = at(&mut b, arg.as_str().unwrap_or(""))?;
                    b.click(x + w / 2.0, y + h / 2.0)?;
                }
                "key" => b.key(arg.as_str().unwrap_or(""), "", false)?,
                "type" => {
                    b.call("Input.insertText", serde_json::json!({"text": arg}))?;
                }
                "wait" => std::thread::sleep(Duration::from_millis(arg.as_u64().unwrap_or(0))),
                "eval" => println!("{}", b.eval(arg.as_str().unwrap_or(""))?),
                "draw" => {
                    let (x, y, w, _) = at(&mut b, arg.as_str().unwrap_or(""))?;
                    let pts: Vec<(f64, f64)> = s[2]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| (x + p[0].as_f64().unwrap_or(0.0) / 1024.0 * w, y + p[1].as_f64().unwrap_or(0.0) / 1024.0 * w))
                        .collect();
                    b.mouse("mousePressed", pts[0].0, pts[0].1)?;
                    for p in &pts {
                        b.drag_to(p.0, p.1)?;
                    }
                    if s[3] != "hold" {
                        let l = pts[pts.len() - 1];
                        b.mouse("mouseReleased", l.0, l.1)?;
                    }
                }
                "shot" => b.shot(&out.join(format!(
                    "{slug}-{}-{}{}.png",
                    arg.as_str().unwrap_or(""),
                    n(0) as u32,
                    if size[2] == "dark" { "-dark" } else { "" }
                )))?,
                other => return Err(format!("unknown step {other}")),
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        println!("{i}: errors {:?}", b.errors());
    }
    Ok(())
}
