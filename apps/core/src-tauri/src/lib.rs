mod mockups_server;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{symlink, PermissionsExt};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\"))
    }
    #[cfg(not(windows))]
    {
        std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/"))
    }
}

fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home_dir().join("Library/Application Support/app.agents-home.desktop")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| home_dir().join("AppData").join("Roaming"))
            .join("app.agents-home.desktop")
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        home_dir().join(".config/app.agents-home.desktop")
    }
}

fn app_config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

fn clean_canon(p: &Path) -> PathBuf {
    let c = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    c
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AppConfig {
    vault_path: Option<String>,
}

fn load_app_config() -> AppConfig {
    fs::read_to_string(app_config_path())
        .ok()
        .and_then(|s| serde_json::from_str::<AppConfig>(&s).ok())
        .unwrap_or_default()
}

fn save_app_config(cfg: &AppConfig) -> Result<(), String> {
    let p = app_config_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())? + "\n";
    fs::write(&p, json).map_err(|e| e.to_string())
}

fn active_vault_dir() -> Result<PathBuf, String> {
    let cfg = load_app_config();
    if let Some(vp) = cfg.vault_path {
        let p = PathBuf::from(&vp);
        if p.exists() {
            return Ok(p);
        }
    }
    Err("Хранилище (Vault) не выбрано".to_string())
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        home_dir().join(rest)
    } else if trimmed == "~" {
        home_dir()
    } else {
        PathBuf::from(trimmed)
    }
}

fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn extract_md_title(content: &str, fallback: &str) -> String {
    let mut in_fm = false;
    for (idx, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if idx == 0 && line == "---" {
            in_fm = true;
            continue;
        }
        if in_fm {
            if line == "---" {
                in_fm = false;
                continue;
            }
            if let Some(rest) = line.strip_prefix("title:").or_else(|| line.strip_prefix("name:")) {
                let v = rest.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    return v.to_string();
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ") {
            let v = rest.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    fallback.trim_end_matches(".md").to_string()
}

fn strip_md_inline(input: &str) -> String {
    let mut s = input
        .trim_start_matches("- [ ] ")
        .trim_start_matches("- [x] ")
        .trim_start_matches("- [X] ")
        .trim_start_matches("- ")
        .trim_start_matches("* ")
        .trim_start_matches("> ")
        .to_string();

    // Replace markdown links [label](url) -> label
    while let Some(open_b) = s.find('[') {
        if let Some(close_b_rel) = s[open_b + 1..].find("](") {
            let close_b = open_b + 1 + close_b_rel;
            if let Some(close_p_rel) = s[close_b + 2..].find(')') {
                let close_p = close_b + 2 + close_p_rel;
                let label = s[open_b + 1..close_b].to_string();
                s.replace_range(open_b..=close_p, &label);
                continue;
            }
        }
        break;
    }

    s.replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "")
        .trim()
        .to_string()
}

fn extract_md_snippet(content: &str) -> String {
    let mut in_fm = false;
    for (idx, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if idx == 0 && line == "---" {
            in_fm = true;
            continue;
        }
        if in_fm {
            if line == "---" {
                in_fm = false;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("```") || line == "---" {
            continue;
        }
        let cleaned = strip_md_inline(line);
        if !cleaned.is_empty() {
            return cleaned.chars().take(90).collect();
        }
    }
    String::new()
}

fn extract_html_title(content: &str, fallback: &str) -> String {
    let lower = content.to_lowercase();
    if let Some(start) = lower.find("<title>") {
        if let Some(end) = lower[start + 7..].find("</title>") {
            let raw = content[start + 7..start + 7 + end].trim();
            if !raw.is_empty() {
                return raw.to_string();
            }
        }
    }
    fallback.to_string()
}

fn slugify(raw: &str) -> String {
    let s: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("item-{}", modified_ms(&home_dir()))
    } else {
        trimmed
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub vault_path: Option<String>,
    pub default_vault_path: String,
    pub detected_vault_path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DocEntry {
    pub id: String,
    pub title: String,
    pub filename: String,
    pub path: String,
    pub rel_path: String,
    pub snippet: String,
    pub category: String,
    pub kind: String,
    pub modified_ms: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct McpEntry {
    pub name: String,
    pub transport: String,
    pub command: String,
    pub raw_json: String,
    pub token_hint: String,
    pub token_exists: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HarnessStatus {
    pub name: String,
    pub rules_status: String,
    pub rules_ok: bool,
    pub skills_status: String,
    pub skills_ok: bool,
    pub mcp_status: String,
    pub mcp_ok: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub repo_url: String,
    pub local_path: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TaskResource {
    pub name: String,
    pub path: String,
    pub rel_path: String,
    pub ext: String,
    pub size_bytes: u64,
    pub is_image: bool,
    pub modified_ms: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TaskEntry {
    pub id: String,
    pub title: String,
    pub archived: bool,
    pub dir_path: String,
    pub rel_dir: String,
    pub context_doc: DocEntry,
    pub resources: Vec<TaskResource>,
    pub artifacts: Vec<ArtifactEntry>,
    pub mockups: Vec<MockupEntry>,
    pub modified_ms: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub repo_url: String,
    pub local_path: String,
    pub cover: String,
    pub description: String,
    pub repo_linked: bool,
    pub skill_conflicts: Vec<String>,
    pub tasks: Vec<TaskEntry>,
    pub memory: Vec<DocEntry>,
    pub skills: Vec<DocEntry>,
    pub artifacts: Vec<ArtifactEntry>,
    pub mockups: Vec<MockupEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactEntry {
    pub id: String,
    pub title: String,
    pub project: String,
    pub path: String,
    pub rel_path: String,
    pub is_html: bool,
    pub modified_ms: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MockupEntry {
    pub id: String,
    pub name: String,
    pub project: String,
    pub pages_count: usize,
    pub frames_count: usize,
    pub open_comments: usize,
    pub dir_path: String,
    pub modified_ms: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreOverview {
    pub agent_home: String,
    pub vault_name: String,
    pub memory: Vec<DocEntry>,
    pub skills: Vec<DocEntry>,
    pub mcp: Vec<McpEntry>,
    pub agents_md: Option<DocEntry>,
    pub harnesses: Vec<HarnessStatus>,
    pub projects: Vec<ProjectSummary>,
    pub artifacts: Vec<ArtifactEntry>,
    pub mockups: Vec<MockupEntry>,
    pub personal: Vec<DocEntry>,
}

fn init_vault_structure(vault: &Path) -> Result<(), String> {
    for sub in ["memory", "skills", "mcp", "projects", "artifacts", "mockups", "scripts"] {
        fs::create_dir_all(vault.join(sub)).map_err(|e| e.to_string())?;
    }
    let open_script = vault.join("scripts/open-in-core.sh");
    if !open_script.exists() {
        let script_src = r#"#!/usr/bin/env bash
set -euo pipefail

FOCUS="false"
TARGET=""

for arg in "$@"; do
  case "$arg" in
    --focus) FOCUS="true" ;;
    *) TARGET="$arg" ;;
  esac
done

if [[ -z "$TARGET" ]]; then
  echo "Usage: open-in-core.sh [--focus] <path-to-artifact-or-mockup-or-task>" >&2
  exit 1
fi

python3 - "$TARGET" "$FOCUS" <<'PY'
import json, os, subprocess, sys, time, urllib.request, urllib.error

raw_target = sys.argv[1]
focus = sys.argv[2] == "true"
abs_path = os.path.realpath(os.path.expanduser(raw_target))

runtime_file = os.path.expanduser("~/Library/Application Support/app.agents-home.desktop/runtime.json")
app_candidates = [
    "/Applications/Agents Home.app",
    os.path.expanduser("~/Applications/Agents Home.app"),
]

def read_port():
    try:
        with open(runtime_file, "r", encoding="utf-8") as f:
            return int(json.load(f).get("port", 4322))
    except Exception:
        return 4322

def is_alive(port):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/health", timeout=0.6) as r:
            return r.status == 200
    except Exception:
        return False

port = read_port()
if not is_alive(port):
    app_path = next((p for p in app_candidates if os.path.isdir(p)), None)
    if not app_path:
        print("Agents Home.app не найден в /Applications/", file=sys.stderr)
        sys.exit(1)
    cmd = ["open", app_path] if focus else ["open", "-g", app_path]
    subprocess.run(cmd, check=False)
    for _ in range(30):
        time.sleep(0.2)
        port = read_port()
        if is_alive(port):
            time.sleep(0.9)
            break

payload = json.dumps({"path": abs_path, "focus": focus}).encode("utf-8")
req = urllib.request.Request(
    f"http://127.0.0.1:{port}/api/open",
    data=payload,
    headers={"Content-Type": "application/json"},
    method="POST",
)
try:
    with urllib.request.urlopen(req, timeout=3) as resp:
        data = json.loads(resp.read().decode("utf-8"))
        if data.get("ok"):
            print(f"Opened in Agents Home (port {port}): {data.get('target')}")
        else:
            print(f"Error: {data}", file=sys.stderr)
            sys.exit(1)
except urllib.error.HTTPError as e:
    print(f"HTTP {e.code}: {e.read().decode('utf-8', 'ignore')}", file=sys.stderr)
    sys.exit(1)
PY
"#;
        if fs::write(&open_script, script_src).is_ok() {
            #[cfg(unix)]
            let _ = fs::set_permissions(&open_script, fs::Permissions::from_mode(0o755));
        }
    }
    let open_ps1 = vault.join("scripts/open-in-core.ps1");
    if !open_ps1.exists() {
        let ps1_src = r#"param(
  [Parameter(Mandatory=$true, Position=0)][string]$Target,
  [switch]$Focus
)
$ErrorActionPreference = "Stop"
$absPath = (Resolve-Path $Target).Path
$runtimeFile = Join-Path $env:APPDATA "app.agents-home.desktop\runtime.json"
$port = 4322
if (Test-Path $runtimeFile) {
  try { $port = (Get-Content $runtimeFile -Raw | ConvertFrom-Json).port } catch {}
}
$body = @{ path = $absPath; focus = [bool]$Focus } | ConvertTo-Json -Compress
$resp = Invoke-RestMethod -Uri "http://127.0.0.1:$port/api/open" -Method Post -ContentType "application/json" -Body $body -TimeoutSec 3
if (-not $resp.ok) {
  Write-Error ($resp | ConvertTo-Json -Compress)
  exit 1
}
Write-Output "Opened in Agents Home (port $port): $($resp.target)"
"#;
        let _ = fs::write(&open_ps1, ps1_src);
    }
    let agents_md = vault.join("AGENTS.md");
    if !agents_md.exists() {
        let vp = vault.to_string_lossy();
        #[cfg(windows)]
        let open_cmd = format!("powershell -ExecutionPolicy Bypass -File \"{vp}\\scripts\\open-in-core.ps1\" \"<путь-к-файлу-или-папке>\"");
        #[cfg(not(windows))]
        let open_cmd = format!("{vp}/scripts/open-in-core.sh \"<путь-к-файлу-или-папке>\"");
        let starter = format!(
            "# Артефакты\n\n\
- Все пользовательские артефакты (прототипы, отчёты, разборы багов, интерактивные виджеты, визуализации) сохраняй в `{vp}/artifacts/<проект>/`, где `<проект>` — имя папки текущего рабочего проекта. Если сессия открыта вне проекта — клади в `{vp}/artifacts/general/`.\n\
- **Формат — ВСЕГДА автономный HTML** (никогда `.md` и никогда `README.md` вместо HTML): один файл `YYYY-MM-DD_<короткий-slug>.html`, либо, если артефакт состоит из нескольких файлов (со скринами, ассетами или данными), папка `YYYY-MM-DD_<короткий-slug>/` с `index.html` внутри. Обязательно задавай понятный `<title>` в `<head>`.\n\
- Если в текущем агенте нужен встроенный рендер в чате/боковой панели (как в Antigravity), служебную копию клади в папку сессии агента, но канонический HTML-файл всё равно сохраняй в `{vp}/artifacts/` и давай ссылку на него.\n\
- **Автооткрытие в `Agents Home`:** после создания или обновления артефакта сразу тихо открой его в приложении командой `{open_cmd}` (окно не перехватывает фокус).\n\
- Существующие артефакты без явной просьбы не удаляй.\n\n\
# Макеты (встроенный движок Agents Home)\n\n\
- Когда пользователь пишет про **«макет» / «макеты» / «нарисуй макет» / «обнови макет» / «комы»** (и не упоминает явно Figma/Фигму) — речь **ВСЕГДА о локальных HTML-макетах из Agents Home Vault**, которые открываются во встроенном холсте `Agents Home`.\n\
- **Где лежат макеты:**\n\
  - В рамках проектной задачи (`T-01` и т.п.): `.agent-tasks/<ID>/mockups/<slug>/` (или `{vp}/projects/<проект>/tasks/<ID>/mockups/<slug>/`).\n\
  - Общие/проектные макеты: `{vp}/mockups/<slug>/`.\n\
- **Формат папки макета:**\n\
  - `project.json` — манифест холстов и фреймов (`name`, `project`, `pages[].frames[]` с `id`, `title`, `file`, `x`, `y`, `width`, `height`).\n\
  - `frames/*.html` — отдельные автономные HTML-экраны.\n\
  - `comments.json` — массив комментариев пользователя на холсте (`status: \"open\" | \"resolved\"`, `text`, `replies`, `frameId`, `x`, `y`).\n\
- **Работа с комментариями («комы»):** если пользователь пишет «комы» / «комменты в макете», прочитай `comments.json` нужного макета, отработай все `status: \"open\"`, внеси правки в `frames/*.html`, допиши ответ от `\"author\": \"Агент\"` в `replies` и переведи `status` в `\"resolved\"`.\n\
- **Автооткрытие макета в `Agents Home`:** после создания нового макета или внесения правок по комментариям сразу тихо открой/обнови его в приложении командой `{open_cmd}`.\n\n\
# Память, скиллы и личный контекст (Agents Home Vault)\n\n\
Каноническое хранилище (Vault) — `{vp}`:\n\
- **Глобальная память** (общие факты, инфраструктура, привычки разработки): `{vp}/memory/*.md`.\n\
- **Глобальные скиллы** (нужны во всех проектах): `{vp}/skills/<name>/SKILL.md`.\n\
- **Проектная память**: когда работаешь в проекте, в первую очередь проверяй `.agent-memory/` в корне репо (это симлинк в Vault) или `{vp}/projects/<проект>/memory/`. Новые важные знания по проекту сохраняй туда же в `.md`.\n\
- **Проектные задачи**: рабочий контекст, ресурсы и артефакты конкретной задачи/сессии (в т.ч. для переключения между харнесами) храни в `.agent-tasks/<ID>/` (или `{vp}/projects/<проект>/tasks/<ID>/`, главный файл — `context.md`).\n\
  - Если сессия работает с задачей по её ID (например `T-01`), **прочитай `.agent-tasks/<ID>/context.md` в начале** и **поддерживай его актуальным по ходу работы**: фиксируй новые вводные, принятые решения, ветку/worktree/MR, завершённые шаги, блокеры и что делать дальше (чтобы в любой момент можно было переключить харнес и продолжить с того же места).\n\
  - Обновляй `context.md` после значимых этапов (не на каждый мелкий шаг) и **не затирай** исходные требования и ссылки пользователя — актуализируй статус/прогресс. Артефакты, макеты и ресурсы этой задачи клади в `.agent-tasks/<ID>/artifacts/`, `mockups/` и `resources/`.\n\
- **Проектные скиллы** (нужны только в одном проекте): создавай в `{vp}/projects/<проект>/skills/<name>/SKILL.md` (не в глобальной `skills/`).\n\
- **Личный контекст** (здоровье, анализы, еда, покупки, предпочтения, ограничения): проверяй и обновляй в `{vp}/personal/` (`health/`, `preferences/`, `constraints/`, `profile/`).\n\
- Если пользователь просит запомнить что-то или создать скилл, **всегда пиши в Vault по этим путям**, а не во внутреннюю закрытую память конкретного харнеса (`~/.claude/...`, `~/.gemini/...`).\n"
        );
        let _ = fs::write(&agents_md, starter);
    }
    let servers_json = vault.join("mcp/servers.json");
    if !servers_json.exists() {
        let _ = fs::write(&servers_json, "{\n  \"mcpServers\": {}\n}\n");
    }
    let personal = vault.join("personal");
    let subdirs = [
        ("health", "# Здоровье и анализы\n\nСкладывай сюда PDF анализов и краткие выжимки в `.md`.\n"),
        ("preferences", "# Предпочтения\n\nВкусы, привычки и стиль общения.\n"),
        ("constraints", "# Ограничения и особенности\n\nАллергии, непереносимости и важные ограничения.\n"),
        ("profile", "# Бытовой профиль\n\nБазовые факты о себе для бытовых задач.\n"),
    ];
    for (sub, starter) in subdirs {
        let dir = personal.join(sub);
        if !dir.exists() {
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(dir.join("README.md"), starter);
        }
    }
    Ok(())
}

fn scan_md_dir(dir: &Path, base: &Path, category: &str, kind: &str) -> Vec<DocEntry> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with('.') {
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if ext == "md" || ext == "txt" || ext == "pdf" {
                let content = if ext != "pdf" {
                    fs::read_to_string(&p).unwrap_or_default()
                } else {
                    String::new()
                };
                let title = if ext == "pdf" {
                    fname.trim_end_matches(".pdf").to_string()
                } else {
                    extract_md_title(&content, &fname)
                };
                let snippet = if ext == "pdf" {
                    "PDF-файл".to_string()
                } else {
                    extract_md_snippet(&content)
                };
                let rel = p
                    .strip_prefix(base)
                    .map(|r| r.to_string_lossy().to_string())
                    .unwrap_or_else(|_| fname.clone());
                out.push(DocEntry {
                    id: rel.clone(),
                    title,
                    filename: fname,
                    path: p.to_string_lossy().to_string(),
                    rel_path: rel,
                    snippet,
                    category: category.to_string(),
                    kind: if ext == "pdf" { "pdf".to_string() } else { kind.to_string() },
                    modified_ms: modified_ms(&p),
                });
            }
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

fn scan_skills_dir(dir: &Path, base: &Path) -> Vec<DocEntry> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let skill_md = p.join("SKILL.md");
        if !skill_md.exists() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().to_string();
        let content = fs::read_to_string(&skill_md).unwrap_or_default();
        let title = extract_md_title(&content, &folder);
        let snippet = extract_md_snippet(&content);
        let rel = skill_md
            .strip_prefix(base)
            .map(|r| r.to_string_lossy().to_string())
            .unwrap_or_else(|_| format!("skills/{folder}/SKILL.md"));
        out.push(DocEntry {
            id: folder.clone(),
            title,
            filename: "SKILL.md".to_string(),
            path: skill_md.to_string_lossy().to_string(),
            rel_path: rel,
            snippet,
            category: "skills".to_string(),
            kind: "skill".to_string(),
            modified_ms: modified_ms(&skill_md),
        });
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

fn scan_mcp(vault: &Path) -> Vec<McpEntry> {
    let mut out = Vec::new();
    let servers_path = vault.join("mcp/servers.json");
    let Ok(raw) = fs::read_to_string(&servers_path) else { return out };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return out };

    let map = val
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .or_else(|| val.as_object());

    let Some(obj) = map else { return out };
    let cfg_dir = home_dir().join(".config");

    for (name, cfg) in obj {
        let cmd = cfg
            .get("command")
            .and_then(|v| v.as_str())
            .or_else(|| cfg.get("url").and_then(|v| v.as_str()))
            .or_else(|| cfg.get("serverUrl").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let transport = if cmd.starts_with("http") { "http" } else { "stdio" }.to_string();
        let token_dir = cfg_dir.join(format!("{name}-mcp"));
        let (token_hint, token_exists) = if token_dir.exists() {
            (format!("~/.config/{name}-mcp/"), Some(true))
        } else {
            ("—".to_string(), None)
        };
        let pretty = serde_json::to_string_pretty(cfg).unwrap_or_default();
        out.push(McpEntry {
            name: name.clone(),
            transport,
            command: cmd,
            raw_json: pretty,
            token_hint,
            token_exists,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn check_link_to(link_path: &Path, expected_target: &Path) -> (String, bool) {
    if !link_path.exists() && fs::symlink_metadata(link_path).is_err() {
        return ("не найден".to_string(), false);
    }
    match fs::read_link(link_path) {
        Ok(target) => {
            let canon_t = fs::canonicalize(&target).unwrap_or(target.clone());
            let canon_e = fs::canonicalize(expected_target).unwrap_or(expected_target.to_path_buf());
            if canon_t == canon_e {
                ("симлинк OK".to_string(), true)
            } else {
                (format!("→ {}", target.to_string_lossy()), false)
            }
        }
        Err(_) => ("обычный файл".to_string(), false),
    }
}

fn ensure_symlink(link_path: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = link_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if let Ok(meta) = fs::symlink_metadata(link_path) {
        if meta.file_type().is_symlink() || fs::read_link(link_path).is_ok() {
            if link_path.is_dir() {
                fs::remove_dir(link_path).or_else(|_| fs::remove_file(link_path)).map_err(|e| e.to_string())?;
            } else {
                fs::remove_file(link_path).map_err(|e| e.to_string())?;
            }
        } else {
            let bak = PathBuf::from(format!("{}.bak", link_path.to_string_lossy()));
            if !bak.exists() {
                fs::rename(link_path, &bak).map_err(|e| e.to_string())?;
            } else {
                return Err(format!("Путь {} уже существует и не является симлинком", link_path.display()));
            }
        }
    }
    #[cfg(unix)]
    {
        symlink(target, link_path).map_err(|e| e.to_string())
    }
    #[cfg(windows)]
    {
        if target.is_dir() {
            if std::os::windows::fs::symlink_dir(target, link_path).is_ok() {
                return Ok(());
            }
            let out = Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link_path)
                .arg(target)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        } else {
            std::os::windows::fs::symlink_file(target, link_path)
                .or_else(|_| fs::hard_link(target, link_path))
                .map_err(|e| e.to_string())
        }
    }
}

fn check_harnesses_internal(vault: &Path) -> Vec<HarnessStatus> {
    let h = home_dir();
    let v_rules = vault.join("AGENTS.md");
    let v_skills = vault.join("skills");
    let mut res = Vec::new();

    // Antigravity
    let (ag_s, ag_s_ok) = check_link_to(&h.join(".gemini/config/skills"), &v_skills);
    let ag_r_ok = h.join(".gemini/GEMINI.md").exists() || h.join(".gemini/antigravity").exists();
    res.push(HarnessStatus {
        name: "Antigravity".to_string(),
        rules_status: if ag_r_ok { "настроен".to_string() } else { "не найден".to_string() },
        rules_ok: ag_r_ok,
        skills_status: ag_s,
        skills_ok: ag_s_ok,
        mcp_status: if h.join(".gemini/antigravity/mcp_config.json").exists() {
            "mcp_config.json".to_string()
        } else {
            "не найден".to_string()
        },
        mcp_ok: h.join(".gemini/antigravity/mcp_config.json").exists(),
    });

    // Claude Code
    let (cl_r, cl_r_ok) = check_link_to(&h.join(".claude/CLAUDE.md"), &v_rules);
    let (cl_s, cl_s_ok) = check_link_to(&h.join(".claude/skills"), &v_skills);
    let cl_mcp = h.join(".claude.json").exists();
    res.push(HarnessStatus {
        name: "Claude Code".to_string(),
        rules_status: cl_r,
        rules_ok: cl_r_ok,
        skills_status: cl_s,
        skills_ok: cl_s_ok,
        mcp_status: if cl_mcp { "~/.claude.json".to_string() } else { "не найден".to_string() },
        mcp_ok: cl_mcp,
    });

    // Codex
    let (cx_r, cx_r_ok) = check_link_to(&h.join(".codex/AGENTS.md"), &v_rules);
    let (cx_s, cx_s_ok) = check_link_to(&h.join(".agents/skills"), &v_skills);
    let cx_mcp = h.join(".codex/config.toml").exists();
    res.push(HarnessStatus {
        name: "Codex".to_string(),
        rules_status: cx_r,
        rules_ok: cx_r_ok,
        skills_status: cx_s,
        skills_ok: cx_s_ok,
        mcp_status: if cx_mcp { "~/.codex/config.toml".to_string() } else { "не найден".to_string() },
        mcp_ok: cx_mcp,
    });

    // Cursor
    let (cu_s, cu_s_ok) = check_link_to(&h.join(".cursor/skills"), &v_skills);
    let cu_mcp = h.join(".cursor/mcp.json").exists();
    res.push(HarnessStatus {
        name: "Cursor".to_string(),
        rules_status: if h.join(".cursor/rules").exists() { "папка есть".to_string() } else { "не найден".to_string() },
        rules_ok: h.join(".cursor/rules").exists(),
        skills_status: cu_s,
        skills_ok: cu_s_ok,
        mcp_status: if cu_mcp { "~/.cursor/mcp.json".to_string() } else { "не найден".to_string() },
        mcp_ok: cu_mcp,
    });

    res
}

fn scan_artifacts_in_dir(dir: &Path, vault: &Path, project: &str, out: &mut Vec<ArtifactEntry>, seen: &mut std::collections::HashSet<String>) {
    let Ok(items) = fs::read_dir(dir) else { return };
    for item in items.flatten() {
        let ip = item.path();
        let fname = item.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') {
            continue;
        }
        let (target_file, is_html) = if ip.is_dir() {
            let idx = ip.join("index.html");
            let readme = ip.join("README.md");
            if idx.exists() {
                (idx, true)
            } else if readme.exists() {
                (readme, false)
            } else {
                continue;
            }
        } else if ip.extension().and_then(|e| e.to_str()) == Some("html") {
            (ip.clone(), true)
        } else if ip.extension().and_then(|e| e.to_str()) == Some("md") {
            (ip.clone(), false)
        } else {
            continue;
        };
        let rel = target_file
            .strip_prefix(vault)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| fname.clone());
        if !seen.insert(rel.clone()) {
            continue;
        }
        let content = fs::read_to_string(&target_file).unwrap_or_default();
        let title = if is_html {
            extract_html_title(&content, &fname)
        } else {
            extract_md_title(&content, &fname)
        };
        out.push(ArtifactEntry {
            id: rel.clone(),
            title,
            project: project.to_string(),
            path: target_file.to_string_lossy().to_string(),
            rel_path: rel,
            is_html,
            modified_ms: modified_ms(&target_file),
        });
    }
}

fn scan_artifacts(vault: &Path) -> Vec<ArtifactEntry> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(proj_dirs) = fs::read_dir(vault.join("artifacts")) {
        for pd in proj_dirs.flatten() {
            let pp = pd.path();
            if !pp.is_dir() {
                continue;
            }
            let project = pd.file_name().to_string_lossy().to_string();
            scan_artifacts_in_dir(&pp, vault, &project, &mut out, &mut seen);
        }
    }
    if let Ok(projs) = fs::read_dir(vault.join("projects")) {
        for p_ent in projs.flatten() {
            let p_path = p_ent.path();
            if !p_path.is_dir() {
                continue;
            }
            let proj_id = p_ent.file_name().to_string_lossy().to_string();
            scan_artifacts_in_dir(&p_path.join("artifacts"), vault, &proj_id, &mut out, &mut seen);
            if let Ok(tasks) = fs::read_dir(p_path.join("tasks")) {
                for t_ent in tasks.flatten() {
                    let t_path = t_ent.path();
                    if t_path.is_dir() {
                        scan_artifacts_in_dir(&t_path.join("artifacts"), vault, &proj_id, &mut out, &mut seen);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

fn read_mockup_entry(dp: &Path, id: String, default_project: &str) -> Option<MockupEntry> {
    if !dp.is_dir() {
        return None;
    }
    let manifest_path = dp.join("project.json");
    let raw = fs::read_to_string(&manifest_path).ok()?;
    let val = serde_json::from_str::<Value>(&raw).ok()?;
    let name = val.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
    let project = val
        .get("project")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_project)
        .to_string();
    let pages = val.get("pages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let frames_count: usize = pages
        .iter()
        .map(|p| p.get("frames").and_then(|f| f.as_array()).map(|a| a.len()).unwrap_or(0))
        .sum();
    let open_comments = fs::read_to_string(dp.join("comments.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .map(|arr| {
            arr.iter()
                .filter(|c| c.get("status").and_then(|v| v.as_str()) != Some("resolved"))
                .count()
        })
        .unwrap_or(0);
    Some(MockupEntry {
        id,
        name,
        project,
        pages_count: pages.len(),
        frames_count,
        open_comments,
        dir_path: dp.to_string_lossy().to_string(),
        modified_ms: modified_ms(&manifest_path),
    })
}

fn scan_mockups(vault: &Path) -> Vec<MockupEntry> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in [vault.join("mockups"), vault.join("apps/mockups/projects")] {
        let Ok(dirs) = fs::read_dir(&root) else { continue };
        for d in dirs.flatten() {
            let dp = d.path();
            let id = d.file_name().to_string_lossy().to_string();
            if seen.contains(&id) {
                continue;
            }
            if let Some(entry) = read_mockup_entry(&dp, id.clone(), "general") {
                seen.insert(id);
                out.push(entry);
            }
        }
    }
    if let Ok(projs) = fs::read_dir(vault.join("projects")) {
        for p_ent in projs.flatten() {
            let p_path = p_ent.path();
            if !p_path.is_dir() {
                continue;
            }
            let proj_id = p_ent.file_name().to_string_lossy().to_string();
            if let Ok(pmocks) = fs::read_dir(p_path.join("mockups")) {
                for m_ent in pmocks.flatten() {
                    let slug = m_ent.file_name().to_string_lossy().to_string();
                    let id = format!("proj__{proj_id}__{slug}");
                    if seen.contains(&id) {
                        continue;
                    }
                    if let Some(entry) = read_mockup_entry(&m_ent.path(), id.clone(), &proj_id) {
                        seen.insert(id);
                        out.push(entry);
                    }
                }
            }
            if let Ok(tasks) = fs::read_dir(p_path.join("tasks")) {
                for t_ent in tasks.flatten() {
                    let t_path = t_ent.path();
                    if !t_path.is_dir() {
                        continue;
                    }
                    let task_id = t_ent.file_name().to_string_lossy().to_string();
                    let Ok(tmocks) = fs::read_dir(t_path.join("mockups")) else { continue };
                    for m_ent in tmocks.flatten() {
                        let slug = m_ent.file_name().to_string_lossy().to_string();
                        let id = format!("{proj_id}__{task_id}__{slug}");
                        if seen.contains(&id) {
                            continue;
                        }
                        if let Some(entry) = read_mockup_entry(&m_ent.path(), id.clone(), &proj_id) {
                            seen.insert(id);
                            out.push(entry);
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

fn scan_project_tasks(vault: &Path, project_id: &str) -> Vec<TaskEntry> {
    let mut out = Vec::new();
    let tasks_dir = vault.join("projects").join(project_id).join("tasks");
    let Ok(rd) = fs::read_dir(&tasks_dir) else { return out };
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if id.starts_with('.') {
            continue;
        }
        let meta_val: Value = fs::read_to_string(dir.join("task.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        let archived = meta_val.get("archived").and_then(|v| v.as_bool()).unwrap_or(false);

        let context_path = dir.join("context.md");
        let ctx_content = fs::read_to_string(&context_path).unwrap_or_default();
        let title = meta_val
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| extract_md_title(&ctx_content, &id));

        let ctx_rel = context_path
            .strip_prefix(vault)
            .map(|r| r.to_string_lossy().to_string())
            .unwrap_or_else(|_| format!("projects/{project_id}/tasks/{id}/context.md"));
        let context_doc = DocEntry {
            id: ctx_rel.clone(),
            title: title.clone(),
            filename: "context.md".to_string(),
            path: context_path.to_string_lossy().to_string(),
            rel_path: ctx_rel,
            snippet: extract_md_snippet(&ctx_content),
            category: "task".to_string(),
            kind: "task".to_string(),
            modified_ms: modified_ms(&context_path),
        };

        // Scan resources/
        let mut resources = Vec::new();
        if let Ok(res_rd) = fs::read_dir(dir.join("resources")) {
            for r in res_rd.flatten() {
                let rp = r.path();
                if !rp.is_file() {
                    continue;
                }
                let rname = r.file_name().to_string_lossy().to_string();
                if rname.starts_with('.') {
                    continue;
                }
                let ext = rp.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                let is_image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg");
                let size_bytes = fs::metadata(&rp).map(|m| m.len()).unwrap_or(0);
                let rrel = rp
                    .strip_prefix(vault)
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_else(|_| rname.clone());
                resources.push(TaskResource {
                    name: rname,
                    path: rp.to_string_lossy().to_string(),
                    rel_path: rrel,
                    ext,
                    size_bytes,
                    is_image,
                    modified_ms: modified_ms(&rp),
                });
            }
        }
        resources.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));

        // Scan task artifacts/
        let mut artifacts = Vec::new();
        if let Ok(art_rd) = fs::read_dir(dir.join("artifacts")) {
            for a in art_rd.flatten() {
                let ap = a.path();
                let aname = a.file_name().to_string_lossy().to_string();
                if aname.starts_with('.') {
                    continue;
                }
                let (target_file, is_html) = if ap.is_dir() {
                    let idx = ap.join("index.html");
                    let readme = ap.join("README.md");
                    if idx.exists() {
                        (idx, true)
                    } else if readme.exists() {
                        (readme, false)
                    } else {
                        continue;
                    }
                } else if ap.extension().and_then(|e| e.to_str()) == Some("html") {
                    (ap.clone(), true)
                } else if ap.extension().and_then(|e| e.to_str()) == Some("md") {
                    (ap.clone(), false)
                } else {
                    continue;
                };
                let content = fs::read_to_string(&target_file).unwrap_or_default();
                let atitle = if is_html {
                    extract_html_title(&content, &aname)
                } else {
                    extract_md_title(&content, &aname)
                };
                let arel = target_file
                    .strip_prefix(vault)
                    .map(|x| x.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| aname.clone());
                artifacts.push(ArtifactEntry {
                    id: arel.clone(),
                    title: atitle,
                    project: project_id.to_string(),
                    path: target_file.to_string_lossy().to_string(),
                    rel_path: arel,
                    is_html,
                    modified_ms: modified_ms(&target_file),
                });
            }
        }
        artifacts.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));

        // Scan task mockups/
        let mut mockups = Vec::new();
        if let Ok(mock_rd) = fs::read_dir(dir.join("mockups")) {
            for m in mock_rd.flatten() {
                let mp = m.path();
                if !mp.is_dir() {
                    continue;
                }
                let manifest_path = mp.join("project.json");
                let Ok(raw) = fs::read_to_string(&manifest_path) else { continue };
                let Ok(val) = serde_json::from_str::<Value>(&raw) else { continue };
                let slug = m.file_name().to_string_lossy().to_string();
                let mid = format!("{project_id}__{id}__{slug}");
                let mname = val.get("name").and_then(|v| v.as_str()).unwrap_or(&slug).to_string();
                let pages = val.get("pages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                let frames_count: usize = pages
                    .iter()
                    .map(|p| p.get("frames").and_then(|f| f.as_array()).map(|a| a.len()).unwrap_or(0))
                    .sum();
                let open_comments = fs::read_to_string(mp.join("comments.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                    .map(|arr| {
                        arr.iter()
                            .filter(|c| c.get("status").and_then(|v| v.as_str()) != Some("resolved"))
                            .count()
                    })
                    .unwrap_or(0);
                mockups.push(MockupEntry {
                    id: mid,
                    name: mname,
                    project: project_id.to_string(),
                    pages_count: pages.len(),
                    frames_count,
                    open_comments,
                    dir_path: mp.to_string_lossy().to_string(),
                    modified_ms: modified_ms(&manifest_path),
                });
            }
        }
        mockups.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));

        let m_ms = modified_ms(&context_path).max(modified_ms(&dir));
        out.push(TaskEntry {
            id: id.clone(),
            title,
            archived,
            dir_path: dir.to_string_lossy().to_string(),
            rel_dir: format!(".agent-tasks/{id}/"),
            context_doc,
            resources,
            artifacts,
            mockups,
            modified_ms: m_ms,
        });
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

fn load_project_registry(vault: &Path) -> Vec<ProjectRecord> {
    let reg_path = vault.join("projects/registry.json");
    fs::read_to_string(&reg_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<ProjectRecord>>(&s).ok())
        .unwrap_or_default()
}

fn save_project_registry(vault: &Path, list: &[ProjectRecord]) -> Result<(), String> {
    let reg_path = vault.join("projects/registry.json");
    fs::create_dir_all(vault.join("projects")).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())? + "\n";
    fs::write(&reg_path, json).map_err(|e| e.to_string())
}

fn is_repo_linked(vault: &Path, rec: &ProjectRecord) -> bool {
    if rec.local_path.trim().is_empty() {
        return false;
    }
    let repo_dir = expand_tilde(&rec.local_path);
    let target_skills = vault.join("projects").join(&rec.id).join("skills");
    let target_memory = vault.join("projects").join(&rec.id).join("memory");
    let (_, ok1) = check_link_to(&repo_dir.join(".agents/skills"), &target_skills);
    let (_, ok2) = check_link_to(&repo_dir.join(".claude/skills"), &target_skills);
    let (_, ok3) = check_link_to(&repo_dir.join(".agent-memory"), &target_memory);
    ok1 || ok2 || ok3
}

fn detect_skill_conflicts(vault: &Path, rec: &ProjectRecord) -> Vec<String> {
    let mut conflicts = Vec::new();
    if rec.local_path.trim().is_empty() {
        return conflicts;
    }
    let repo_dir = expand_tilde(&rec.local_path);
    let p_skills = vault.join("projects").join(&rec.id).join("skills");
    let Ok(entries) = fs::read_dir(&p_skills) else {
        return conflicts;
    };
    for ent in entries.flatten() {
        if !ent.path().is_dir() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        for rel_dir in [".claude/skills", ".agents/skills"] {
            let parent = repo_dir.join(rel_dir);
            let parent_is_real_dir = fs::symlink_metadata(&parent)
                .map(|m| m.is_dir() && !m.file_type().is_symlink())
                .unwrap_or(false);
            if !parent_is_real_dir {
                continue;
            }
            let target = parent.join(&name);
            let target_is_real = fs::symlink_metadata(&target)
                .map(|m| !m.file_type().is_symlink())
                .unwrap_or(false);
            if target_is_real && !conflicts.contains(&name) {
                conflicts.push(name.clone());
            }
        }
    }
    conflicts.sort();
    conflicts
}

#[tauri::command]
fn get_vault_config() -> VaultInfo {
    let cfg = load_app_config();
    let h = home_dir();
    let default_vault = h.join("agents-home").to_string_lossy().to_string();
    let candidates = [h.join("agents-home"), h.join("agent-home")];
    let detected = candidates
        .iter()
        .find(|p| p.join("AGENTS.md").exists() || p.join("skills").exists())
        .map(|p| p.to_string_lossy().to_string());

    let valid_vault = cfg.vault_path.filter(|p| Path::new(p).exists());
    VaultInfo {
        vault_path: valid_vault,
        default_vault_path: default_vault,
        detected_vault_path: detected,
    }
}

fn native_pick_folder(prompt: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let text = prompt.replace('"', "");
        let script = format!("POSIX path of (choose folder with prompt \"{text}\")");
        let out = Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches('/').to_string();
        return Ok(if raw.is_empty() { None } else { Some(raw) });
    }
    #[cfg(target_os = "windows")]
    {
        let text = prompt.replace('\'', "''");
        let ps = format!(
            "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = '{text}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.SelectedPath }}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Ok(if raw.is_empty() { None } else { Some(raw) });
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = prompt;
        Err("Выбор папки через диалог поддерживается на macOS и Windows".to_string())
    }
}

fn native_pick_file(prompt: &str, media_only: bool) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let text = prompt.replace('"', "");
        let script = if media_only {
            format!("POSIX path of (choose file of type {{\"public.image\", \"public.movie\"}} with prompt \"{text}\")")
        } else {
            format!("POSIX path of (choose file with prompt \"{text}\")")
        };
        let out = Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Ok(if raw.is_empty() { None } else { Some(raw) });
    }
    #[cfg(target_os = "windows")]
    {
        let text = prompt.replace('\'', "''");
        let filter = if media_only {
            "Media (*.png;*.jpg;*.jpeg;*.webp;*.gif;*.avif;*.mp4;*.webm;*.mov)|*.png;*.jpg;*.jpeg;*.webp;*.gif;*.avif;*.mp4;*.webm;*.mov|All (*.*)|*.*"
        } else {
            "All files (*.*)|*.*"
        };
        let ps = format!(
            "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '{text}'; $d.Filter = '{filter}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Ok(if raw.is_empty() { None } else { Some(raw) });
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (prompt, media_only);
        Err("Выбор файла через диалог поддерживается на macOS и Windows".to_string())
    }
}

#[tauri::command]
fn pick_vault_folder(prompt: Option<String>) -> Result<Option<String>, String> {
    let text = prompt.unwrap_or_else(|| "Выберите папку хранилища Agents Home".to_string());
    native_pick_folder(&text)
}

#[tauri::command]
fn set_vault_path(path: String) -> Result<String, String> {
    let expanded = expand_tilde(&path);
    init_vault_structure(&expanded)?;
    let canon = clean_canon(&expanded);
    let s = canon.to_string_lossy().to_string();
    save_app_config(&AppConfig {
        vault_path: Some(s.clone()),
    })?;
    let _ = mockups_server::ensure_started(canon);
    Ok(s)
}

#[tauri::command]
fn get_core_overview() -> Result<CoreOverview, String> {
    let vault = active_vault_dir()?;
    init_vault_structure(&vault)?;
    let _ = mockups_server::ensure_started(vault.clone());

    let memory = scan_md_dir(&vault.join("memory"), &vault, "memory", "memory");
    let skills = scan_skills_dir(&vault.join("skills"), &vault);
    let mcp = scan_mcp(&vault);

    let agents_path = vault.join("AGENTS.md");
    let agents_md = if agents_path.exists() {
        let content = fs::read_to_string(&agents_path).unwrap_or_default();
        Some(DocEntry {
            id: "AGENTS.md".to_string(),
            title: "AGENTS.md".to_string(),
            filename: "AGENTS.md".to_string(),
            path: agents_path.to_string_lossy().to_string(),
            rel_path: "AGENTS.md".to_string(),
            snippet: extract_md_snippet(&content),
            category: "rules".to_string(),
            kind: "rules".to_string(),
            modified_ms: modified_ms(&agents_path),
        })
    } else {
        None
    };

    let harnesses = check_harnesses_internal(&vault);
    let artifacts = scan_artifacts(&vault);
    let mockups = scan_mockups(&vault);

    let registry = load_project_registry(&vault);
    let projects: Vec<ProjectSummary> = registry
        .into_iter()
        .map(|rec| {
            let pdir = vault.join("projects").join(&rec.id);
            let p_mem = scan_md_dir(&pdir.join("memory"), &vault, "memory", "memory");
            let p_skills = scan_skills_dir(&pdir.join("skills"), &vault);
            let p_tasks = scan_project_tasks(&vault, &rec.id);
            let p_arts: Vec<ArtifactEntry> = artifacts
                .iter()
                .filter(|a| a.project == rec.id || a.project == rec.name)
                .cloned()
                .collect();
            let p_mocks: Vec<MockupEntry> = mockups
                .iter()
                .filter(|m| m.project == rec.id || m.project == rec.name)
                .cloned()
                .collect();
            let repo_linked = is_repo_linked(&vault, &rec);
            let skill_conflicts = detect_skill_conflicts(&vault, &rec);
            let description = if !rec.description.trim().is_empty() {
                rec.description.clone()
            } else {
                p_mem
                    .iter()
                    .find(|d| d.filename.eq_ignore_ascii_case("overview.md"))
                    .or_else(|| p_mem.first())
                    .map(|d| d.snippet.clone())
                    .unwrap_or_default()
            };
            ProjectSummary {
                id: rec.id,
                name: rec.name,
                repo_url: rec.repo_url,
                local_path: rec.local_path,
                cover: rec.cover,
                description,
                repo_linked,
                skill_conflicts,
                tasks: p_tasks,
                memory: p_mem,
                skills: p_skills,
                artifacts: p_arts,
                mockups: p_mocks,
            }
        })
        .collect();

    let mut personal = Vec::new();
    for cat in ["health", "preferences", "constraints", "profile"] {
        personal.extend(scan_md_dir(&vault.join("personal").join(cat), &vault, cat, "personal"));
    }

    let vault_name = vault
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "agent-home".to_string());

    Ok(CoreOverview {
        agent_home: vault.to_string_lossy().to_string(),
        vault_name,
        memory,
        skills,
        mcp,
        agents_md,
        harnesses,
        projects,
        artifacts,
        mockups,
        personal,
    })
}

#[tauri::command]
fn connect_harness(name: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let h = home_dir();
    let v_rules = vault.join("AGENTS.md");
    let v_skills = vault.join("skills");

    match name.as_str() {
        "Antigravity" => {
            ensure_symlink(&h.join(".gemini/config/skills"), &v_skills)?;
        }
        "Claude Code" => {
            ensure_symlink(&h.join(".claude/CLAUDE.md"), &v_rules)?;
            ensure_symlink(&h.join(".claude/skills"), &v_skills)?;
        }
        "Codex" => {
            ensure_symlink(&h.join(".codex/AGENTS.md"), &v_rules)?;
            ensure_symlink(&h.join(".agents/skills"), &v_skills)?;
        }
        "Cursor" => {
            ensure_symlink(&h.join(".cursor/skills"), &v_skills)?;
        }
        _ => return Err(format!("Неизвестный харнес: {name}")),
    }
    Ok(format!("{name} подключён к хранилищу"))
}

#[tauri::command]
fn connect_all_harnesses() -> Result<String, String> {
    for name in ["Antigravity", "Claude Code", "Codex", "Cursor"] {
        let _ = connect_harness(name.to_string());
    }
    Ok("Все харнесы синхронизированы с хранилищем".to_string())
}

fn link_skills_dir(
    repo_dir: &Path,
    rel_dir: &str,
    p_skills: &Path,
    excludes: &mut Vec<String>,
    conflicts: &mut Vec<String>,
) -> Result<(), String> {
    let dest = repo_dir.join(rel_dir);
    let is_real_dir = fs::symlink_metadata(&dest)
        .map(|m| m.is_dir() && !m.file_type().is_symlink())
        .unwrap_or(false);

    if is_real_dir {
        // Real team directory exists (e.g. tracked by git): never overwrite team skills!
        if let Ok(entries) = fs::read_dir(p_skills) {
            for ent in entries.flatten() {
                let sp = ent.path();
                if sp.is_dir() {
                    let name = ent.file_name().to_string_lossy().to_string();
                    let link_path = dest.join(&name);
                    let existing_is_real = fs::symlink_metadata(&link_path)
                        .map(|m| !m.file_type().is_symlink())
                        .unwrap_or(false);
                    if existing_is_real {
                        if !conflicts.contains(&name) {
                            conflicts.push(name);
                        }
                        continue;
                    }
                    ensure_symlink(&link_path, &sp)?;
                    excludes.push(format!("{rel_dir}/{name}"));
                }
            }
        }
    } else {
        ensure_symlink(&dest, p_skills)?;
        excludes.push(rel_dir.to_string());
    }
    Ok(())
}

#[tauri::command]
fn link_project_repo(id: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let list = load_project_registry(&vault);
    let Some(rec) = list.into_iter().find(|p| p.id == id) else {
        return Err("Проект не найден".to_string());
    };
    if rec.local_path.trim().is_empty() {
        return Err("Укажи локальную папку проекта в настройках (⚙)".to_string());
    }
    let repo_dir = expand_tilde(&rec.local_path);
    if !repo_dir.exists() {
        return Err(format!("Папка {} не найдена на диске", repo_dir.display()));
    }
    let p_skills = vault.join("projects").join(&rec.id).join("skills");
    let p_memory = vault.join("projects").join(&rec.id).join("memory");
    let p_tasks = vault.join("projects").join(&rec.id).join("tasks");
    fs::create_dir_all(&p_skills).map_err(|e| e.to_string())?;
    fs::create_dir_all(&p_memory).map_err(|e| e.to_string())?;
    fs::create_dir_all(&p_tasks).map_err(|e| e.to_string())?;

    let mut excludes = vec![".agent-memory".to_string(), ".agent-tasks".to_string()];
    let mut conflicts = Vec::new();
    link_skills_dir(&repo_dir, ".agents/skills", &p_skills, &mut excludes, &mut conflicts)?;
    link_skills_dir(&repo_dir, ".claude/skills", &p_skills, &mut excludes, &mut conflicts)?;
    ensure_symlink(&repo_dir.join(".agent-memory"), &p_memory)?;
    ensure_symlink(&repo_dir.join(".agent-tasks"), &p_tasks)?;

    // Hide local symlinks in .git/info/exclude so team git stays clean
    let git_dir = repo_dir.join(".git");
    if git_dir.is_dir() {
        let exclude_path = git_dir.join("info/exclude");
        if let Some(parent) = exclude_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut content = fs::read_to_string(&exclude_path).unwrap_or_default();
        for entry in &excludes {
            if !content.lines().any(|l| l.trim() == entry.as_str()) {
                if !content.is_empty() && !content.ends_with('\n') {
                    content.push('\n');
                }
                content.push_str(entry);
                content.push('\n');
            }
        }
        let _ = fs::write(&exclude_path, content);
    }

    if !conflicts.is_empty() {
        Ok(format!(
            "Привязано, но пропущен конфликт имён с репо: {}",
            conflicts.join(", ")
        ))
    } else {
        Ok("Скиллы и память привязаны к репо (скрыто в .git/info/exclude)".to_string())
    }
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&p, content).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_project(name: String, repo_url: String, local_path: String) -> Result<ProjectRecord, String> {
    let vault = active_vault_dir()?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Название проекта не может быть пустым".to_string());
    }
    let id = slugify(trimmed);
    let mut list = load_project_registry(&vault);
    if list.iter().any(|p| p.id == id) {
        return Err("Проект с таким именем уже существует".to_string());
    }
    let rec = ProjectRecord {
        id: id.clone(),
        name: trimmed.to_string(),
        repo_url: repo_url.trim().to_string(),
        local_path: local_path.trim().to_string(),
        cover: String::new(),
        description: String::new(),
    };
    let pdir = vault.join("projects").join(&id);
    for sub in ["memory", "skills", "artifacts", "mockups"] {
        fs::create_dir_all(pdir.join(sub)).map_err(|e| e.to_string())?;
    }
    list.push(rec.clone());
    save_project_registry(&vault, &list)?;
    Ok(rec)
}

#[tauri::command]
fn update_project(
    id: String,
    name: String,
    repo_url: String,
    local_path: String,
    description: Option<String>,
) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let mut list = load_project_registry(&vault);
    let Some(item) = list.iter_mut().find(|p| p.id == id) else {
        return Err("Проект не найден".to_string());
    };
    if !name.trim().is_empty() {
        item.name = name.trim().to_string();
    }
    item.repo_url = repo_url.trim().to_string();
    item.local_path = local_path.trim().to_string();
    if let Some(desc) = description {
        item.description = desc.trim().to_string();
    }
    save_project_registry(&vault, &list)
}

#[tauri::command]
fn set_project_cover(id: String, cover: String) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let mut list = load_project_registry(&vault);
    let Some(item) = list.iter_mut().find(|p| p.id == id) else {
        return Err("Проект не найден".to_string());
    };
    item.cover = cover.trim().to_string();
    save_project_registry(&vault, &list)
}

#[tauri::command]
fn pick_project_cover_image(id: String) -> Result<Option<String>, String> {
    let vault = active_vault_dir()?;
    let Some(chosen) = native_pick_file("Выберите картинку или видео (MP4/WebM/MOV) для задника проекта", true)? else {
        return Ok(None);
    };
    let src = PathBuf::from(&chosen);
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .filter(|s| {
            matches!(
                s.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "mp4" | "webm" | "mov"
            )
        })
        .unwrap_or_else(|| "jpg".to_string());

    let pdir = vault.join("projects").join(&id);
    fs::create_dir_all(&pdir).map_err(|e| e.to_string())?;
    for old_ext in ["png", "jpg", "jpeg", "webp", "gif", "avif", "mp4", "webm", "mov"] {
        let old_path = pdir.join(format!("cover.{old_ext}"));
        if old_path.exists() {
            let _ = fs::remove_file(&old_path);
        }
    }
    let dest = pdir.join(format!("cover.{ext}"));
    fs::copy(&src, &dest).map_err(|e| e.to_string())?;

    let cover_val = format!("file:projects/{id}/cover.{ext}");
    let mut list = load_project_registry(&vault);
    if let Some(item) = list.iter_mut().find(|p| p.id == id) {
        item.cover = cover_val.clone();
        save_project_registry(&vault, &list)?;
    }
    Ok(Some(cover_val))
}

#[tauri::command]
fn reorder_projects(ids: Vec<String>) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let mut list = load_project_registry(&vault);
    let mut ordered = Vec::with_capacity(list.len());
    for target_id in ids {
        if let Some(pos) = list.iter().position(|p| p.id == target_id) {
            ordered.push(list.remove(pos));
        }
    }
    ordered.extend(list);
    save_project_registry(&vault, &ordered)
}

#[tauri::command]
fn delete_project(id: String) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let list: Vec<ProjectRecord> = load_project_registry(&vault)
        .into_iter()
        .filter(|p| p.id != id)
        .collect();
    save_project_registry(&vault, &list)
}

#[tauri::command]
fn delete_path(path: String, delete_parent_dir: Option<bool>) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let p = PathBuf::from(&path);
    let target = if delete_parent_dir.unwrap_or(false) {
        p.parent().map(PathBuf::from).unwrap_or(p)
    } else {
        p
    };
    let canon_v = fs::canonicalize(&vault).unwrap_or(vault.clone());
    let canon_t = fs::canonicalize(&target).map_err(|e| e.to_string())?;
    if !canon_t.starts_with(&canon_v) || canon_t == canon_v {
        return Err("Удаление разрешено только внутри выбранного хранилища".to_string());
    }
    if canon_t.is_dir() {
        fs::remove_dir_all(&canon_t).map_err(|e| e.to_string())
    } else {
        fs::remove_file(&canon_t).map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn create_skill(skills_dir: String, name: String, description: String) -> Result<String, String> {
    let slug = slugify(&name);
    let dir = PathBuf::from(&skills_dir).join(&slug);
    if dir.exists() {
        return Err("Скилл с таким именем уже существует".to_string());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let desc = if description.trim().is_empty() {
        "Описание скилла".to_string()
    } else {
        description.trim().to_string()
    };
    let content = format!(
        "---\nname: {slug}\ndescription: {desc}\n---\n\n# {slug}\n\n{desc}\n\n## Инструкции\n\n1. Шаг 1\n"
    );
    let skill_md = dir.join("SKILL.md");
    fs::write(&skill_md, content).map_err(|e| e.to_string())?;
    Ok(skill_md.to_string_lossy().to_string())
}

#[tauri::command]
fn create_mockup_project(name: String, project: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let slug = slugify(&name);
    let dir = vault.join("mockups").join(&slug);
    if dir.exists() {
        return Err("Макет с таким именем уже существует".to_string());
    }
    let frames_dir = dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;
    let proj_tag = if project.trim().is_empty() { "general" } else { project.trim() };
    let manifest = serde_json::json!({
        "name": name.trim(),
        "project": proj_tag,
        "description": "",
        "pages": [
            {
                "id": "main",
                "name": "Основной холст",
                "frames": [
                    {
                        "id": "screen-1",
                        "title": "Экран 1",
                        "file": "screen-1.html",
                        "x": 60,
                        "y": 60,
                        "width": 1280,
                        "height": 840
                    }
                ]
            }
        ]
    });
    fs::write(
        dir.join("project.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(dir.join("comments.json"), "[]\n").map_err(|e| e.to_string())?;
    let starter = format!(
        "<!doctype html>\n<html lang=\"ru\">\n<head><meta charset=\"UTF-8\" /><title>{}</title></head>\n<body style=\"margin:0;min-height:840px;display:grid;place-items:center;font-family:-apple-system,sans-serif;background:#11131d;color:#f3f4f8;\">\n  <div style=\"text-align:center;\"><h1>{}</h1><p style=\"color:#94a3b8;\">Стартовый экран макета</p></div>\n</body>\n</html>\n",
        name.trim(),
        name.trim()
    );
    fs::write(frames_dir.join("screen-1.html"), starter).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn create_artifact(title: String, project: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let proj = if project.trim().is_empty() { "general" } else { project.trim() };
    let dir = vault.join("artifacts").join(proj);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let slug = slugify(&title);
    let file_path = dir.join(format!("{slug}.html"));
    if file_path.exists() {
        return Err("Артефакт с таким именем уже существует".to_string());
    }
    let html = format!(
        "<!doctype html>\n<html lang=\"ru\">\n<head><meta charset=\"UTF-8\" /><title>{}</title></head>\n<body style=\"margin:0;padding:40px;font-family:-apple-system,sans-serif;background:#0f111a;color:#f3f4f8;\">\n  <h1>{}</h1>\n  <p style=\"color:#94a3b8;\">Новый артефакт проекта {}.</p>\n</body>\n</html>\n",
        title.trim(),
        title.trim(),
        proj
    );
    fs::write(&file_path, html).map_err(|e| e.to_string())?;
    Ok(file_path.to_string_lossy().to_string())
}

#[tauri::command]
fn upsert_mcp_server(name: String, command: String) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let key = slugify(&name);
    let servers_path = vault.join("mcp/servers.json");
    let raw = fs::read_to_string(&servers_path).unwrap_or_else(|_| "{}".to_string());
    let mut val: Value = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}));
    let target = if val.get("mcpServers").and_then(|v| v.as_object()).is_some() {
        val.get_mut("mcpServers").unwrap().as_object_mut().unwrap()
    } else {
        if !val.is_object() {
            val = serde_json::json!({});
        }
        val.as_object_mut().unwrap()
    };
    let entry = if command.trim().starts_with("http") {
        serde_json::json!({ "url": command.trim() })
    } else {
        serde_json::json!({ "command": command.trim(), "args": [] })
    };
    target.insert(key, entry);
    fs::create_dir_all(vault.join("mcp")).map_err(|e| e.to_string())?;
    fs::write(
        &servers_path,
        serde_json::to_string_pretty(&val).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_mcp_server(name: String) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let servers_path = vault.join("mcp/servers.json");
    let raw = fs::read_to_string(&servers_path).map_err(|e| e.to_string())?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if let Some(obj) = val.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
        obj.remove(&name);
    } else if let Some(obj) = val.as_object_mut() {
        obj.remove(&name);
    }
    fs::write(
        &servers_path,
        serde_json::to_string_pretty(&val).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_in_finder(path: String) -> Result<(), String> {
    let p = expand_tilde(&path);
    #[cfg(target_os = "macos")]
    {
        if p.is_dir() {
            Command::new("open").arg(p).spawn().map_err(|e| e.to_string())?;
        } else {
            Command::new("open").arg("-R").arg(p).spawn().map_err(|e| e.to_string())?;
        }
    }
    #[cfg(target_os = "windows")]
    {
        let clean = clean_canon(&p);
        if clean.is_dir() {
            Command::new("explorer").arg(&clean).spawn().map_err(|e| e.to_string())?;
        } else {
            Command::new("explorer")
                .arg(format!("/select,{}", clean.to_string_lossy()))
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let target = if p.is_dir() { p } else { p.parent().unwrap_or(&p).to_path_buf() };
        Command::new("xdg-open").arg(target).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn open_external(target: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(&target).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &target])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        Command::new("xdg-open").arg(&target).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn next_task_id(tasks_dir: &Path) -> String {
    let mut max_num: u32 = 0;
    if let Ok(rd) = fs::read_dir(tasks_dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_uppercase();
            if let Some(rest) = name.strip_prefix("T-") {
                if let Ok(n) = rest.parse::<u32>() {
                    if n > max_num {
                        max_num = n;
                    }
                }
            }
        }
    }
    format!("T-{:02}", max_num + 1)
}

#[tauri::command]
fn create_project_task(
    project_id: String,
    title: String,
    custom_id: Option<String>,
) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("Название задачи не может быть пустым".to_string());
    }
    let tasks_root = vault.join("projects").join(&project_id).join("tasks");
    fs::create_dir_all(&tasks_root).map_err(|e| e.to_string())?;

    let id = match custom_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let cleaned: String = raw
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                .collect();
            let c = cleaned.trim_matches('-').to_string();
            if c.is_empty() { next_task_id(&tasks_root) } else { c }
        }
        None => next_task_id(&tasks_root),
    };

    let task_dir = tasks_root.join(&id);
    if task_dir.exists() {
        return Err(format!("Задача с ID «{id}» уже существует"));
    }
    fs::create_dir_all(task_dir.join("resources")).map_err(|e| e.to_string())?;
    fs::create_dir_all(task_dir.join("artifacts")).map_err(|e| e.to_string())?;
    fs::create_dir_all(task_dir.join("mockups")).map_err(|e| e.to_string())?;
    let meta = serde_json::json!({
        "id": id,
        "title": trimmed,
        "archived": false,
    });
    fs::write(
        task_dir.join("task.json"),
        serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    let starter = format!(
        "# {id} · {trimmed}\n\n## Ссылки\n- \n\n## Суть задачи\n\n\n## Что уже выяснили\n- \n"
    );
    fs::write(task_dir.join("context.md"), starter).map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
fn set_task_archived(project_id: String, task_id: String, archived: bool) -> Result<(), String> {
    let vault = active_vault_dir()?;
    let meta_path = vault
        .join("projects")
        .join(&project_id)
        .join("tasks")
        .join(&task_id)
        .join("task.json");
    let mut val: Value = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({ "title": task_id }));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("archived".to_string(), Value::Bool(archived));
    }
    fs::write(
        &meta_path,
        serde_json::to_string_pretty(&val).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_task_resource(project_id: String, task_id: String) -> Result<Option<String>, String> {
    let vault = active_vault_dir()?;
    let Some(src_str) = native_pick_file("Выберите файл ресурса для задачи", false)? else {
        return Ok(None);
    };
    let src = PathBuf::from(&src_str);
    let fname = src
        .file_name()
        .ok_or_else(|| "Некорректное имя файла".to_string())?
        .to_string_lossy()
        .to_string();
    let res_dir = vault
        .join("projects")
        .join(&project_id)
        .join("tasks")
        .join(&task_id)
        .join("resources");
    fs::create_dir_all(&res_dir).map_err(|e| e.to_string())?;
    let dest = res_dir.join(&fname);
    fs::copy(&src, &dest).map_err(|e| e.to_string())?;
    Ok(Some(fname))
}

#[tauri::command]
fn create_task_artifact(project_id: String, task_id: String, title: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("Название артефакта не может быть пустым".to_string());
    }
    let slug = slugify(trimmed);
    let dir = vault
        .join("projects")
        .join(&project_id)
        .join("tasks")
        .join(&task_id)
        .join("artifacts");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file_path = dir.join(format!("{slug}.html"));
    let html = format!(
        "<!doctype html>\n<html lang=\"ru\">\n<head>\n  <meta charset=\"UTF-8\" />\n  <title>{trimmed}</title>\n  <style>body {{ font-family: -apple-system, sans-serif; max-width: 820px; margin: 40px auto; padding: 0 20px; line-height: 1.6; }}</style>\n</head>\n<body>\n  <h1>{trimmed}</h1>\n  <p>Артефакт задачи <code>{task_id}</code> ({project_id}).</p>\n</body>\n</html>\n"
    );
    fs::write(&file_path, html).map_err(|e| e.to_string())?;
    Ok(file_path.to_string_lossy().to_string())
}

#[tauri::command]
fn create_task_mockup(project_id: String, task_id: String, name: String) -> Result<String, String> {
    let vault = active_vault_dir()?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Название макета не может быть пустым".to_string());
    }
    let slug = slugify(trimmed);
    let dir = vault
        .join("projects")
        .join(&project_id)
        .join("tasks")
        .join(&task_id)
        .join("mockups")
        .join(&slug);
    if dir.exists() {
        return Err("Макет с таким именем уже существует в этой задаче".to_string());
    }
    let frames_dir = dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;
    let manifest = serde_json::json!({
        "name": trimmed,
        "project": project_id,
        "task": task_id,
        "description": "",
        "pages": [
            {
                "id": "main",
                "name": "Основной холст",
                "frames": [
                    {
                        "id": "screen-1",
                        "title": "Экран 1",
                        "file": "screen-1.html",
                        "x": 60,
                        "y": 60,
                        "width": 1280,
                        "height": 840
                    }
                ]
            }
        ]
    });
    fs::write(
        dir.join("project.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(dir.join("comments.json"), "[]\n").map_err(|e| e.to_string())?;
    let starter = format!(
        "<!doctype html>\n<html lang=\"ru\">\n<head><meta charset=\"UTF-8\" /><title>{trimmed}</title></head>\n<body style=\"margin:0;min-height:840px;display:grid;place-items:center;font-family:-apple-system,sans-serif;background:#11131d;color:#f3f4f8;\">\n  <div style=\"text-align:center;\"><h1>{trimmed}</h1><p style=\"color:#94a3b8;\">Макет задачи <code>{task_id}</code> ({project_id})</p></div>\n</body>\n</html>\n"
    );
    fs::write(frames_dir.join("screen-1.html"), starter).map_err(|e| e.to_string())?;
    Ok(format!("{project_id}__{task_id}__{slug}"))
}

#[tauri::command]
fn ensure_mockups_server() -> Result<String, String> {
    let vault = active_vault_dir()?;
    mockups_server::ensure_started(vault)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            mockups_server::set_app_handle(app.handle().clone());
            if let Ok(vault) = active_vault_dir() {
                let _ = mockups_server::ensure_started(vault);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_vault_config,
            pick_vault_folder,
            set_vault_path,
            get_core_overview,
            connect_harness,
            connect_all_harnesses,
            link_project_repo,
            read_text_file,
            write_text_file,
            create_project,
            update_project,
            set_project_cover,
            pick_project_cover_image,
            reorder_projects,
            delete_project,
            delete_path,
            create_skill,
            create_mockup_project,
            create_artifact,
            create_project_task,
            set_task_archived,
            add_task_resource,
            create_task_artifact,
            create_task_mockup,
            upsert_mcp_server,
            delete_mcp_server,
            open_in_finder,
            open_external,
            ensure_mockups_server,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
