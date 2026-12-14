<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue';
import { EditorContent, useEditor } from '@tiptap/vue-3';
import StarterKit from '@tiptap/starter-kit';
import TaskList from '@tiptap/extension-task-list';
import TaskItem from '@tiptap/extension-task-item';
import Link from '@tiptap/extension-link';
import Placeholder from '@tiptap/extension-placeholder';
import Table from '@tiptap/extension-table';
import TableRow from '@tiptap/extension-table-row';
import TableCell from '@tiptap/extension-table-cell';
import TableHeader from '@tiptap/extension-table-header';
import { Markdown } from 'tiptap-markdown';
import { api } from '../api';
import type { DocEntry } from '../types';

const props = defineProps<{
  doc: DocEntry | null;
  warning?: string;
  compactHead?: boolean;
}>();

const emit = defineEmits<{
  (e: 'saved'): void;
  (e: 'toast', msg: string): void;
  (e: 'delete', doc: DocEntry): void;
}>();

const mode = ref<'wysiwyg' | 'source'>('wysiwyg');
const loading = ref(false);
const dirty = ref(false);
const saving = ref(false);
const saveStatus = ref<'idle' | 'dirty' | 'saving' | 'saved'>('idle');

const activePath = ref('');
const frontmatter = ref('');
const showFrontmatter = ref(false);
const sourceDraft = ref('');
const lastDiskContent = ref('');
const pendingBody = ref<string | null>(null);

const hasLeadingH1 = computed(() => {
  if (!props.doc || props.doc.kind === 'pdf') return false;
  const { body } = splitFrontmatter(sourceDraft.value || lastDiskContent.value || '');
  return /^\s*#\s+\S/.test(body);
});

// Inline link popover (WKWebView doesn't support window.prompt cleanly)
const showLinkInput = ref(false);
const linkUrl = ref('');

let isProgrammaticUpdate = false;
let autoSaveTimer: number | undefined;
let loadToken = 0;

function splitFrontmatter(raw: string): { fm: string; body: string } {
  const match = raw.match(/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/);
  if (!match) return { fm: '', body: raw };
  return {
    fm: match[0].trimEnd(),
    body: raw.slice(match[0].length).replace(/^\r?\n/, ''),
  };
}

function joinFrontmatter(fm: string, body: string): string {
  const cleanFm = fm.trim();
  const cleanBody = body.replace(/\n+$/, '') + '\n';
  if (!cleanFm) return cleanBody;
  return `${cleanFm}\n\n${cleanBody}`;
}

function applyBodyToEditor(body: string) {
  if (!editor.value) {
    pendingBody.value = body;
    return;
  }
  pendingBody.value = null;
  isProgrammaticUpdate = true;
  editor.value.commands.setContent(body, false);
  isProgrammaticUpdate = false;
}

const editor = useEditor({
  extensions: [
    StarterKit.configure({
      heading: { levels: [1, 2, 3, 4] },
    }),
    TaskList,
    TaskItem.configure({ nested: true }),
    Link.configure({
      openOnClick: false,
      autolink: true,
      linkOnPaste: true,
      HTMLAttributes: { rel: 'noopener noreferrer' },
    }),
    Placeholder.configure({
      placeholder: 'Начни писать… Поддерживаются #, ##, -, 1., [ ], ``` и **жирный**',
    }),
    Table.configure({ resizable: false }),
    TableRow,
    TableHeader,
    TableCell,
    Markdown.configure({
      html: true,
      tightLists: true,
      bulletListMarker: '-',
      linkify: true,
      breaks: false,
      transformPastedText: true,
      transformCopiedText: true,
    }),
  ],
  editorProps: {
    attributes: {
      class: 'tiptap-doc',
      spellcheck: 'true',
    },
    handleClick(_view, _pos, event) {
      const target = event.target as HTMLElement | null;
      const anchor = target?.closest('a') as HTMLAnchorElement | null;
      if (anchor && (event.metaKey || event.ctrlKey)) {
        const href = anchor.getAttribute('href');
        if (href && /^https?:\/\//i.test(href)) {
          event.preventDefault();
          api.openExternal(href);
          return true;
        }
      }
      return false;
    },
  },
  onCreate() {
    if (pendingBody.value !== null) {
      applyBodyToEditor(pendingBody.value);
    }
  },
  onUpdate() {
    if (isProgrammaticUpdate) return;
    markDirty();
  },
});

watch(editor, (ed) => {
  if (ed && pendingBody.value !== null) {
    applyBodyToEditor(pendingBody.value);
  }
});

function getCurrentFullMarkdown(): string {
  if (mode.value === 'source') {
    return sourceDraft.value;
  }
  const body = (editor.value?.storage as any)?.markdown?.getMarkdown?.() ?? '';
  return joinFrontmatter(frontmatter.value, body);
}

function markDirty() {
  dirty.value = true;
  saveStatus.value = 'dirty';
  window.clearTimeout(autoSaveTimer);
  autoSaveTimer = window.setTimeout(() => {
    if (dirty.value && activePath.value) {
      persist(false);
    }
  }, 900);
}

async function persist(showToastMsg = false) {
  const path = activePath.value;
  if (!path) return;
  window.clearTimeout(autoSaveTimer);
  const full = getCurrentFullMarkdown();
  if (full === lastDiskContent.value) {
    dirty.value = false;
    saveStatus.value = 'saved';
    return;
  }
  saving.value = true;
  saveStatus.value = 'saving';
  try {
    await api.writeTextFile(path, full);
    lastDiskContent.value = full;
    dirty.value = false;
    saveStatus.value = 'saved';
    if (showToastMsg) {
      emit('toast', 'Сохранено на диск');
    }
    emit('saved');
  } catch (err) {
    saveStatus.value = 'dirty';
    emit('toast', `Ошибка сохранения: ${err}`);
  } finally {
    saving.value = false;
  }
}

async function loadDoc(d: DocEntry | null, isSamePath = false) {
  const token = ++loadToken;
  window.clearTimeout(autoSaveTimer);
  if (!isSamePath && dirty.value && activePath.value) {
    await persist(false);
  }

  showLinkInput.value = false;
  if (!d || d.kind === 'pdf') {
    activePath.value = d?.path || '';
    frontmatter.value = '';
    sourceDraft.value = '';
    lastDiskContent.value = '';
    dirty.value = false;
    saveStatus.value = 'idle';
    applyBodyToEditor('');
    return;
  }

  loading.value = !isSamePath;
  try {
    const raw = await api.readTextFile(d.path);
    if (token !== loadToken) return;
    if (isSamePath && raw === lastDiskContent.value) {
      return;
    }
    activePath.value = d.path;
    lastDiskContent.value = raw;
    sourceDraft.value = raw;
    const { fm, body } = splitFrontmatter(raw);
    frontmatter.value = fm;
    showFrontmatter.value = false;
    dirty.value = false;
    saveStatus.value = 'idle';

    loading.value = false;
    await nextTick();
    if (token !== loadToken) return;
    applyBodyToEditor(body);
  } catch (err) {
    emit('toast', `Не удалось прочитать файл: ${err}`);
  } finally {
    if (token === loadToken) {
      loading.value = false;
    }
  }
}

watch(
  () => [props.doc?.path, props.doc?.modifiedMs] as const,
  ([newPath], oldVal) => {
    const oldPath = oldVal?.[0];
    const isSamePath = !!newPath && newPath === oldPath;
    if (isSamePath && (dirty.value || saving.value)) return;
    loadDoc(props.doc, isSamePath);
  },
  { immediate: true },
);

function switchMode(next: 'wysiwyg' | 'source') {
  if (mode.value === next) return;
  showLinkInput.value = false;
  if (next === 'source') {
    sourceDraft.value = getCurrentFullMarkdown();
    mode.value = 'source';
  } else {
    const { fm, body } = splitFrontmatter(sourceDraft.value);
    frontmatter.value = fm;
    mode.value = 'wysiwyg';
    nextTick(() => applyBodyToEditor(body));
  }
}

function openLinkBar() {
  if (!editor.value) return;
  const existing = editor.value.getAttributes('link').href || '';
  linkUrl.value = existing;
  showLinkInput.value = !showLinkInput.value;
}

function applyLink() {
  if (!editor.value) return;
  const url = linkUrl.value.trim();
  if (!url) {
    editor.value.chain().focus().unsetLink().run();
  } else {
    const normalized = /^https?:\/\/|^mailto:/i.test(url) ? url : `https://${url}`;
    editor.value.chain().focus().extendMarkRange('link').setLink({ href: normalized }).run();
  }
  showLinkInput.value = false;
}

function insertTable() {
  editor.value?.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run();
}

function onSourceKeydown(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.code === 'KeyS') {
    e.preventDefault();
    persist(true);
    return;
  }
  if (e.key === 'Tab') {
    e.preventDefault();
    const el = e.target as HTMLTextAreaElement;
    const start = el.selectionStart;
    const end = el.selectionEnd;
    sourceDraft.value = sourceDraft.value.slice(0, start) + '  ' + sourceDraft.value.slice(end);
    markDirty();
    requestAnimationFrame(() => {
      el.selectionStart = el.selectionEnd = start + 2;
    });
  }
}

function onContainerKeydown(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.code === 'KeyS') {
    e.preventDefault();
    persist(true);
  }
}

onBeforeUnmount(() => {
  window.clearTimeout(autoSaveTimer);
  if (dirty.value && activePath.value) {
    persist(false);
  }
});
</script>

<template>
  <main class="col-detail doc-viewer" v-if="doc" @keydown="onContainerKeydown">
    <div
      v-if="warning"
      style="padding:10px 14px; border-radius:10px; background:rgba(251,113,133,0.12); border:1px solid rgba(251,113,133,0.35); color:var(--warn-text); font-size:12.5px; line-height:1.45;"
    >
      {{ warning }}
    </div>

    <!-- Header only for PDF (markdown docs use H1 inside editor + unified toolbar below) -->
    <div v-if="doc.kind === 'pdf'" class="doc-head">
      <div style="min-width: 0;">
        <h1 class="doc-title">{{ doc.title }}</h1>
      </div>
      <div class="doc-actions">
        <button class="icon-act" title="Открыть PDF" @click="api.openExternal(doc.path)">
          <svg viewBox="0 0 24 24"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>
        </button>
        <button class="icon-act" title="Открыть папку с файлом" @click="api.openInFinder(doc.path)">
          <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
        </button>
        <button class="icon-act" style="color:#fda4af;" title="Удалить" @click="emit('delete', doc)">
          <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
        </button>
      </div>
    </div>

    <div v-if="doc.kind === 'pdf'" class="muted" style="font-size: 13px;">
      PDF-документ. Нажми иконку ↗ сверху, чтобы открыть в Просмотре, или 📁 чтобы показать в Finder.
    </div>

    <template v-else>
      <!-- Unified single-bar Toolbar + Mode Switch + Actions (no duplicate title or useless path!) -->
      <div class="md-toolbar">
        <template v-if="mode === 'wysiwyg' && editor">
          <div class="tb-group">
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('heading', { level: 1 }) }"
              title="Заголовок H1 (# )"
              @click="editor.chain().focus().toggleHeading({ level: 1 }).run()"
            >H1</button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('heading', { level: 2 }) }"
              title="Заголовок H2 (## )"
              @click="editor.chain().focus().toggleHeading({ level: 2 }).run()"
            >H2</button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('heading', { level: 3 }) }"
              title="Заголовок H3 (### )"
              @click="editor.chain().focus().toggleHeading({ level: 3 }).run()"
            >H3</button>
          </div>

          <span class="tb-sep" />

          <div class="tb-group">
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('bold') }"
              title="Жирный (⌘B)"
              @click="editor.chain().focus().toggleBold().run()"
            ><strong>B</strong></button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('italic') }"
              title="Курсив (⌘I)"
              @click="editor.chain().focus().toggleItalic().run()"
            ><em>I</em></button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('strike') }"
              title="Зачёркнутый"
              @click="editor.chain().focus().toggleStrike().run()"
            ><s>S</s></button>
            <button
              class="tb-btn mono"
              :class="{ active: editor.isActive('code') }"
              title="Инлайн-код (⌘E)"
              @click="editor.chain().focus().toggleCode().run()"
            >&lt;/&gt;</button>
          </div>

          <span class="tb-sep" />

          <div class="tb-group">
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('bulletList') }"
              title="Маркированный список (- )"
              @click="editor.chain().focus().toggleBulletList().run()"
            >• Список</button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('orderedList') }"
              title="Нумерованный список (1. )"
              @click="editor.chain().focus().toggleOrderedList().run()"
            >1. Список</button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('taskList') }"
              title="Чеклист ([ ] )"
              @click="editor.chain().focus().toggleTaskList().run()"
            >☑ Чеклист</button>
          </div>

          <span class="tb-sep" />

          <div class="tb-group">
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('blockquote') }"
              title="Цитата (> )"
              @click="editor.chain().focus().toggleBlockquote().run()"
            >❝</button>
            <button
              class="tb-btn mono"
              :class="{ active: editor.isActive('codeBlock') }"
              title="Блок кода (```)"
              @click="editor.chain().focus().toggleCodeBlock().run()"
            >{ }</button>
            <button
              class="tb-btn"
              :class="{ active: editor.isActive('link') || showLinkInput }"
              title="Ссылка (⌘+клик открывает в браузере)"
              @click="openLinkBar"
            >🔗</button>
            <button
              class="tb-btn"
              title="Вставить таблицу 3×3"
              @click="insertTable"
            >⊞</button>
            <button
              class="tb-btn"
              title="Разделитель (---)"
              @click="editor.chain().focus().setHorizontalRule().run()"
            >―</button>
          </div>
        </template>

        <div style="margin-left:auto; display:inline-flex; align-items:center; gap:6px;">
          <span v-if="saveStatus === 'saving'" class="save-badge">Сохраняю…</span>
          <span v-else-if="saveStatus === 'dirty'" class="save-badge save-badge-dirty" title="Нажми ⌘S или подожди секунду">Изменено</span>
          <span v-else-if="saveStatus === 'saved'" class="save-badge save-badge-ok">Сохранено ✓</span>
          <button
            v-if="dirty"
            class="btn-primary"
            style="padding:3px 9px; font-size:11.5px;"
            @click="persist(true)"
          >Сохранить</button>
          <div class="mode-switch" style="padding:2px;">
            <button
              class="mode-pill"
              style="padding:3px 8px; font-size:11px;"
              :class="{ 'work-active': mode === 'wysiwyg' }"
              @click="switchMode('wysiwyg')"
            >Редактор</button>
            <button
              class="mode-pill mono"
              style="padding:3px 8px; font-size:10.5px;"
              :class="{ 'work-active': mode === 'source' }"
              title="Редактировать исходный Markdown (включая YAML frontmatter)"
              @click="switchMode('source')"
            >.md</button>
          </div>
          <button
            class="icon-act"
            style="width:26px; height:26px;"
            title="Открыть во внешнем редакторе"
            @click="api.openExternal(doc.path)"
          >
            <svg viewBox="0 0 24 24"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>
          </button>
          <button
            v-if="!compactHead"
            class="icon-act"
            style="width:26px; height:26px;"
            title="Открыть папку с файлом"
            @click="api.openInFinder(doc.path)"
          >
            <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
          </button>
          <button
            v-if="!compactHead && doc.kind !== 'rules'"
            class="icon-act"
            style="width:26px; height:26px; color:#fda4af;"
            title="Удалить"
            @click="emit('delete', doc)"
          >
            <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
          </button>
        </div>
      </div>

      <!-- Inline Link Input Bar -->
      <div v-if="showLinkInput && mode === 'wysiwyg'" class="link-bar">
        <input
          v-model="linkUrl"
          class="search-input"
          style="margin:0; flex:1;"
          placeholder="https://…"
          @keydown.enter.prevent="applyLink"
          @keydown.esc.prevent="showLinkInput = false"
          autofocus
        />
        <button class="btn-primary" style="padding:5px 11px; font-size:12px;" @click="applyLink">Применить</button>
        <button class="btn-ghost" style="padding:5px 10px; font-size:12px;" @click="linkUrl = ''; applyLink()">Убрать</button>
      </div>

      <!-- Preserved YAML Frontmatter Pill -->
      <div v-if="frontmatter && mode === 'wysiwyg'" class="fm-box">
        <button class="fm-toggle" @click="showFrontmatter = !showFrontmatter">
          <span class="mono">YAML frontmatter</span>
          <span class="muted">{{ showFrontmatter ? 'Свернуть ▲' : 'Показать ▼' }}</span>
        </button>
        <textarea
          v-if="showFrontmatter"
          v-model="frontmatter"
          class="fm-area"
          rows="5"
          @input="markDirty"
        />
      </div>

      <div v-if="loading" class="muted" style="font-size: 13px;">Загрузка…</div>

      <EditorContent v-show="mode === 'wysiwyg' && !loading" :editor="editor" class="tiptap-wrap" />

      <textarea
        v-show="mode === 'source' && !loading"
        v-model="sourceDraft"
        class="editor-area"
        spellcheck="false"
        @input="markDirty"
        @keydown="onSourceKeydown"
      />
    </template>
  </main>

  <main class="col-detail" v-else>
    <div class="muted" style="margin: auto; font-size: 13px;">Выбери файл слева для просмотра</div>
  </main>
</template>
