# Agents Home

Единый локальный дом и центр управления для всех твоих AI-агентов (Antigravity, Claude Code, Codex, Cursor) по модели **Obsidian Vault** — все данные остаются обычными файлами на твоём диске, а код приложения полностью отделён от личного хранилища.

## Что умеет

- **Глобальный Core** — единые правила (`AGENTS.md`), долговременная память (`memory/`), скиллы (`skills/`), MCP-конфиг и авто-подключение симлинков для Antigravity, Claude Code, Codex и Cursor без внешних скриптов.
- **Проекты и задачи (`T-01`)** — карточки проектов с настраиваемыми задниками (градиенты, картинки или живые видео-циклы `.mp4`/`.webm`/`.mov`), drag-and-drop сортировка, привязка к локальному git-репозиторию (`.agent-memory`, `.agent-tasks`, `.claude/skills`, `.agents/skills` с авто-скрытием в `.git/info/exclude` и защитой командных скиллов от перезаписи).
- **Внутри каждой задачи** — `context.md` с WYSIWYG Markdown-редактором (TipTap), ресурсами, HTML-артефактами и встроенными макетами, чтобы легко переключаться между харнесами без потери контекста.
- **Встроенный движок макетов (как мини-Figma)** — локальные HTML-экраны на бесконечном холсте с зумом, переименованием холстов и пинами комментариев (`comments.json`), которые читает и закрывает твой агент.
- **Встроенный просмотр HTML-артефактов** — Desktop/Mobile переключатель, тихое автооткрытие из любой агентской сессии (`scripts/open-in-core.sh`).
- **Режим «Жизнь»** — приватный локальный контекст (здоровье, анализы, предпочтения, ограничения, бытовой профиль).
- **Две темы и живые обои** — сумеречная и дневная темы с зацикленными пиксель-арт видео-фонами.

---

## Установка готового `.dmg` (macOS Apple Silicon)

1. Скачай `.dmg` из раздела **Releases**.
2. Открой `.dmg` и перетащи **`Agents Home.app`** в папку **`Applications`**.
3. Так как приложение пока без платной подписи Apple Developer ID, при первом запуске macOS может показать предупреждение Gatekeeper — сними карантин одной командой в терминале:
   ```bash
   xattr -cr "/Applications/Agents Home.app"
   ```
4. Запусти **Agents Home** → создай новое хранилище `~/agent-home` (или выбери существующую папку) → зайди в **Core → Харнесы** и нажми **«Подключить все»**.

---

## Разработка и кастомизация под себя

Стек: **Tauri v2 + Rust + Vue 3 + Vite + TypeScript + TipTap v2**.

### Требования
- macOS (Apple Silicon / Intel)
- [Bun](https://bun.sh) (или Node.js 22+)
- [Rust toolchain](https://rustup.rs) (`rustc` / `cargo`)

### Запуск в dev-режиме
```bash
cd apps/core
bun install
bun run tauri dev
```

### Сборка своего `.app` и `.dmg`
```bash
cd apps/core
bun run tauri build
```
Готовые файлы появятся в `apps/core/src-tauri/target/release/bundle/`.

### Что легко кастомизировать под себя
- **Живые фоны / темы:** замени `apps/core/public/bg-work-loop.mp4`, `bg-day-loop.mp4` и постеры `bg-work-landscape.jpg`, `bg-day-landscape.jpg` (и цвета в `apps/core/src/style.css`).
- **Стартовый `AGENTS.md` для нового Vault:** функция `init_vault_structure()` в `apps/core/src-tauri/src/lib.rs`.
- **Движок макетов:** единый файл `apps/mockups/public/index.html` (встраивается в Rust при сборке через `include_str!`).

---

## Лицензия

MIT — форкай, переделывай и собирай под себя как угодно.
