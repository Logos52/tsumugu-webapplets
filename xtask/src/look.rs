use crate::browser::{Browser, serve};
use crate::build;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

const HELP: &str = "usage: cargo xtask look <applet> [--steps=play] [--size=390x780]... [--dark] [--all] [--no-build]

  --steps=NAME   replay NAME.json from the applet's folder (default: play)
  --size=WxH     size of the window; may be given several times (default: 390x780)
  --dark         dark colours
  --all          a picture after every step, not only the first of each state and of each verdict
  --no-build     use what is in dist/";

const FIND: &str = r#"
const root = document.querySelector('[standalone]').shadowRoot;
const at = p => p.reduce((n, i) => n && n.childNodes[i], root.querySelector('.ts').firstChild);
const text = n => n.nodeType == 3 ? n.data : n.nodeType != 1 || n.getAttribute('aria-hidden') == 'true' ? '' : [...n.childNodes].map(text).join(' ');
const flat = s => s.replace(/\s+/g, '');
const named = (p, name) => {
  const e = at(p), same = e => flat(e.getAttribute('aria-label') ?? text(e)) == flat(name);
  if (!name || e?.nodeType == 1 && same(e)) return e;
  const l = [...root.querySelectorAll('button,input,select,textarea,a[href],summary,[role=button]')].filter(e => same(e) && e.getClientRects().length);
  return l.length == 1 ? l[0] : e;
};
"#;

pub fn look(root: &Path, args: &[String]) -> Result<(), String> {
    let (flags, names): (Vec<String>, Vec<String>) = args.iter().cloned().partition(|a| a.starts_with("--"));
    if names.is_empty() || flags.iter().any(|f| f == "--help") {
        return Err(HELP.into());
    }
    let has = |f: &str| flags.iter().any(|x| x == f);
    let value = |f: &str| flags.iter().filter_map(|x| x.strip_prefix(f)?.strip_prefix('=')).map(String::from).collect::<Vec<_>>();
    let steps_name = value("--steps").pop().unwrap_or_else(|| "play".into());
    let mut sizes = Vec::new();
    for s in value("--size") {
        let (w, h) = s.split_once('x').ok_or("--size needs WIDTHxHEIGHT, for example 390x780")?;
        sizes.push((w.parse().map_err(|_| HELP)?, h.parse().map_err(|_| HELP)?));
    }
    if sizes.is_empty() {
        sizes.push((390, 780));
    }
    if !has("--no-build") {
        let mut a = names.clone();
        a.push("--play".into());
        build::build(root, &a)?;
    }
    let port = serve(build::dist(root), 0)?;
    let mut b = Browser::launch()?;
    let mut wrong = 0;
    for c in build::chosen(root, &names)? {
        let file = root.join("applets").join(&c.name).join(format!("{steps_name}.json"));
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}. Run the applet's tests first.", file.display()))?;
        let plan: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        for (w, h) in &sizes {
            let name = format!("{steps_name}-{w}x{h}{}", if has("--dark") { "-dark" } else { "" });
            let out = root.join("target/look").join(&c.slug).join(&name);
            let _ = fs::remove_dir_all(&out);
            b.size(*w, *h, 1.0, *w < 600)?;
            b.media(has("--dark"), false)?;
            let url = format!("http://127.0.0.1:{port}/{}/", c.slug);
            let (pictures, faults) = replay(&mut b, &url, &plan, &out, has("--all"))?;
            wrong += faults.len();
            for f in &faults {
                println!("{} {name}: {f}", c.slug);
            }
            let per_row = if *w < 600 { 4 } else { 2 };
            let sheet = root.join("target/look").join(&c.slug).join(format!("{name}.png"));
            contact_sheet(&mut b, &out, &pictures, (*w, *h), per_row, &sheet)?;
            println!("{} {name}: {} pictures, {}", c.slug, pictures.len(), sheet.display());
        }
    }
    if wrong > 0 { Err(format!("{wrong} problems")) } else { Ok(()) }
}

type Replayed = (Vec<String>, Vec<String>);

pub fn begin(b: &mut Browser, url: &str, plan: &Value) -> Result<Value, String> {
    let early = format!(
        "window.__cfg={};new MutationObserver(()=>{{const e=document.querySelector('[standalone]');if(e&&!e.__c){{e.__c=1;e.config=window.__cfg}}}}).observe(document,{{childList:true,subtree:true}});",
        plan["config"]
    );
    let id = b.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": early }))?["identifier"].clone();
    const HERE: &str = "!window.__old&&!!document.querySelector('[standalone]')?.getAttribute('data-state')";
    b.open(url)?;
    b.until(HERE, 15_000)?;
    b.eval("localStorage.clear();window.__old=1")?;
    b.open(url)?;
    b.until(HERE, 15_000)?;
    for _ in 0..60 {
        if !matches!(state(b)?.as_str(), "" | "loading") {
            break;
        }
        sleep(Duration::from_millis(50));
    }
    Ok(id)
}

pub fn state(b: &mut Browser) -> Result<String, String> {
    Ok(b.eval("document.querySelector('[standalone]').getAttribute('data-state')||''")?.as_str().unwrap_or_default().to_string())
}

fn view(b: &mut Browser) -> Result<String, String> {
    let v = b.eval(&format!("(()=>{{{FIND}return root.host.dataset.state+' '+(root.querySelector('.dock')?.className||'')}})()"))?;
    Ok(v.as_str().unwrap_or_default().to_string())
}

fn calm(b: &mut Browser) -> Result<(), String> {
    let slides = "root.getAnimations().some(a=>/^(slide|fly)$/.test(a.id)&&a.playState=='running')";
    b.eval(&format!("(async()=>{{{FIND}for(let i=0;i<60&&{slides};i++)await new Promise(requestAnimationFrame)}})()")).map(|_| ())
}

pub fn settle(b: &mut Browser, want: &str) -> Result<String, String> {
    let mut now = state(b)?;
    for _ in 0..80 {
        if now == want {
            break;
        }
        sleep(Duration::from_millis(50));
        now = state(b)?;
    }
    Ok(now)
}

fn replay(b: &mut Browser, url: &str, plan: &Value, out: &Path, all: bool) -> Result<Replayed, String> {
    let id = begin(b, url, plan)?;
    let mut faults = Vec::new();
    let mut pictures: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut shot = |b: &mut Browser, label: &str| -> Result<(), String> {
        let name = format!("{:02}-{label}.png", pictures.len() + 1);
        b.shot(&out.join(&name))?;
        pictures.push(name);
        Ok(())
    };
    let first = state(b)?;
    shot(b, &first)?;
    seen.push(view(b)?);
    let steps: Vec<Value> = plan["steps"].as_array().cloned().unwrap_or_default();
    for (i, s) in steps.iter().enumerate() {
        let what =
            format!("step {} ({} {})", i + 1, s["act"].as_str().unwrap_or(""), s["name"].as_str().or(s["key"].as_str()).unwrap_or(""));
        if s["act"] == "device" {
            println!("  {what}: needs a device, so the replay ends here");
            break;
        }
        let done = act(b, s).and_then(|()| b.eval("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))").map(|_| ()));
        if let Err(e) = done {
            faults.push(format!("{what}: {e}"));
            break;
        }

        let want = s["state"].as_str().unwrap_or_default();
        let now = settle(b, want)?;
        let view = view(b)?;
        if all || !seen.contains(&view) || i + 1 == steps.len() {
            sleep(Duration::from_millis(380));
            shot(b, &now)?;
            seen.push(view);
        }
        if now != want {
            faults.push(format!("{what}: the state is {now:?}, not {want:?}"));
            shot(b, "wrong")?;
            break;
        }
    }
    let wide = b.eval("document.documentElement.scrollWidth-innerWidth")?.as_f64().unwrap_or(0.0);
    if wide > 1.0 {
        faults.push(format!("the page is {wide} px wider than the window"));
    }
    faults.extend(b.errors());
    b.call("Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": id }))?;
    Ok((pictures, faults))
}

fn rect(b: &mut Browser, path: &Value, name: &Value) -> Result<[f64; 4], String> {
    let v = b.eval(&format!(
        "(()=>{{{FIND}const e=named({path},{name});if(!e||!e.getBoundingClientRect)return null;e.scrollIntoView({{block:'nearest',inline:'nearest'}});const r=e.getBoundingClientRect();\
         const d=root.querySelector('.dock');if(d&&!d.contains(e)){{const t=d.getBoundingClientRect().top;if(getComputedStyle(d).position=='sticky'&&r.bottom>t)scrollBy(0,r.bottom-t+8)}}\
         const q=e.getBoundingClientRect();return [q.x,q.y,q.width,q.height]}})()"
    ))?;
    if v.is_null() {
        return Err("the element is not on the page".into());
    }
    let n = |i: usize| v[i].as_f64().unwrap_or(0.0);
    Ok([n(0), n(1), n(2), n(3)])
}

pub fn act(b: &mut Browser, s: &Value) -> Result<(), String> {
    let text = s["text"].as_str().unwrap_or_default();
    match s["act"].as_str().unwrap_or_default() {
        "click" => {
            calm(b)?;
            let [x, y, w, h] = rect(b, &s["path"], &s["name"])?;
            b.click(x + w / 2.0, y + h / 2.0)
        }
        "type" => {
            rect(b, &s["path"], &Value::Null)?;
            b.eval(&format!("(()=>{{{FIND}const e=at({});e.focus();e.select&&e.select()}})()", s["path"]))?;
            if text.is_empty() {
                return b.key("Backspace", "", false);
            }
            b.call("Input.insertText", json!({ "text": text })).map(|_| ())
        }
        "set" => b
            .eval(&format!(
                "(()=>{{{FIND}const e=at({});const v={};if(e.type=='checkbox'||e.type=='radio'){{if(String(e.checked)!=v)e.click()}}\
                 else{{e.value=v;e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}))}}}})()",
                s["path"], s["text"]
            ))
            .map(|_| ()),
        "key" => b.key(s["key"].as_str().unwrap_or_default(), s["code"].as_str().unwrap_or_default(), false),
        "drag" => {
            calm(b)?;
            let [x, y, w, h] = rect(b, &s["path"], &Value::Null)?;
            let [zx, zy, zw, zh] = rect(b, &s["to"], &Value::Null)?;
            let from = (x + w / 2.0, y + h / 2.0);

            let spot = b.eval(&format!(
                "(()=>{{{FIND}const me=at({}),z=at({});const k=[...z.querySelectorAll('[data-drag]')].filter(e=>e!==me&&e.offsetWidth);const i={};\
                 if(!k.length)return null;const r=(k[i]||k[k.length-1]).getBoundingClientRect();return k[i]?[r.x+3,r.y+r.height/2,r.x+r.width/2,r.y+3]:[r.right+6,r.y+r.height/2,r.x+r.width/2,r.bottom+3]}})()",
                s["path"], s["to"], s["index"].as_u64().unwrap_or(0)
            ))?;
            let to = if spot.is_null() {
                (zx + zw / 2.0, zy + zh / 2.0)
            } else {
                (spot[0].as_f64().unwrap_or(zx).min(zx + zw - 2.0), spot[1].as_f64().unwrap_or(zy))
            };
            b.call("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": from.0, "y": from.1, "button": "none", "buttons": 0 }))?;
            b.mouse("mousePressed", from.0, from.1)?;
            for i in 1..=12 {
                let k = f64::from(i) / 12.0;
                b.drag_to(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)?;
            }
            b.mouse("mouseReleased", to.0, to.1)
        }
        "draw" => {
            let [x, y, w, h] = rect(b, &s["path"], &Value::Null)?;
            let size = |i: usize| s["size"][i].as_f64().unwrap_or(1024.0);
            let pts: Vec<(f64, f64)> = s["points"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| (x + p[0].as_f64().unwrap_or(0.0) / size(0) * w, y + p[1].as_f64().unwrap_or(0.0) / size(1) * h))
                .collect();
            let (Some(a), Some(z)) = (pts.first(), pts.last()) else { return Ok(()) };
            b.mouse("mousePressed", a.0, a.1)?;
            for p in &pts {
                b.drag_to(p.0, p.1)?;
                sleep(Duration::from_millis(6));
            }
            b.mouse("mouseReleased", z.0, z.1)
        }

        "other" => b
            .eval(&format!(
                "(()=>{{const r={},k='tsumugu:'+r.learnerId+':shared-log-';const all=Object.keys(localStorage).filter(x=>x.startsWith(k)).sort();\
                 const at=all.pop()||k+'0001',old=localStorage.getItem(at);localStorage.setItem(at,(old?old+'\\n':'')+JSON.stringify(r));\
                 dispatchEvent(new StorageEvent('storage',{{key:at}}))}})()",
                s["result"]
            ))
            .map(|_| ()),
        "wait" => {
            sleep(Duration::from_millis(s["ms"].as_f64().unwrap_or(0.0).min(6000.0) as u64));
            Ok(())
        }
        other => Err(format!("unknown step {other:?}")),
    }
}

fn contact_sheet(b: &mut Browser, dir: &Path, names: &[String], size: (u32, u32), per_row: u32, to: &Path) -> Result<(), String> {
    let pictures: String = names
        .iter()
        .map(|n| format!("<figure><figcaption>{}</figcaption><img src=\"{n}\"></figure>", n.trim_end_matches(".png")))
        .collect();
    let page = format!(
        "<!doctype html><meta charset=utf-8><style>body{{margin:8px;display:grid;grid-template-columns:repeat({per_row},{}px);gap:8px;background:#777}}figure{{margin:0}}figcaption{{font:14px sans-serif;background:#222;color:#fff;padding:3px 6px}}img{{display:block;width:100%}}</style>{pictures}",
        size.0
    );
    fs::write(dir.join("sheet.html"), page).map_err(|e| e.to_string())?;
    let rows = (names.len() as u32).div_ceil(per_row);
    b.size(per_row.min(names.len() as u32) * (size.0 + 8) + 8, rows * (size.1 + 32) + 8, 1.0, false)?;
    b.media(false, false)?;
    b.open(&format!("file://{}", dir.join("sheet.html").display()))?;
    b.until("!!document.querySelector('figure')&&[...document.images].every(i=>i.complete&&i.naturalWidth)", 15_000)?;
    sleep(Duration::from_millis(100));
    b.shot(to)
}
