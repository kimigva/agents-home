use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};

const MOCKUPS_HTML: &str = include_str!("../../../mockups/public/index.html");
const BG_WORK_LOOP: &[u8] = include_bytes!("../../public/bg-work-loop.mp4");
const BG_DAY_LOOP: &[u8] = include_bytes!("../../public/bg-day-loop.mp4");

struct ServerState {
    port: u16,
    vault_path: Arc<Mutex<PathBuf>>,
}

static SERVER_STATE: OnceLock<ServerState> = OnceLock::new();
static APP_HANDLE: OnceLock<Mutex<Option<tauri::AppHandle>>> = OnceLock::new();

pub fn set_app_handle(handle: tauri::AppHandle) {
    let lock = APP_HANDLE.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(handle);
    }
}

fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join("Library/Application Support/app.agents-home.desktop")
    }
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("USERPROFILE").map(|u| format!("{u}\\AppData\\Roaming")))
            .unwrap_or_else(|_| ".".to_string());
        PathBuf::from(base).join("app.agents-home.desktop")
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".config/app.agents-home.desktop")
    }
}

fn write_runtime_info(port: u16, vault: &Path) {
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let info = json!({
        "port": port,
        "pid": std::process::id(),
        "vault": vault.to_string_lossy(),
    });
    if let Ok(pretty) = serde_json::to_string_pretty(&info) {
        let _ = fs::write(dir.join("runtime.json"), format!("{pretty}\n"));
    }
}

pub fn ensure_started(vault: PathBuf) -> Result<String, String> {
    if let Some(st) = SERVER_STATE.get() {
        if let Ok(mut vp) = st.vault_path.lock() {
            *vp = vault.clone();
        }
        write_runtime_info(st.port, &vault);
        return Ok(format!("http://127.0.0.1:{}", st.port));
    }

    let mut listener_opt = None;
    let mut chosen_port = 0u16;
    for port in 4322..=4340 {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", port)) {
            chosen_port = port;
            listener_opt = Some(l);
            break;
        }
    }
    let listener = listener_opt.ok_or_else(|| "Нет свободного порта для движка макетов".to_string())?;
    write_runtime_info(chosen_port, &vault);
    let vault_arc = Arc::new(Mutex::new(vault));
    let vault_bg = Arc::clone(&vault_arc);

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let v = Arc::clone(&vault_bg);
            thread::spawn(move || {
                handle_conn(stream, v);
            });
        }
    });

    let _ = SERVER_STATE.set(ServerState {
        port: chosen_port,
        vault_path: vault_arc,
    });
    Ok(format!("http://127.0.0.1:{chosen_port}"))
}

fn resolve_open_target(vault: &Path, body: &Value) -> Result<Value, String> {
    let explicit_kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("auto");
    let explicit_id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
    let raw_path = body.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();

    if explicit_kind == "mockup" && !explicit_id.is_empty() {
        if let Some(dir) = find_mockup_dir(vault, explicit_id) {
            return Ok(json!({
                "kind": "mockup",
                "id": explicit_id,
                "dirPath": dir.to_string_lossy(),
            }));
        }
        return Err(format!("Макет «{explicit_id}» не найден"));
    }

    if raw_path.is_empty() {
        return Err("Не передан path или id".to_string());
    }

    let expanded = if let Some(rest) = raw_path.strip_prefix("~/").or_else(|| raw_path.strip_prefix("~\\")) {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        PathBuf::from(home).join(rest)
    } else {
        PathBuf::from(raw_path)
    };
    let abs_path = if expanded.is_absolute() {
        expanded
    } else {
        vault.join(expanded)
    };
    let canon = fs::canonicalize(&abs_path).unwrap_or(abs_path);
    let canon_vault = fs::canonicalize(vault).unwrap_or_else(|_| vault.to_path_buf());

    // 1. Check if path is a mockup directory or file inside a mockup (walk up to 3 parents)
    let mut cur = Some(canon.as_path());
    for _ in 0..4 {
        let Some(p) = cur else { break };
        if p.is_dir() && p.join("project.json").exists() {
            let p_canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            for (mid, mdir) in all_mockup_dirs(vault) {
                let m_canon = fs::canonicalize(&mdir).unwrap_or(mdir.clone());
                if m_canon == p_canon {
                    return Ok(json!({
                        "kind": "mockup",
                        "id": mid,
                        "dirPath": mdir.to_string_lossy(),
                    }));
                }
            }
        }
        if p == canon_vault {
            break;
        }
        cur = p.parent();
    }

    // 2. Check if path is an artifact (HTML file, artifact folder with index.html/README.md, or file inside artifacts/)
    if canon.is_dir() {
        let idx = canon.join("index.html");
        if idx.is_file() {
            return Ok(json!({
                "kind": "artifact",
                "path": idx.to_string_lossy(),
            }));
        }
        let readme = canon.join("README.md");
        if readme.is_file() && canon.to_string_lossy().replace('\\', "/").contains("/artifacts/") {
            return Ok(json!({
                "kind": "artifact",
                "path": readme.to_string_lossy(),
            }));
        }
    }
    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "html" || (canon.is_file() && canon.to_string_lossy().replace('\\', "/").contains("/artifacts/")) {
        return Ok(json!({
            "kind": "artifact",
            "path": canon.to_string_lossy(),
        }));
    }

    // 3. Check if path is a project task folder or context.md inside it
    if let Ok(rel) = canon.strip_prefix(&canon_vault) {
        let comps: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        if comps.len() >= 4 && comps[0] == "projects" && comps[2] == "tasks" {
            return Ok(json!({
                "kind": "task",
                "projectId": comps[1],
                "taskId": comps[3],
            }));
        }
    }

    // 4. Fallback: markdown / text document
    if canon.is_file() {
        return Ok(json!({
            "kind": "doc",
            "path": canon.to_string_lossy(),
        }));
    }

    Err(format!("Не удалось определить тип объекта: {}", canon.display()))
}

fn find_mockup_dir(vault: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return None;
    }
    for root in [vault.join("mockups"), vault.join("apps/mockups/projects")] {
        let cand = root.join(id);
        if cand.join("project.json").exists() {
            return Some(cand);
        }
    }
    for (mid, dir) in all_mockup_dirs(vault) {
        if mid == id {
            return Some(dir);
        }
    }
    None
}

fn all_mockup_dirs(vault: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in [vault.join("mockups"), vault.join("apps/mockups/projects")] {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("project.json").exists() {
                let id = entry.file_name().to_string_lossy().to_string();
                if seen.insert(id.clone()) {
                    out.push((id, p));
                }
            }
        }
    }
    // Also discover task-scoped mockups: projects/<proj>/tasks/<task>/mockups/<slug>
    if let Ok(projs) = fs::read_dir(vault.join("projects")) {
        for p_ent in projs.flatten() {
            let p_path = p_ent.path();
            if !p_path.is_dir() {
                continue;
            }
            let proj_id = p_ent.file_name().to_string_lossy().to_string();
            if let Ok(pmocks) = fs::read_dir(p_path.join("mockups")) {
                for m_ent in pmocks.flatten() {
                    let mp = m_ent.path();
                    if mp.is_dir() && mp.join("project.json").exists() {
                        let slug = m_ent.file_name().to_string_lossy().to_string();
                        let id = format!("proj__{proj_id}__{slug}");
                        if seen.insert(id.clone()) {
                            out.push((id, mp));
                        }
                    }
                }
            }
            let Ok(tasks) = fs::read_dir(p_path.join("tasks")) else { continue };
            for t_ent in tasks.flatten() {
                let t_path = t_ent.path();
                if !t_path.is_dir() {
                    continue;
                }
                let task_id = t_ent.file_name().to_string_lossy().to_string();
                let Ok(mocks) = fs::read_dir(t_path.join("mockups")) else { continue };
                for m_ent in mocks.flatten() {
                    let mp = m_ent.path();
                    if mp.is_dir() && mp.join("project.json").exists() {
                        let slug = m_ent.file_name().to_string_lossy().to_string();
                        let id = format!("{proj_id}__{task_id}__{slug}");
                        if seen.insert(id.clone()) {
                            out.push((id, mp));
                        }
                    }
                }
            }
        }
    }
    out
}

fn now_iso() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}")
}

fn read_comments(dir: &Path) -> Vec<Value> {
    fs::read_to_string(dir.join("comments.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .unwrap_or_default()
}

fn write_comments(dir: &Path, list: &[Value]) {
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = fs::write(dir.join("comments.json"), format!("{s}\n"));
    }
}

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn send_resp(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
}

fn send_bytes_ranged(stream: &mut TcpStream, content_type: &str, data: &[u8], range_header: Option<&str>) {
    let total = data.len();
    if let Some(rh) = range_header {
        if let Some(spec) = rh.trim().strip_prefix("bytes=") {
            let first_range = spec.split(',').next().unwrap_or("").trim();
            if let Some((start_s, end_s)) = first_range.split_once('-') {
                let start: usize = if start_s.is_empty() {
                    let suffix: usize = end_s.parse().unwrap_or(0);
                    total.saturating_sub(suffix)
                } else {
                    start_s.parse().unwrap_or(0)
                };
                let end: usize = if end_s.is_empty() {
                    total.saturating_sub(1)
                } else {
                    end_s.parse().unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))
                };
                if total > 0 && start <= end && start < total {
                    let slice = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(slice);
                    return;
                }
            }
        }
    }
    send_resp(stream, "200 OK", content_type, data);
}

fn send_json(stream: &mut TcpStream, status: &str, val: &Value) {
    let bytes = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    send_resp(stream, status, "application/json; charset=utf-8", &bytes);
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn handle_conn(mut stream: TcpStream, vault_arc: Arc<Mutex<PathBuf>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap_or_else(|_| return_dummy(&stream)));
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() || req_line.is_empty() {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let raw_target = parts[1];
    let path_only = raw_target.split('?').next().unwrap_or("/");
    let pathname = percent_decode(path_only);

    let mut content_length: usize = 0;
    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            } else if k.trim().eq_ignore_ascii_case("range") {
                range_header = Some(v.trim().to_string());
            }
        }
    }

    let mut body_buf = vec![0u8; content_length.min(2_000_000)];
    if content_length > 0 {
        let _ = reader.read_exact(&mut body_buf);
    }
    let body_str = String::from_utf8_lossy(&body_buf).to_string();

    let vault = vault_arc.lock().map(|g| g.clone()).unwrap_or_default();

    // 1. Main canvas UI
    if method == "GET" && (pathname == "/" || pathname == "/index.html") {
        send_resp(&mut stream, "200 OK", "text/html; charset=utf-8", MOCKUPS_HTML.as_bytes());
        return;
    }

    // 1b. GET /api/health
    if method == "GET" && pathname == "/api/health" {
        send_json(&mut stream, "200 OK", &json!({
            "ok": true,
            "vault": vault.to_string_lossy(),
        }));
        return;
    }

    // 1c. POST /api/open — silently open artifact / mockup / task / doc inside agent-home Core
    if method == "POST" && pathname == "/api/open" {
        let parsed = serde_json::from_str::<Value>(&body_str).unwrap_or_else(|_| json!({}));
        match resolve_open_target(&vault, &parsed) {
            Ok(target) => {
                let focus = parsed.get("focus").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(lock) = APP_HANDLE.get() {
                    if let Ok(guard) = lock.lock() {
                        if let Some(handle) = guard.as_ref() {
                            let _ = handle.emit("core-open-target", &target);
                            if focus {
                                if let Some(win) = handle.get_webview_window("main") {
                                    let _ = win.unminimize();
                                    let _ = win.show();
                                    let _ = win.set_focus();
                                }
                            }
                        }
                    }
                }
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "target": target }));
            }
            Err(err) => {
                send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": err }));
            }
        }
        return;
    }

    // 2. GET /api/projects
    if method == "GET" && pathname == "/api/projects" {
        let mut arr = Vec::new();
        for (id, dir) in all_mockup_dirs(&vault) {
            if let Ok(raw) = fs::read_to_string(dir.join("project.json")) {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    let comments = read_comments(&dir);
                    let open_count = comments
                        .iter()
                        .filter(|c| c.get("status").and_then(|v| v.as_str()) != Some("resolved"))
                        .count();
                    let pages_count = val.get("pages").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                    arr.push(json!({
                        "id": id,
                        "name": val.get("name").and_then(|v| v.as_str()).unwrap_or(&id),
                        "description": val.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                        "pagesCount": pages_count,
                        "openComments": open_count,
                    }));
                }
            }
        }
        send_json(&mut stream, "200 OK", &Value::Array(arr));
        return;
    }

    // 3. /api/projects/:id...
    if let Some(rest) = pathname.strip_prefix("/api/projects/") {
        let segs: Vec<&str> = rest.split('/').collect();
        let proj_id = segs[0];
        let Some(dir) = find_mockup_dir(&vault, proj_id) else {
            send_json(&mut stream, "404 Not Found", &json!({"error": "Project not found"}));
            return;
        };

        // GET /api/projects/:id
        if segs.len() == 1 && method == "GET" {
            if let Ok(raw) = fs::read_to_string(dir.join("project.json")) {
                if let Ok(mut val) = serde_json::from_str::<Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("id".to_string(), json!(proj_id));
                    }
                    send_json(&mut stream, "200 OK", &val);
                    return;
                }
            }
        }

        // PATCH /api/projects/:id/pages/:pageId (rename canvas page)
        if segs.len() == 3 && segs[1] == "pages" && method == "PATCH" {
            let page_id = segs[2];
            if let Ok(b) = serde_json::from_str::<Value>(&body_str) {
                let new_name = b.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                if !new_name.is_empty() {
                    let manifest_path = dir.join("project.json");
                    if let Ok(raw) = fs::read_to_string(&manifest_path) {
                        if let Ok(mut val) = serde_json::from_str::<Value>(&raw) {
                            let mut found = false;
                            if let Some(pages) = val.get_mut("pages").and_then(|v| v.as_array_mut()) {
                                for p in pages.iter_mut() {
                                    if p.get("id").and_then(|v| v.as_str()) == Some(page_id) {
                                        if let Some(pobj) = p.as_object_mut() {
                                            pobj.insert("name".to_string(), json!(new_name));
                                            found = true;
                                        }
                                    }
                                }
                            }
                            if found {
                                if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                                    let _ = fs::write(&manifest_path, format!("{pretty}\n"));
                                }
                                if let Some(obj) = val.as_object_mut() {
                                    obj.insert("id".to_string(), json!(proj_id));
                                }
                                send_json(&mut stream, "200 OK", &val);
                                return;
                            }
                        }
                    }
                }
            }
            send_json(&mut stream, "400 Bad Request", &json!({"error": "Invalid page rename"}));
            return;
        }

        // /api/projects/:id/comments
        if segs.len() == 2 && segs[1] == "comments" {
            if method == "GET" {
                send_json(&mut stream, "200 OK", &Value::Array(read_comments(&dir)));
                return;
            }
            if method == "POST" {
                if let Ok(b) = serde_json::from_str::<Value>(&body_str) {
                    let text = b.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if text.is_empty() {
                        send_json(&mut stream, "400 Bad Request", &json!({"error": "Empty text"}));
                        return;
                    }
                    let mut list = read_comments(&dir);
                    let ts = now_iso();
                    let item = json!({
                        "id": format!("c_{ts}"),
                        "pageId": b.get("pageId").and_then(|v| v.as_str()).unwrap_or(""),
                        "frameId": b.get("frameId").cloned().unwrap_or(Value::Null),
                        "frameTitle": b.get("frameTitle").and_then(|v| v.as_str()).unwrap_or("Холст"),
                        "x": b.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as i64,
                        "y": b.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as i64,
                        "text": text,
                        "status": "open",
                        "author": b.get("author").and_then(|v| v.as_str()).unwrap_or("Ты"),
                        "replies": [],
                        "createdAt": ts,
                    });
                    list.push(item.clone());
                    write_comments(&dir, &list);
                    send_json(&mut stream, "201 Created", &item);
                    return;
                }
            }
            if method == "DELETE" {
                write_comments(&dir, &[]);
                send_json(&mut stream, "200 OK", &json!({"ok": true}));
                return;
            }
        }

        // /api/projects/:id/comments/:cid
        if segs.len() == 3 && segs[1] == "comments" {
            let cid = segs[2];
            let mut list = read_comments(&dir);
            if method == "DELETE" {
                list.retain(|c| c.get("id").and_then(|v| v.as_str()) != Some(cid));
                write_comments(&dir, &list);
                send_json(&mut stream, "200 OK", &json!({"ok": true}));
                return;
            }
            if method == "PATCH" {
                if let Some(c) = list.iter_mut().find(|c| c.get("id").and_then(|v| v.as_str()) == Some(cid)) {
                    if let Ok(b) = serde_json::from_str::<Value>(&body_str) {
                        if let Some(obj) = c.as_object_mut() {
                            if let Some(t) = b.get("text").and_then(|v| v.as_str()) {
                                if !t.trim().is_empty() {
                                    obj.insert("text".to_string(), json!(t.trim()));
                                }
                            }
                            if let Some(st) = b.get("status").and_then(|v| v.as_str()) {
                                obj.insert("status".to_string(), json!(st));
                            }
                            obj.insert("updatedAt".to_string(), json!(now_iso()));
                        }
                        let updated = c.clone();
                        write_comments(&dir, &list);
                        send_json(&mut stream, "200 OK", &updated);
                        return;
                    }
                }
            }
        }

        // /api/projects/:id/comments/:cid/replies
        if segs.len() == 4 && segs[1] == "comments" && segs[3] == "replies" && method == "POST" {
            let cid = segs[2];
            let mut list = read_comments(&dir);
            if let Some(c) = list.iter_mut().find(|c| c.get("id").and_then(|v| v.as_str()) == Some(cid)) {
                if let Ok(b) = serde_json::from_str::<Value>(&body_str) {
                    let text = b.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let author = b.get("author").and_then(|v| v.as_str()).unwrap_or("Ты");
                    if !text.is_empty() {
                        if let Some(obj) = c.as_object_mut() {
                            let replies = obj
                                .entry("replies".to_string())
                                .or_insert_with(|| json!([]));
                            if let Some(arr) = replies.as_array_mut() {
                                arr.push(json!({
                                    "id": format!("r_{}", now_iso()),
                                    "author": author,
                                    "text": text,
                                    "createdAt": now_iso(),
                                }));
                            }
                            if author != "Агент" && obj.get("status").and_then(|v| v.as_str()) == Some("resolved") {
                                obj.insert("status".to_string(), json!("open"));
                            }
                            obj.insert("updatedAt".to_string(), json!(now_iso()));
                        }
                        let updated = c.clone();
                        write_comments(&dir, &list);
                        send_json(&mut stream, "201 Created", &updated);
                        return;
                    }
                }
            }
        }

        // /api/projects/:id/comments/:cid/replies/:rid
        if segs.len() == 5 && segs[1] == "comments" && segs[3] == "replies" {
            let cid = segs[2];
            let rid = segs[4];
            let mut list = read_comments(&dir);
            if let Some(c) = list.iter_mut().find(|c| c.get("id").and_then(|v| v.as_str()) == Some(cid)) {
                if let Some(arr) = c.get_mut("replies").and_then(|v| v.as_array_mut()) {
                    if method == "DELETE" {
                        arr.retain(|r| r.get("id").and_then(|v| v.as_str()) != Some(rid));
                        let updated = c.clone();
                        write_comments(&dir, &list);
                        send_json(&mut stream, "200 OK", &updated);
                        return;
                    }
                    if method == "PATCH" {
                        if let Ok(b) = serde_json::from_str::<Value>(&body_str) {
                            if let Some(t) = b.get("text").and_then(|v| v.as_str()) {
                                if let Some(r) = arr.iter_mut().find(|r| r.get("id").and_then(|v| v.as_str()) == Some(rid)) {
                                    if let Some(robj) = r.as_object_mut() {
                                        robj.insert("text".to_string(), json!(t.trim()));
                                    }
                                }
                                let updated = c.clone();
                                write_comments(&dir, &list);
                                send_json(&mut stream, "200 OK", &updated);
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. GET /app-asset/:name (embedded ambient loop videos with HTTP 206 Range support for WKWebView)
    if method == "GET" {
        if pathname == "/app-asset/bg-work-loop.mp4" {
            send_bytes_ranged(&mut stream, "video/mp4", BG_WORK_LOOP, range_header.as_deref());
            return;
        }
        if pathname == "/app-asset/bg-day-loop.mp4" {
            send_bytes_ranged(&mut stream, "video/mp4", BG_DAY_LOOP, range_header.as_deref());
            return;
        }

        // 5. GET /frames/:project/:rel...
        if let Some(rest) = pathname.strip_prefix("/frames/") {
            if let Some((proj_id, rel)) = rest.split_once('/') {
                if !rel.contains("..") {
                    if let Some(dir) = find_mockup_dir(&vault, proj_id) {
                        let file = dir.join("frames").join(rel);
                        if let Ok(bytes) = fs::read(&file) {
                            send_bytes_ranged(&mut stream, mime_for(&file), &bytes, range_header.as_deref());
                            return;
                        }
                    }
                }
            }
        }

        // 6. GET /artifacts/:rel... (serves HTML artifacts + relative assets/images)
        if let Some(rel) = pathname.strip_prefix("/artifacts/") {
            if !rel.contains("..") {
                let file = vault.join("artifacts").join(rel);
                if file.is_file() {
                    if let Ok(bytes) = fs::read(&file) {
                        send_bytes_ranged(&mut stream, mime_for(&file), &bytes, range_header.as_deref());
                        return;
                    }
                }
            }
        }

        // 7. GET /vault-file/:rel... (serves task artifacts, resources, covers, videos inside vault)
        if let Some(rel) = pathname.strip_prefix("/vault-file/") {
            if !rel.contains("..") {
                let file = vault.join(rel);
                if file.is_file() {
                    if let Ok(bytes) = fs::read(&file) {
                        send_bytes_ranged(&mut stream, mime_for(&file), &bytes, range_header.as_deref());
                        return;
                    }
                }
            }
        }
    }

    send_resp(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not found");
}

fn return_dummy(s: &TcpStream) -> TcpStream {
    s.try_clone().expect("tcp clone")
}
