use crate::browser::{Browser, serve};
use std::path::Path;
pub fn smoke(root: &Path) -> Result<(), String> {
    let port = serve(crate::build::dist(root), 0)?;
    let mut b = Browser::launch()?;
    let shots = std::path::PathBuf::from(std::env::var("TS_SHOTS").unwrap_or_else(|_| "/tmp/shots".into()));
    b.size(390, 844, 2.0, false)?;
    b.call("Page.addScriptToEvaluateOnNewDocument", serde_json::json!({"source": "window.__ev=[];for(const k of ['ready','result','complete','error'])addEventListener('applet:'+k,e=>__ev.push([k,e.detail]),true)"}))?;
    b.open(&format!("http://127.0.0.1:{port}/smoke/"))?;
    std::thread::sleep(std::time::Duration::from_millis(1500));
    println!("errors {:?}", b.errors());
    println!("events {}", b.eval("JSON.stringify(window.__ev)")?);
    println!("state {}", b.eval("(()=>{const h=document.querySelector('[standalone]');return [h.constructor.name, h instanceof HTMLElement, h.getAttribute('data-state'), !!h.shadowRoot, h.shadowRoot&&h.shadowRoot.textContent.slice(0,300)].join(' | ')})()")?);
    b.shot(&shots.join("smoke-light.png"))?;
    let at = |b: &mut Browser, sel: &str| -> Result<(f64, f64), String> {
        let v = b.eval(&format!("(()=>{{const r=document.querySelector('[standalone]').shadowRoot.querySelector({sel:?}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()"))?;
        Ok((v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)))
    };
    let (x, y) = at(&mut b, "#click")?;
    b.click(x, y)?;
    std::thread::sleep(std::time::Duration::from_millis(220));
    b.shot(&shots.join("smoke-click.png"))?;
    let (x, y) = at(&mut b, "input[type=text]")?;
    b.click(x, y)?;
    b.call("Input.insertText", serde_json::json!({"text":"圖書館 hello"}))?;
    // drag the second tile into the row
    let (x, y) = at(&mut b, ".bank .tile:nth-of-type(2)")?;
    let (zx, zy) = at(&mut b, ".rail")?;
    b.mouse("mousePressed", x, y)?;
    for i in 1..=10 {
        let k = f64::from(i) / 10.0;
        b.drag_to(x + (zx - x) * k, y + (zy - y) * k)?;
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    b.shot(&shots.join("smoke-drag.png"))?;
    b.mouse("mouseReleased", zx, zy)?;
    std::thread::sleep(std::time::Duration::from_millis(250));
    println!(
        "echo {} row {}",
        b.eval("document.querySelector('[standalone]').shadowRoot.querySelector('#echo').textContent")?,
        b.eval("document.querySelector('[standalone]').shadowRoot.querySelector('.rail').textContent")?
    );
    // tap a word
    let (x, y) = at(&mut b, "[data-word='圖書館']")?;
    b.click(x, y)?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    b.shot(&shots.join("smoke-card.png"))?;
    b.key("Escape", "", false)?;
    let (x, y) = at(&mut b, "#ts-settings")?;
    b.click(x, y)?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    b.shot(&shots.join("smoke-settings.png"))?;
    b.key("Escape", "", false)?;
    b.eval("document.querySelector('[standalone]').shadowRoot.querySelector('canvas').scrollIntoView()")?;
    let (x, y) = at(&mut b, "canvas")?;
    b.mouse("mousePressed", x - 60.0, y - 60.0)?;
    for i in 1..=20 {
        let k = f64::from(i) * 6.0;
        b.drag_to(x - 60.0 + k, y - 60.0 + k * (1.0 + (k / 20.0).sin() * 0.3))?;
    }
    b.mouse("mouseReleased", x + 60.0, y + 60.0)?;
    let (x, y) = at(&mut b, ".btn")?;
    b.click(x, y)?;
    std::thread::sleep(std::time::Duration::from_millis(900));
    b.media(true, false)?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    b.shot(&shots.join("smoke-dark.png"))?;
    println!("sound {}", b.eval("document.querySelector('[standalone]').shadowRoot.querySelector('#sound').textContent")?);
    println!("errors {:?}", b.errors());
    println!("storage {}", b.eval("JSON.stringify(Object.keys(localStorage))")?);
    Ok(())
}
