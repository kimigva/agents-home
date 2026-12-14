<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { marked } from 'marked';
import { api } from './api';
import DocViewer from './components/DocViewer.vue';
import type {
  ArtifactEntry,
  CoreOverview,
  DocEntry,
  McpEntry,
  MockupEntry,
  ProjectSummary,
  TaskEntry,
  TaskResource,
  VaultInfo,
} from './types';

type ViewMode = 'onboarding' | 'launcher' | 'work' | 'life';
type WorkTab = 'core' | 'projects' | 'artifacts' | 'mockups';
type CoreCat = 'memory' | 'skills' | 'mcp' | 'rules' | 'harnesses';
type ProjTab = 'tasks' | 'memory' | 'skills' | 'artifacts' | 'mockups';
type TaskSubTab = 'context' | 'resources' | 'artifacts' | 'mockups';
type LifeCat = 'health' | 'preferences' | 'constraints' | 'profile';
type TabKind = 'home' | 'work' | 'life' | 'project' | 'task' | 'artifact' | 'mockup';

interface ArtifactViewerState {
  entry: ArtifactEntry;
  url: string;
  mdHtml: string;
  mobile: boolean;
}

interface MockupViewerState {
  entry: MockupEntry;
  url: string;
}

interface NavSnapshot {
  view: Exclude<ViewMode, 'onboarding'>;
  workTab: WorkTab;
  coreCat: CoreCat | null;
  projTab: ProjTab | null;
  selectedProjectId: string;
  taskFilter: 'active' | 'archived';
  selectedTaskId: string;
  taskSubTab: TaskSubTab;
  lifeCat: LifeCat | null;
  selectedDocPath: string;
  selectedMcpName: string;
  artifactId: string | null;
  mockupId: string | null;
}

interface BrowserTab {
  id: string;
  pinned: boolean;
  badge: 'new' | 'updated' | null;
  history: NavSnapshot[];
  historyIndex: number;
  artifact: ArtifactViewerState | null;
  mockup: MockupViewerState | null;
  title: string;
  kind: TabKind;
  lastActiveAt: number;
}

const vaultInfo = ref<VaultInfo | null>(null);
const vaultBusy = ref(false);
const overview = ref<CoreOverview | null>(null);
const theme = ref<'dark' | 'light'>((localStorage.getItem('agent_home_theme') as 'dark' | 'light') || 'dark');
const view = ref<ViewMode>('onboarding');

function applyTheme(next: 'dark' | 'light') {
  theme.value = next;
  document.documentElement.setAttribute('data-theme', next);
  localStorage.setItem('agent_home_theme', next);
}

function toggleTheme() {
  applyTheme(theme.value === 'dark' ? 'light' : 'dark');
}
const workTab = ref<WorkTab>('core');
const coreCat = ref<CoreCat | null>(null);
const projTab = ref<ProjTab | null>(null);
const taskFilter = ref<'active' | 'archived'>('active');
const selectedTaskId = ref<string>('');
const taskSubTab = ref<TaskSubTab>('context');
const serverBaseUrl = ref<string>('');
const lifeCat = ref<LifeCat | null>(null);

const COVER_PRESETS: Array<{ id: string; label: string; css?: string; image?: string; video?: string }> = [
  { id: 'indigo', label: 'Индиго', css: 'radial-gradient(circle at 20% 20%, rgba(99, 102, 241, 0.78), transparent 56%), linear-gradient(135deg, #1e1b4b 0%, #0f172a 100%)' },
  { id: 'emerald', label: 'Изумруд', css: 'radial-gradient(circle at 80% 18%, rgba(52, 211, 153, 0.72), transparent 56%), linear-gradient(135deg, #064e3b 0%, #0f172a 100%)' },
  { id: 'violet', label: 'Фиолет', css: 'radial-gradient(circle at 22% 20%, rgba(168, 85, 247, 0.74), transparent 56%), linear-gradient(135deg, #3b0764 0%, #0f172a 100%)' },
  { id: 'amber', label: 'Янтарь', css: 'radial-gradient(circle at 80% 22%, rgba(245, 158, 11, 0.72), transparent 56%), linear-gradient(135deg, #451a03 0%, #1c1917 100%)' },
  { id: 'sky', label: 'Океан', css: 'radial-gradient(circle at 75% 22%, rgba(56, 189, 248, 0.72), transparent 56%), linear-gradient(135deg, #0c4a6e 0%, #0f172a 100%)' },
  { id: 'rose', label: 'Рубин', css: 'radial-gradient(circle at 20% 22%, rgba(244, 63, 94, 0.74), transparent 56%), linear-gradient(135deg, #4c0519 0%, #18181b 100%)' },
  { id: 'slate', label: 'Графит', css: 'radial-gradient(circle at 50% 0%, rgba(148, 163, 184, 0.42), transparent 60%), linear-gradient(135deg, #1e293b 0%, #090d16 100%)' },
  { id: 'twilight', label: '▶ Сумерки', image: '/bg-work-landscape.jpg', video: 'bg-work-loop.mp4' },
  { id: 'day', label: '▶ День', image: '/bg-day-landscape.jpg', video: 'bg-day-loop.mp4' },
];

const bgVideoSrc = computed(() => {
  if (!serverBaseUrl.value) return '';
  return `${serverBaseUrl.value}/app-asset/${theme.value === 'light' ? 'bg-day-loop.mp4' : 'bg-work-loop.mp4'}`;
});

function isVideoExt(path: string): boolean {
  return /\.(mp4|webm|mov)$/i.test(path);
}

function projectCoverVideoUrl(p: ProjectSummary): string {
  if (!serverBaseUrl.value) return '';
  if (p.cover.startsWith('file:')) {
    const rel = p.cover.slice('file:'.length);
    if (isVideoExt(rel)) return `${vaultFileUrl(rel)}?v=${coverVersion.value}`;
    return '';
  }
  if (p.cover.startsWith('preset:')) {
    const presetId = p.cover.slice('preset:'.length);
    const preset = COVER_PRESETS.find((x) => x.id === presetId);
    if (preset?.video) return `${serverBaseUrl.value}/app-asset/${preset.video}`;
  }
  return '';
}

function projectCoverPoster(p: ProjectSummary): string {
  if (p.cover.startsWith('preset:')) {
    const preset = COVER_PRESETS.find((x) => x.id === p.cover.slice('preset:'.length));
    if (preset?.image) return preset.image;
  }
  return '';
}

const coverVersion = ref(0);
const coverModalProject = ref<ProjectSummary | null>(null);
const draggingProjId = ref<string | null>(null);
const dragGhost = ref<{ name: string; x: number; y: number } | null>(null);
let suppressProjClick = false;

function hashString(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i += 1) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return h;
}

function activeCoverPresetId(p: ProjectSummary): string {
  if (p.cover.startsWith('preset:')) return p.cover.slice('preset:'.length);
  if (p.cover.startsWith('file:')) return '__file__';
  return COVER_PRESETS[hashString(p.id) % 6].id;
}

function projectCoverStyle(p: ProjectSummary): Record<string, string> {
  if (p.cover.startsWith('file:')) {
    const rel = p.cover.slice('file:'.length);
    const url = vaultFileUrl(rel);
    if (url) return { backgroundImage: `url("${url}?v=${coverVersion.value}")` };
  }
  const presetId = p.cover.startsWith('preset:')
    ? p.cover.slice('preset:'.length)
    : COVER_PRESETS[hashString(p.id) % 6].id;
  const preset = COVER_PRESETS.find((x) => x.id === presetId) || COVER_PRESETS[0];
  if (preset.image) return { backgroundImage: `url("${preset.image}")` };
  return { background: preset.css || '' };
}

function shortLocalPath(localPath: string): string {
  if (!localPath.trim()) return 'Без папки на диске';
  const parts = localPath.replace(/\/+$/, '').split('/').filter(Boolean);
  if (parts.length <= 2) return localPath;
  return `…/${parts.slice(-2).join('/')}`;
}

async function selectCoverPreset(p: ProjectSummary, presetId: string) {
  const val = `preset:${presetId}`;
  try {
    await api.setProjectCover(p.id, val);
    p.cover = val;
    if (coverModalProject.value?.id === p.id) coverModalProject.value = { ...p };
    showToast('Задник обновлён');
  } catch (err) {
    showToast(`Ошибка смены задника: ${err}`);
  }
}

async function pickCustomCover(p: ProjectSummary) {
  try {
    const val = await api.pickProjectCoverImage(p.id);
    if (!val) return;
    p.cover = val;
    coverVersion.value += 1;
    if (coverModalProject.value?.id === p.id) coverModalProject.value = { ...p };
    await refresh(true);
    showToast('Картинка установлена');
  } catch (err) {
    showToast(`Ошибка загрузки картинки: ${err}`);
  }
}

function onProjClick(id: string) {
  if (suppressProjClick) {
    suppressProjClick = false;
    return;
  }
  openProject(id);
}

function onProjPointerDown(p: ProjectSummary, e: PointerEvent) {
  if (e.button !== 0) return;
  const target = e.target as HTMLElement | null;
  if (target?.closest('button, .doc-actions')) return;

  const startX = e.clientX;
  const startY = e.clientY;
  const fromId = p.id;
  let didDrag = false;
  let changed = false;

  const onMove = (ev: PointerEvent) => {
    const dx = ev.clientX - startX;
    const dy = ev.clientY - startY;
    if (!didDrag && Math.hypot(dx, dy) < 6) return;

    if (!didDrag) {
      didDrag = true;
      draggingProjId.value = fromId;
      document.body.style.cursor = 'grabbing';
    }
    dragGhost.value = { name: p.name, x: ev.clientX + 14, y: ev.clientY + 14 };

    const els = document.elementsFromPoint(ev.clientX, ev.clientY);
    const cardEl = els.find((el) => el instanceof HTMLElement && el.dataset.projId) as HTMLElement | undefined;
    const overId = cardEl?.dataset.projId;
    if (overId && overId !== fromId && overview.value) {
      const list = [...overview.value.projects];
      const fromIdx = list.findIndex((item) => item.id === fromId);
      const toIdx = list.findIndex((item) => item.id === overId);
      if (fromIdx !== -1 && toIdx !== -1 && fromIdx !== toIdx) {
        const [moved] = list.splice(fromIdx, 1);
        list.splice(toIdx, 0, moved);
        overview.value.projects = list;
        changed = true;
      }
    }
  };

  const onUp = async () => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', onUp);
    document.body.style.cursor = '';
    draggingProjId.value = null;
    dragGhost.value = null;

    if (didDrag) {
      suppressProjClick = true;
      window.setTimeout(() => (suppressProjClick = false), 80);
      if (changed && overview.value) {
        try {
          await api.reorderProjects(overview.value.projects.map((item) => item.id));
        } catch (err) {
          showToast(`Не удалось сохранить порядок: ${err}`);
          await refresh(true);
        }
      }
    }
  };

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', onUp);
}

const lifeCatLabel = computed(() => {
  if (lifeCat.value === 'health') return 'Здоровье и анализы';
  if (lifeCat.value === 'preferences') return 'Предпочтения';
  if (lifeCat.value === 'constraints') return 'Ограничения';
  if (lifeCat.value === 'profile') return 'Бытовой профиль';
  return '';
});

const coreCatLabel = computed(() => {
  if (coreCat.value === 'memory') return 'Память';
  if (coreCat.value === 'skills') return 'Скиллы';
  if (coreCat.value === 'mcp') return 'MCP конфиг';
  if (coreCat.value === 'rules') return 'AGENTS.md';
  if (coreCat.value === 'harnesses') return 'Харнесы';
  return '';
});

const selectedDoc = ref<DocEntry | null>(null);
const selectedMcp = ref<McpEntry | null>(null);
const selectedProjectId = ref<string>('');
const projectFilter = ref<string>('all');
const listFilter = ref('');

// Embedded viewers (synced with active tab)
const openArtifact = ref<ArtifactViewerState | null>(null);
const openMockup = ref<MockupViewerState | null>(null);

// Browser-like tabs engine
let tabSeq = 0;
function nextTabId(): string {
  tabSeq += 1;
  return `tab_${Date.now()}_${tabSeq}`;
}

function defaultLauncherSnapshot(): NavSnapshot {
  return {
    view: 'launcher',
    workTab: 'core',
    coreCat: null,
    projTab: null,
    selectedProjectId: '',
    taskFilter: 'active',
    selectedTaskId: '',
    taskSubTab: 'context',
    lifeCat: null,
    selectedDocPath: '',
    selectedMcpName: '',
    artifactId: null,
    mockupId: null,
  };
}

function makeFreshTab(snap?: NavSnapshot, pinned = false): BrowserTab {
  const s = snap ? { ...snap } : defaultLauncherSnapshot();
  return {
    id: nextTabId(),
    pinned,
    badge: null,
    history: [s],
    historyIndex: 0,
    artifact: null,
    mockup: null,
    title: s.view === 'launcher' ? 'Новая вкладка' : 'Agents Home',
    kind: s.view === 'launcher' ? 'home' : 'work',
    lastActiveAt: Date.now(),
  };
}

const initialTab = makeFreshTab();
const tabs = ref<BrowserTab[]>([initialTab]);
const activeTabId = ref<string>(initialTab.id);
const closedTabs = ref<BrowserTab[]>([]);
const agentOpenMode = ref<'background' | 'focus'>(
  (localStorage.getItem('agent_home_agent_open_mode') as 'background' | 'focus') || 'background'
);
const showTabsMenu = ref(false);
const tabCtxMenu = ref<{ tabId: string; x: number; y: number } | null>(null);
const tabStripRef = ref<HTMLElement | null>(null);
const agentToast = ref<{ kicker: string; title: string; tabId: string } | null>(null);
let agentToastTimer: number | undefined;
let isRestoringNav = false;

function setAgentOpenMode(mode: 'background' | 'focus') {
  agentOpenMode.value = mode;
  localStorage.setItem('agent_home_agent_open_mode', mode);
}

function showAgentToast(kicker: string, title: string, tabId: string) {
  agentToast.value = { kicker, title, tabId };
  window.clearTimeout(agentToastTimer);
  agentToastTimer = window.setTimeout(() => {
    agentToast.value = null;
  }, 5500);
}

const activeTab = computed<BrowserTab>(() => {
  return tabs.value.find((t) => t.id === activeTabId.value) || tabs.value[0];
});

const activeTabHasViewer = computed(() => Boolean(activeTab.value?.artifact || activeTab.value?.mockup));

const canGoBack = computed(() => (activeTab.value?.historyIndex || 0) > 0);
const canGoForward = computed(() => {
  const t = activeTab.value;
  return Boolean(t && t.historyIndex < t.history.length - 1);
});

// Keep up to 12 most recently used viewer tabs alive in DOM (v-show preserves iframe scroll/zoom!)
const liveViewerTabs = computed<BrowserTab[]>(() => {
  const withViewer = tabs.value.filter((t) => t.artifact || t.mockup);
  if (withViewer.length <= 12) return withViewer;
  const sorted = [...withViewer].sort((a, b) => {
    if (a.id === activeTabId.value) return -1;
    if (b.id === activeTabId.value) return 1;
    return b.lastActiveAt - a.lastActiveAt;
  });
  const keepIds = new Set(sorted.slice(0, 12).map((t) => t.id));
  return withViewer.filter((t) => keepIds.has(t.id));
});

const openArtifactTabMap = computed(() => {
  const map = new Map<string, string>();
  for (const t of tabs.value) {
    if (t.artifact) map.set(t.artifact.entry.id, t.id);
  }
  return map;
});

const openMockupTabMap = computed(() => {
  const map = new Map<string, string>();
  for (const t of tabs.value) {
    if (t.mockup) map.set(t.mockup.entry.id, t.id);
  }
  return map;
});

function captureCurrentSnapshot(): NavSnapshot {
  const v: Exclude<ViewMode, 'onboarding'> = view.value === 'onboarding' ? 'launcher' : view.value;
  return {
    view: v,
    workTab: workTab.value,
    coreCat: coreCat.value,
    projTab: projTab.value,
    selectedProjectId: selectedProjectId.value,
    taskFilter: taskFilter.value,
    selectedTaskId: selectedTaskId.value,
    taskSubTab: taskSubTab.value,
    lifeCat: lifeCat.value,
    selectedDocPath: selectedDoc.value?.path || '',
    selectedMcpName: selectedMcp.value?.name || '',
    artifactId: openArtifact.value?.entry.id || null,
    mockupId: openMockup.value?.entry.id || null,
  };
}

function snapshotKey(s: NavSnapshot): string {
  if (s.artifactId) return `art:${s.artifactId}`;
  if (s.mockupId) return `mock:${s.mockupId}`;
  if (s.view === 'launcher') return 'launcher';
  if (s.view === 'life') return `life:${s.lifeCat || ''}:${s.selectedDocPath}`;
  if (s.workTab === 'projects') {
    return `proj:${s.selectedProjectId}:${s.projTab || ''}:${s.selectedTaskId}:${s.taskSubTab}:${s.selectedDocPath}`;
  }
  if (s.workTab === 'core') {
    return `core:${s.coreCat || ''}:${s.selectedDocPath}:${s.selectedMcpName}`;
  }
  return `work:${s.workTab}`;
}

function deriveTabMeta(s: NavSnapshot, art: ArtifactViewerState | null, mock: MockupViewerState | null): { title: string; kind: TabKind } {
  if (art) return { title: art.entry.title, kind: 'artifact' };
  if (mock) return { title: mock.entry.name, kind: 'mockup' };
  if (s.view === 'launcher') return { title: 'Новая вкладка', kind: 'home' };
  if (s.view === 'life') {
    if (s.lifeCat === 'health') return { title: 'Здоровье и анализы', kind: 'life' };
    if (s.lifeCat === 'preferences') return { title: 'Предпочтения', kind: 'life' };
    if (s.lifeCat === 'constraints') return { title: 'Ограничения', kind: 'life' };
    if (s.lifeCat === 'profile') return { title: 'Бытовой профиль', kind: 'life' };
    return { title: 'Жизнь', kind: 'life' };
  }
  if (s.workTab === 'projects') {
    if (s.selectedProjectId && overview.value) {
      const p = overview.value.projects.find((x) => x.id === s.selectedProjectId);
      if (p) {
        if (s.projTab === 'tasks' && s.selectedTaskId) {
          const t = p.tasks.find((x) => x.id === s.selectedTaskId);
          if (t) return { title: `${t.id} ${t.title}`, kind: 'task' };
        }
        return { title: p.name, kind: 'project' };
      }
    }
    return { title: 'Проекты', kind: 'project' };
  }
  if (s.workTab === 'artifacts') return { title: 'Артефакты', kind: 'artifact' };
  if (s.workTab === 'mockups') return { title: 'Макеты', kind: 'mockup' };
  if (s.coreCat === 'memory') return { title: 'Память', kind: 'work' };
  if (s.coreCat === 'skills') return { title: 'Скиллы', kind: 'work' };
  if (s.coreCat === 'mcp') return { title: 'MCP конфиг', kind: 'work' };
  if (s.coreCat === 'rules') return { title: 'AGENTS.md', kind: 'work' };
  if (s.coreCat === 'harnesses') return { title: 'Харнесы', kind: 'work' };
  return { title: 'Core', kind: 'work' };
}

function findArtifactById(id: string): ArtifactEntry | null {
  if (!overview.value) return null;
  return (
    overview.value.artifacts.find((a) => a.id === id) ||
    overview.value.projects.flatMap((p) => p.tasks.flatMap((t) => t.artifacts)).find((a) => a.id === id) ||
    null
  );
}

function findMockupById(id: string): MockupEntry | null {
  if (!overview.value) return null;
  return (
    overview.value.mockups.find((m) => m.id === id) ||
    overview.value.projects.flatMap((p) => p.tasks.flatMap((t) => t.mockups)).find((m) => m.id === id) ||
    null
  );
}

async function buildArtifactState(a: ArtifactEntry, bustCache = false, keepMobile = false): Promise<ArtifactViewerState> {
  const baseUrl = await api.ensureMockupsServer();
  serverBaseUrl.value = baseUrl;
  const isUnderArtifacts = a.relPath.startsWith('artifacts/');
  const subPath = isUnderArtifacts ? a.relPath.replace(/^artifacts\//, '') : a.relPath;
  const prefix = isUnderArtifacts ? 'artifacts' : 'vault-file';
  const encoded = subPath.split('/').map(encodeURIComponent).join('/');
  const url = `${baseUrl}/${prefix}/${encoded}${bustCache ? `?t=${Date.now()}` : ''}`;
  let mdHtml = '';
  if (!a.isHtml) {
    const raw = await api.readTextFile(a.path);
    const parsed = marked.parse(raw) as string;
    const dirParts = subPath.split('/').slice(0, -1).map(encodeURIComponent);
    const baseDir = `${baseUrl}/${prefix}/${dirParts.join('/')}`;
    mdHtml = parsed.replace(/src="(?!https?:|data:|\/)([^"]+)"/g, (_, p: string) => {
      const clean = p.replace(/^\.\//, '');
      return `src="${baseDir}/${clean}${bustCache ? `?t=${Date.now()}` : ''}"`;
    });
  }
  return { entry: a, url, mdHtml, mobile: keepMobile };
}

async function buildMockupState(m: MockupEntry, bustCache = false): Promise<MockupViewerState> {
  const baseUrl = await api.ensureMockupsServer();
  serverBaseUrl.value = baseUrl;
  const url = `${baseUrl}/?project=${encodeURIComponent(m.id)}${bustCache ? `&t=${Date.now()}` : ''}`;
  return { entry: m, url };
}

function updateTabMeta(tab: BrowserTab) {
  const snap = tab.history[tab.historyIndex] || defaultLauncherSnapshot();
  const meta = deriveTabMeta(snap, tab.artifact, tab.mockup);
  tab.title = meta.title;
  tab.kind = meta.kind;
}

function syncActiveTabSnapshot(pushHistory = true) {
  if (isRestoringNav || view.value === 'onboarding') return;
  const tab = activeTab.value;
  if (!tab) return;
  const snap = captureCurrentSnapshot();
  tab.artifact = openArtifact.value;
  tab.mockup = openMockup.value;
  const cur = tab.history[tab.historyIndex];
  if (!cur || snapshotKey(cur) !== snapshotKey(snap)) {
    if (pushHistory) {
      tab.history = tab.history.slice(0, tab.historyIndex + 1);
      tab.history.push(snap);
      if (tab.history.length > 40) {
        tab.history.shift();
      }
      tab.historyIndex = tab.history.length - 1;
    } else {
      tab.history[tab.historyIndex] = snap;
    }
  } else {
    tab.history[tab.historyIndex] = snap;
  }
  updateTabMeta(tab);
}

async function applySnapshotToActiveState(tab: BrowserTab, snap: NavSnapshot) {
  isRestoringNav = true;
  try {
    view.value = snap.view;
    workTab.value = snap.workTab;
    coreCat.value = snap.coreCat;
    projTab.value = snap.projTab;
    selectedProjectId.value = snap.selectedProjectId;
    taskFilter.value = snap.taskFilter;
    selectedTaskId.value = snap.selectedTaskId;
    taskSubTab.value = snap.taskSubTab;
    lifeCat.value = snap.lifeCat;

    if (snap.artifactId) {
      if (tab.artifact && tab.artifact.entry.id === snap.artifactId) {
        openArtifact.value = tab.artifact;
      } else {
        const found = findArtifactById(snap.artifactId);
        if (found) {
          const st = await buildArtifactState(found, false, false);
          tab.artifact = st;
          openArtifact.value = st;
        } else {
          tab.artifact = null;
          openArtifact.value = null;
        }
      }
      tab.mockup = null;
      openMockup.value = null;
    } else if (snap.mockupId) {
      if (tab.mockup && tab.mockup.entry.id === snap.mockupId) {
        openMockup.value = tab.mockup;
      } else {
        const found = findMockupById(snap.mockupId);
        if (found) {
          const st = await buildMockupState(found, false);
          tab.mockup = st;
          openMockup.value = st;
        } else {
          tab.mockup = null;
          openMockup.value = null;
        }
      }
      tab.artifact = null;
      openArtifact.value = null;
    } else {
      tab.artifact = null;
      tab.mockup = null;
      openArtifact.value = null;
      openMockup.value = null;
    }

    if (overview.value && snap.selectedDocPath) {
      const allDocs = [
        ...overview.value.memory,
        ...overview.value.skills,
        ...overview.value.personal,
        ...(overview.value.agentsMd ? [overview.value.agentsMd] : []),
        ...overview.value.projects.flatMap((p) => [...p.memory, ...p.skills]),
      ];
      selectedDoc.value = allDocs.find((d) => d.path === snap.selectedDocPath) || null;
    } else {
      syncDefaultSelection(true);
    }

    if (overview.value && snap.selectedMcpName) {
      selectedMcp.value = overview.value.mcp.find((m) => m.name === snap.selectedMcpName) || overview.value.mcp[0] || null;
    }
    updateTabMeta(tab);
  } finally {
    window.setTimeout(() => {
      isRestoringNav = false;
    }, 0);
  }
}

async function activateTab(tabId: string) {
  showTabsMenu.value = false;
  tabCtxMenu.value = null;
  const target = tabs.value.find((t) => t.id === tabId);
  if (!target) return;
  if (target.id === activeTabId.value) {
    target.badge = null;
    return;
  }
  syncActiveTabSnapshot(false);
  activeTabId.value = target.id;
  target.badge = null;
  target.lastActiveAt = Date.now();
  const snap = target.history[target.historyIndex] || defaultLauncherSnapshot();
  await applySnapshotToActiveState(target, snap);
}

async function openNewTab(snap?: NavSnapshot, activate = true): Promise<BrowserTab> {
  showTabsMenu.value = false;
  tabCtxMenu.value = null;
  const tab = makeFreshTab(snap);
  tabs.value.push(tab);
  if (activate) {
    await activateTab(tab.id);
  }
  return tab;
}

async function goBack() {
  const tab = activeTab.value;
  if (!tab || tab.historyIndex <= 0) return;
  tab.historyIndex -= 1;
  const snap = tab.history[tab.historyIndex];
  await applySnapshotToActiveState(tab, snap);
}

async function goForward() {
  const tab = activeTab.value;
  if (!tab || tab.historyIndex >= tab.history.length - 1) return;
  tab.historyIndex += 1;
  const snap = tab.history[tab.historyIndex];
  await applySnapshotToActiveState(tab, snap);
}

function exitViewerToSection(kind: 'artifacts' | 'mockups', projectId?: string) {
  openArtifact.value = null;
  openMockup.value = null;
  view.value = 'work';
  if (projectId && overview.value?.projects.some((p) => p.id === projectId)) {
    workTab.value = 'projects';
    selectedProjectId.value = projectId;
    projTab.value = kind;
  } else {
    workTab.value = kind;
    projectFilter.value = 'all';
  }
}

async function closeTab(tabId: string, force = false) {
  tabCtxMenu.value = null;
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  if (idx < 0) return;
  const target = tabs.value[idx];
  if (target.pinned && !force) return;

  closedTabs.value.unshift(target);
  if (closedTabs.value.length > 15) closedTabs.value.pop();

  if (tabs.value.length === 1) {
    const fresh = makeFreshTab();
    tabs.value = [fresh];
    activeTabId.value = fresh.id;
    await applySnapshotToActiveState(fresh, fresh.history[0]);
    return;
  }

  const wasActive = target.id === activeTabId.value;
  tabs.value.splice(idx, 1);
  if (wasActive) {
    const next = tabs.value[Math.min(idx, tabs.value.length - 1)];
    activeTabId.value = next.id;
    next.badge = null;
    next.lastActiveAt = Date.now();
    await applySnapshotToActiveState(next, next.history[next.historyIndex] || defaultLauncherSnapshot());
  }
}

async function reopenClosedTab() {
  const popped = closedTabs.value.shift();
  if (!popped) return;
  popped.id = nextTabId();
  popped.badge = null;
  tabs.value.push(popped);
  await activateTab(popped.id);
}

function togglePinTab(tabId: string) {
  tabCtxMenu.value = null;
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  if (idx < 0) return;
  const tab = tabs.value[idx];
  tab.pinned = !tab.pinned;
  // Keep pinned tabs grouped on the left like Chrome
  const pinned = tabs.value.filter((t) => t.pinned);
  const unpinned = tabs.value.filter((t) => !t.pinned);
  tabs.value = [...pinned, ...unpinned];
}

async function duplicateTab(tabId: string) {
  tabCtxMenu.value = null;
  const src = tabs.value.find((t) => t.id === tabId);
  if (!src) return;
  const snap = src.history[src.historyIndex] || defaultLauncherSnapshot();
  const copy = makeFreshTab({ ...snap }, false);
  if (src.artifact) copy.artifact = { ...src.artifact };
  if (src.mockup) copy.mockup = { ...src.mockup };
  updateTabMeta(copy);
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  tabs.value.splice(idx + 1, 0, copy);
  await activateTab(copy.id);
}

async function closeOtherTabs(keepTabId: string) {
  tabCtxMenu.value = null;
  showTabsMenu.value = false;
  const kept = tabs.value.filter((t) => t.id === keepTabId || t.pinned);
  if (kept.length === 0) return;
  tabs.value = kept;
  if (!kept.some((t) => t.id === activeTabId.value)) {
    await activateTab(kept[0].id);
  }
}

async function closeTabsToRight(tabId: string) {
  tabCtxMenu.value = null;
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  if (idx < 0) return;
  const kept = tabs.value.filter((t, i) => i <= idx || t.pinned);
  tabs.value = kept;
  if (!kept.some((t) => t.id === activeTabId.value)) {
    await activateTab(kept[kept.length - 1].id);
  }
}

async function closeAllUnpinnedTabs() {
  showTabsMenu.value = false;
  const kept = tabs.value.filter((t) => t.pinned);
  if (kept.length === 0) {
    const fresh = makeFreshTab();
    tabs.value = [fresh];
    activeTabId.value = fresh.id;
    await applySnapshotToActiveState(fresh, fresh.history[0]);
  } else {
    tabs.value = kept;
    if (!kept.some((t) => t.id === activeTabId.value)) {
      await activateTab(kept[0].id);
    }
  }
}

async function reloadTab(tabId: string) {
  tabCtxMenu.value = null;
  const tab = tabs.value.find((t) => t.id === tabId);
  if (!tab) return;
  if (tab.artifact) {
    const st = await buildArtifactState(tab.artifact.entry, true, tab.artifact.mobile);
    tab.artifact = st;
    if (tab.id === activeTabId.value) openArtifact.value = st;
    showToast('Артефакт обновлён');
  } else if (tab.mockup) {
    const st = await buildMockupState(tab.mockup.entry, true);
    tab.mockup = st;
    if (tab.id === activeTabId.value) openMockup.value = st;
    showToast('Макет обновлён');
  } else {
    await reloadAll();
  }
}

function openTabExternal(tabId: string) {
  tabCtxMenu.value = null;
  const tab = tabs.value.find((t) => t.id === tabId);
  if (!tab) return;
  if (tab.artifact) api.openExternal(tab.artifact.entry.path);
  else if (tab.mockup) api.openExternal(tab.mockup.url);
}

function revealTabInFinder(tabId: string) {
  tabCtxMenu.value = null;
  const tab = tabs.value.find((t) => t.id === tabId);
  if (!tab) return;
  if (tab.artifact) api.openInFinder(tab.artifact.entry.path);
  else if (tab.mockup) api.openInFinder(tab.mockup.entry.dirPath);
}

function openTabContextMenu(tabId: string, e: MouseEvent) {
  showTabsMenu.value = false;
  const maxX = Math.max(12, window.innerWidth - 250);
  const maxY = Math.max(12, window.innerHeight - 310);
  tabCtxMenu.value = {
    tabId,
    x: Math.min(e.clientX, maxX),
    y: Math.min(e.clientY, maxY),
  };
}

function onTabStripWheel(e: WheelEvent) {
  const el = tabStripRef.value;
  if (!el) return;
  if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
    el.scrollLeft += e.deltaY;
  }
}

// Modals
const showCmdK = ref(false);
const cmdQuery = ref('');
const showAddProject = ref(false);
const newProj = ref({ name: '', repoUrl: '', localPath: '' });
const showEditProject = ref(false);
const editProj = ref({ id: '', name: '', repoUrl: '', localPath: '', description: '' });
const showAddNote = ref<{ dir: string; label: string } | null>(null);
const newNote = ref({ title: '', filename: '' });
const showAddSkill = ref<{ dir: string; label: string } | null>(null);
const newSkill = ref({ name: '', description: '' });
const showAddMcp = ref(false);
const newMcp = ref({ name: '', command: '' });
const showAddArtifact = ref(false);
const newArtifact = ref({ title: '', project: 'general' });
const showAddMockup = ref(false);
const newMockup = ref({ name: '', project: 'agent-home' });
const showAddTask = ref(false);
const newTaskTitle = ref('');
const newTaskId = ref('');
const showAddTaskArtifact = ref(false);
const newTaskArtifactTitle = ref('');
const showAddTaskMockup = ref(false);
const newTaskMockupName = ref('');
const confirmDelete = ref<{ title: string; text: string; run: () => Promise<void> } | null>(null);

// Toast & clock
const toastMsg = ref('');
let toastTimer: number | undefined;
function showToast(msg: string) {
  toastMsg.value = msg;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toastMsg.value = ''), 2400);
}

const clockText = ref('');
function updateClock() {
  clockText.value = new Date().toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' });
}
let clockInt: number | undefined;

async function refresh(keepCurrent = false) {
  try {
    const data = await api.getCoreOverview();
    overview.value = data;
    if (!serverBaseUrl.value) {
      api.ensureMockupsServer().then((u) => (serverBaseUrl.value = u)).catch(() => {});
    }
    syncDefaultSelection(keepCurrent);
  } catch (err) {
    showToast(`Ошибка загрузки: ${err}`);
  }
}

function pickDoc(list: DocEntry[], keepCurrent: boolean): DocEntry | null {
  if (keepCurrent && selectedDoc.value) {
    const same = list.find((d) => d.path === selectedDoc.value?.path);
    if (same) return same;
  }
  return list[0] || null;
}

function syncDefaultSelection(keepCurrent = false) {
  if (!overview.value) return;
  if (view.value === 'work' && workTab.value === 'core') {
    if (coreCat.value === 'memory') selectedDoc.value = pickDoc(overview.value.memory, keepCurrent);
    else if (coreCat.value === 'skills') selectedDoc.value = pickDoc(overview.value.skills, keepCurrent);
    else if (coreCat.value === 'rules') selectedDoc.value = overview.value.agentsMd;
    else if (coreCat.value === 'mcp') {
      const same = keepCurrent && selectedMcp.value ? overview.value.mcp.find((m) => m.name === selectedMcp.value?.name) : null;
      selectedMcp.value = same || overview.value.mcp[0] || null;
    }
  } else if (view.value === 'life' && lifeCat.value) {
    const list = overview.value.personal.filter((p) => p.category === lifeCat.value);
    selectedDoc.value = pickDoc(list, keepCurrent);
  } else if (view.value === 'work' && workTab.value === 'projects') {
    const p = currentProject.value;
    if (p) {
      if (projTab.value === 'tasks') {
        const list = p.tasks.filter((t) => (taskFilter.value === 'archived' ? t.archived : !t.archived));
        const same = keepCurrent && selectedTaskId.value ? list.find((t) => t.id === selectedTaskId.value) : null;
        selectedTaskId.value = same ? same.id : (list[0]?.id || '');
      } else if (projTab.value === 'memory') selectedDoc.value = pickDoc(p.memory, keepCurrent);
      else if (projTab.value === 'skills') selectedDoc.value = pickDoc(p.skills, keepCurrent);
    }
  }
}

async function reloadAll() {
  await refresh(true);
  showToast('Обновлено с диска');
}

watch([view, workTab, coreCat, lifeCat, selectedProjectId, projTab, taskFilter], () => {
  listFilter.value = '';
  if (!isRestoringNav) syncDefaultSelection();
});

watch(
  [view, workTab, coreCat, lifeCat, selectedProjectId, projTab, selectedTaskId, taskSubTab, selectedDoc, selectedMcp, openArtifact, openMockup],
  () => {
    syncActiveTabSnapshot(true);
  },
  { flush: 'post' }
);

const currentProject = computed<ProjectSummary | null>(() => {
  if (!overview.value || !selectedProjectId.value) return null;
  return overview.value.projects.find((p) => p.id === selectedProjectId.value) || null;
});

const projectTasksFiltered = computed<TaskEntry[]>(() => {
  const p = currentProject.value;
  if (!p) return [];
  return p.tasks.filter((t) => (taskFilter.value === 'archived' ? t.archived : !t.archived));
});

const currentTask = computed<TaskEntry | null>(() => {
  const list = projectTasksFiltered.value;
  if (list.length === 0) return null;
  return list.find((t) => t.id === selectedTaskId.value) || list[0] || null;
});

function openProject(id: string) {
  selectedProjectId.value = id;
  projTab.value = null;
  taskFilter.value = 'active';
  taskSubTab.value = 'context';
  selectedTaskId.value = '';
}

function vaultFileUrl(relPath: string) {
  if (!serverBaseUrl.value) return '';
  const encoded = relPath.split('/').map(encodeURIComponent).join('/');
  return `${serverBaseUrl.value}/vault-file/${encoded}`;
}

function formatBytes(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}

const coreDocList = computed<DocEntry[]>(() => {
  if (!overview.value) return [];
  const base =
    coreCat.value === 'memory'
      ? overview.value.memory
      : coreCat.value === 'skills'
        ? overview.value.skills
        : coreCat.value === 'rules' && overview.value.agentsMd
          ? [overview.value.agentsMd]
          : [];
  const q = listFilter.value.trim().toLowerCase();
  if (!q) return base;
  return base.filter((d) => d.title.toLowerCase().includes(q) || d.filename.toLowerCase().includes(q));
});

const filteredMcp = computed(() => {
  if (!overview.value) return [];
  const q = listFilter.value.trim().toLowerCase();
  if (!q) return overview.value.mcp;
  return overview.value.mcp.filter((m) => m.name.toLowerCase().includes(q));
});

const filteredLifeDocs = computed(() => {
  if (!overview.value || !lifeCat.value) return [];
  const base = overview.value.personal.filter((d) => d.category === lifeCat.value);
  const q = listFilter.value.trim().toLowerCase();
  if (!q) return base;
  return base.filter((d) => d.title.toLowerCase().includes(q) || d.filename.toLowerCase().includes(q));
});

const filteredProjectDocs = computed(() => {
  const p = currentProject.value;
  if (!p) return [];
  const base = projTab.value === 'memory' ? p.memory : p.skills;
  const q = listFilter.value.trim().toLowerCase();
  if (!q) return base;
  return base.filter((d) => d.title.toLowerCase().includes(q) || d.filename.toLowerCase().includes(q));
});

const filteredProjects = computed(() => {
  if (!overview.value) return [];
  const q = listFilter.value.trim().toLowerCase();
  if (!q) return overview.value.projects;
  return overview.value.projects.filter((p) => p.name.toLowerCase().includes(q));
});

const artifactProjects = computed(() => {
  if (!overview.value) return [];
  return Array.from(new Set(overview.value.artifacts.map((a) => a.project)));
});

const mockupProjects = computed(() => {
  if (!overview.value) return [];
  return Array.from(new Set(overview.value.mockups.map((m) => m.project)));
});

const filteredArtifacts = computed(() => {
  if (!overview.value) return [];
  const q = listFilter.value.trim().toLowerCase();
  return overview.value.artifacts.filter((a) => {
    if (projectFilter.value !== 'all' && a.project !== projectFilter.value) return false;
    if (q && !a.title.toLowerCase().includes(q) && !a.project.toLowerCase().includes(q)) return false;
    return true;
  });
});

const filteredMockups = computed(() => {
  if (!overview.value) return [];
  const q = listFilter.value.trim().toLowerCase();
  return overview.value.mockups.filter((m) => {
    if (projectFilter.value !== 'all' && m.project !== projectFilter.value) return false;
    if (q && !m.name.toLowerCase().includes(q) && !m.project.toLowerCase().includes(q)) return false;
    return true;
  });
});

interface RecentItem {
  id: string;
  title: string;
  entity: string;
  tagClass: string;
  modifiedMs: number;
  open: () => void;
}

const recents = computed<RecentItem[]>(() => {
  if (!overview.value) return [];
  const items: RecentItem[] = [];
  for (const m of overview.value.mockups) {
    items.push({
      id: `m_${m.id}`,
      title: m.name,
      entity: 'Макет',
      tagClass: 'pill-work',
      modifiedMs: m.modifiedMs,
      open: () => openMockupInside(m),
    });
  }
  for (const a of overview.value.artifacts) {
    items.push({
      id: `a_${a.id}`,
      title: a.title,
      entity: 'Артефакт',
      tagClass: '',
      modifiedMs: a.modifiedMs,
      open: () => openArtifactInside(a),
    });
  }
  for (const d of overview.value.personal) {
    items.push({
      id: `p_${d.id}`,
      title: d.title,
      entity: d.category === 'health' ? 'Анализы' : 'Личное',
      tagClass: 'pill-life',
      modifiedMs: d.modifiedMs,
      open: () => {
        view.value = 'life';
        lifeCat.value = (d.category as LifeCat) || 'health';
        selectedDoc.value = d;
      },
    });
  }
  for (const d of overview.value.memory) {
    items.push({
      id: `mem_${d.id}`,
      title: d.title,
      entity: 'Память',
      tagClass: 'pill-green',
      modifiedMs: d.modifiedMs,
      open: () => {
        view.value = 'work';
        workTab.value = 'core';
        coreCat.value = 'memory';
        selectedDoc.value = d;
      },
    });
  }
  return items.sort((a, b) => b.modifiedMs - a.modifiedMs).slice(0, 5);
});

const cmdResults = computed(() => {
  if (!overview.value) return [];
  const q = cmdQuery.value.trim().toLowerCase();
  const pool: RecentItem[] = [...recents.value];
  const seen = new Set(pool.map((x) => x.id));

  for (const p of overview.value.projects) {
    const id = `proj_${p.id}`;
    if (seen.has(id)) continue;
    seen.add(id);
    pool.push({
      id,
      title: p.name,
      entity: 'Проект',
      tagClass: 'pill-green',
      modifiedMs: 0,
      open: () => {
        view.value = 'work';
        workTab.value = 'projects';
        openProject(p.id);
      },
    });
  }
  for (const s of overview.value.skills) {
    const id = `sk_${s.id}`;
    if (seen.has(id)) continue;
    seen.add(id);
    pool.push({
      id,
      title: s.title,
      entity: 'Скилл',
      tagClass: 'pill-work',
      modifiedMs: s.modifiedMs,
      open: () => {
        view.value = 'work';
        workTab.value = 'core';
        coreCat.value = 'skills';
        selectedDoc.value = s;
      },
    });
  }
  if (!q) return pool.slice(0, 8);
  return pool.filter((i) => i.title.toLowerCase().includes(q) || i.entity.toLowerCase().includes(q)).slice(0, 10);
});

async function openArtifactInside(a: ArtifactEntry, bustCache = false, inNewTab = false) {
  try {
    if (inNewTab) {
      const existingId = openArtifactTabMap.value.get(a.id);
      if (existingId) {
        const existing = tabs.value.find((t) => t.id === existingId);
        if (existing) {
          if (bustCache) {
            existing.artifact = await buildArtifactState(a, true, existing.artifact?.mobile || false);
            if (existing.id === activeTabId.value) openArtifact.value = existing.artifact;
          }
          await activateTab(existing.id);
          return;
        }
      }
      const snap: NavSnapshot = {
        ...defaultLauncherSnapshot(),
        view: 'work',
        workTab: 'artifacts',
        artifactId: a.id,
      };
      const tab = makeFreshTab(snap);
      tab.artifact = await buildArtifactState(a, bustCache, false);
      updateTabMeta(tab);
      tabs.value.push(tab);
      await activateTab(tab.id);
      return;
    }

    const st = await buildArtifactState(a, bustCache, openArtifact.value?.entry.id === a.id ? openArtifact.value.mobile : false);
    openMockup.value = null;
    openArtifact.value = st;
    if (activeTab.value) {
      activeTab.value.mockup = null;
      activeTab.value.artifact = st;
    }
  } catch (err) {
    showToast(`Не удалось открыть артефакт: ${err}`);
  }
}

async function reloadOpenArtifact() {
  if (!openArtifact.value) return;
  await openArtifactInside(openArtifact.value.entry, true);
  showToast('Артефакт обновлён');
}

async function openMockupInside(m: MockupEntry, bustCache = false, inNewTab = false) {
  try {
    if (inNewTab) {
      const existingId = openMockupTabMap.value.get(m.id);
      if (existingId) {
        const existing = tabs.value.find((t) => t.id === existingId);
        if (existing) {
          if (bustCache) {
            existing.mockup = await buildMockupState(m, true);
            if (existing.id === activeTabId.value) openMockup.value = existing.mockup;
          }
          await activateTab(existing.id);
          return;
        }
      }
      const snap: NavSnapshot = {
        ...defaultLauncherSnapshot(),
        view: 'work',
        workTab: 'mockups',
        mockupId: m.id,
      };
      const tab = makeFreshTab(snap);
      tab.mockup = await buildMockupState(m, bustCache);
      updateTabMeta(tab);
      tabs.value.push(tab);
      await activateTab(tab.id);
      return;
    }

    const st = await buildMockupState(m, bustCache);
    openArtifact.value = null;
    openMockup.value = st;
    if (activeTab.value) {
      activeTab.value.artifact = null;
      activeTab.value.mockup = st;
    }
  } catch (err) {
    showToast(`Не удалось запустить движок макетов: ${err}`);
  }
}

async function reloadOpenMockup() {
  if (!openMockup.value) return;
  await openMockupInside(openMockup.value.entry, true);
  showToast('Макет обновлён');
}

async function openMockupExternal(m: MockupEntry) {
  try {
    const baseUrl = await api.ensureMockupsServer();
    await api.openExternal(`${baseUrl}/?project=${encodeURIComponent(m.id)}`);
  } catch (err) {
    showToast(`Не удалось открыть макет: ${err}`);
  }
}

async function pickProjectFolder(target: 'new' | 'edit') {
  try {
    const chosen = await api.pickVaultFolder('Выберите локальную папку проекта');
    if (!chosen) return;
    if (target === 'new') {
      newProj.value.localPath = chosen;
      if (!newProj.value.name.trim()) {
        const folderName = chosen.split('/').filter(Boolean).pop() || '';
        if (folderName) newProj.value.name = folderName;
      }
    } else {
      editProj.value.localPath = chosen;
    }
  } catch (err) {
    showToast(`Ошибка выбора папки: ${err}`);
  }
}

async function submitAddProject() {
  try {
    await api.createProject(newProj.value.name, newProj.value.repoUrl, newProj.value.localPath);
    showAddProject.value = false;
    newProj.value = { name: '', repoUrl: '', localPath: '' };
    await refresh();
    showToast('Проект создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

function openEditProjectModal(proj?: ProjectSummary | null) {
  const p = proj || currentProject.value;
  if (!p) return;
  editProj.value = { id: p.id, name: p.name, repoUrl: p.repoUrl, localPath: p.localPath, description: p.description || '' };
  showEditProject.value = true;
}

async function submitAddTask() {
  const p = currentProject.value;
  if (!p || !newTaskTitle.value.trim()) return;
  try {
    const id = await api.createProjectTask(p.id, newTaskTitle.value, newTaskId.value);
    showAddTask.value = false;
    newTaskTitle.value = '';
    newTaskId.value = '';
    taskFilter.value = 'active';
    await refresh(true);
    selectedTaskId.value = id;
    taskSubTab.value = 'context';
    showToast(`Задача ${id} создана`);
  } catch (err) {
    showToast(`${err}`);
  }
}

async function copyTaskId(id: string) {
  try {
    await navigator.clipboard.writeText(id);
    showToast(`ID «${id}» скопирован`);
  } catch {
    showToast(id);
  }
}

async function toggleArchiveTask(t: TaskEntry) {
  const p = currentProject.value;
  if (!p) return;
  try {
    await api.setTaskArchived(p.id, t.id, !t.archived);
    await refresh(true);
    showToast(t.archived ? 'Задача возвращена из архива' : 'Задача убрана в архив');
  } catch (err) {
    showToast(`${err}`);
  }
}

function askDeleteTask(t: TaskEntry) {
  confirmDelete.value = {
    title: `Удалить задачу «${t.title}»?`,
    text: `Папка задачи (${t.relDir}) со всеми ресурсами и артефактами будет удалена с диска.`,
    run: async () => {
      await api.deletePath(t.dirPath, false);
      selectedTaskId.value = '';
      await refresh(true);
      showToast('Задача удалена');
    },
  };
}

async function pickAndAddTaskResource() {
  const p = currentProject.value;
  const t = currentTask.value;
  if (!p || !t) return;
  try {
    const fname = await api.addTaskResource(p.id, t.id);
    if (fname) {
      await refresh(true);
      showToast(`Файл «${fname}» добавлен`);
    }
  } catch (err) {
    showToast(`${err}`);
  }
}

function askDeleteTaskResource(r: TaskResource) {
  confirmDelete.value = {
    title: `Удалить файл «${r.name}»?`,
    text: `Файл будет удалён из папки ресурсов задачи.`,
    run: async () => {
      await api.deletePath(r.path, false);
      await refresh(true);
      showToast('Файл удалён');
    },
  };
}

async function submitAddTaskArtifact() {
  const p = currentProject.value;
  const t = currentTask.value;
  if (!p || !t || !newTaskArtifactTitle.value.trim()) return;
  try {
    await api.createTaskArtifact(p.id, t.id, newTaskArtifactTitle.value);
    showAddTaskArtifact.value = false;
    newTaskArtifactTitle.value = '';
    await refresh(true);
    showToast('Артефакт задачи создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddTaskMockup() {
  const p = currentProject.value;
  const t = currentTask.value;
  if (!p || !t || !newTaskMockupName.value.trim()) return;
  try {
    await api.createTaskMockup(p.id, t.id, newTaskMockupName.value);
    showAddTaskMockup.value = false;
    newTaskMockupName.value = '';
    await refresh(true);
    showToast('Макет задачи создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitEditProject() {
  try {
    await api.updateProject(editProj.value.id, editProj.value.name, editProj.value.repoUrl, editProj.value.localPath, editProj.value.description);
    showEditProject.value = false;
    await refresh(true);
    showToast('Проект обновлён');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function confirmDeleteProject() {
  try {
    await api.deleteProject(editProj.value.id);
    showEditProject.value = false;
    selectedProjectId.value = '';
    await refresh();
    showToast('Проект удалён из списка');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddNote() {
  if (!showAddNote.value) return;
  const title = newNote.value.title.trim();
  if (!title) return;
  const slug =
    newNote.value.filename.trim() ||
    title
      .toLowerCase()
      .replace(/[^a-zа-я0-9_-]+/gi, '-')
      .replace(/^-+|-+$/g, '') ||
    `note-${Date.now()}`;
  const fname = slug.endsWith('.md') ? slug : `${slug}.md`;
  const fullPath = `${showAddNote.value.dir}/${fname}`;
  try {
    await api.writeTextFile(fullPath, `# ${title}\n\n`);
    showAddNote.value = null;
    newNote.value = { title: '', filename: '' };
    await refresh();
    showToast('Файл создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddSkill() {
  if (!showAddSkill.value) return;
  if (!newSkill.value.name.trim()) return;
  try {
    await api.createSkill(showAddSkill.value.dir, newSkill.value.name, newSkill.value.description);
    showAddSkill.value = null;
    newSkill.value = { name: '', description: '' };
    await refresh();
    showToast('Скилл создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddMcp() {
  if (!newMcp.value.name.trim() || !newMcp.value.command.trim()) return;
  try {
    await api.upsertMcpServer(newMcp.value.name, newMcp.value.command);
    showAddMcp.value = false;
    newMcp.value = { name: '', command: '' };
    await refresh();
    showToast('MCP-сервер добавлен');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddArtifact() {
  if (!newArtifact.value.title.trim()) return;
  try {
    await api.createArtifact(newArtifact.value.title, newArtifact.value.project);
    showAddArtifact.value = false;
    newArtifact.value = { title: '', project: 'general' };
    await refresh();
    showToast('Артефакт создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

async function submitAddMockup() {
  if (!newMockup.value.name.trim()) return;
  try {
    await api.createMockupProject(newMockup.value.name, newMockup.value.project);
    showAddMockup.value = false;
    newMockup.value = { name: '', project: 'agent-home' };
    await refresh();
    showToast('Макет создан');
  } catch (err) {
    showToast(`${err}`);
  }
}

function askDeleteDoc(doc: DocEntry) {
  const isSkill = doc.kind === 'skill';
  confirmDelete.value = {
    title: isSkill ? `Удалить скилл «${doc.title}»?` : `Удалить «${doc.title}»?`,
    text: isSkill
      ? `Папка скилла (${doc.relPath}) будет удалена с диска.`
      : `Файл ${doc.relPath} будет удалён с диска.`,
    run: async () => {
      await api.deletePath(doc.path, isSkill);
      selectedDoc.value = null;
      await refresh();
      showToast('Удалено');
    },
  };
}

function askDeleteArtifact(a: ArtifactEntry) {
  const isIndexInFolder = a.path.endsWith('/index.html') || a.path.endsWith('/README.md');
  confirmDelete.value = {
    title: `Удалить артефакт «${a.title}»?`,
    text: `Будет удалён ${a.relPath} с диска.`,
    run: async () => {
      await api.deletePath(a.path, isIndexInFolder);
      for (const t of [...tabs.value]) {
        if (t.artifact?.entry.id === a.id) {
          t.artifact = null;
          await closeTab(t.id, true);
        }
      }
      if (openArtifact.value?.entry.id === a.id) openArtifact.value = null;
      await refresh();
      showToast('Артефакт удалён');
    },
  };
}

function askDeleteMockup(m: MockupEntry) {
  confirmDelete.value = {
    title: `Удалить макет «${m.name}»?`,
    text: `Вся папка макета и его комментарии будут удалены с диска.`,
    run: async () => {
      await api.deletePath(m.dirPath, false);
      for (const t of [...tabs.value]) {
        if (t.mockup?.entry.id === m.id) {
          t.mockup = null;
          await closeTab(t.id, true);
        }
      }
      if (openMockup.value?.entry.id === m.id) openMockup.value = null;
      await refresh();
      showToast('Макет удалён');
    },
  };
}

function askDeleteMcp(m: McpEntry) {
  confirmDelete.value = {
    title: `Удалить MCP «${m.name}»?`,
    text: `Запись «${m.name}» будет удалена из mcp/servers.json.`,
    run: async () => {
      await api.deleteMcpServer(m.name);
      selectedMcp.value = null;
      await refresh();
      showToast('MCP-сервер удалён');
    },
  };
}

async function runConfirmedDelete() {
  if (!confirmDelete.value) return;
  try {
    await confirmDelete.value.run();
    confirmDelete.value = null;
  } catch (err) {
    showToast(`Ошибка удаления: ${err}`);
  }
}

async function boot() {
  try {
    const info = await api.getVaultConfig();
    vaultInfo.value = info;
    if (info.vaultPath) {
      view.value = 'launcher';
      api.ensureMockupsServer().then((u) => (serverBaseUrl.value = u)).catch(() => {});
      await refresh();
    } else {
      view.value = 'onboarding';
    }
  } catch (err) {
    showToast(`Ошибка инициализации: ${err}`);
  }
}

async function selectVault(path: string) {
  vaultBusy.value = true;
  try {
    await api.setVaultPath(path);
    vaultInfo.value = await api.getVaultConfig();
    const fresh = makeFreshTab();
    tabs.value = [fresh];
    activeTabId.value = fresh.id;
    closedTabs.value = [];
    selectedProjectId.value = '';
    selectedDoc.value = null;
    selectedMcp.value = null;
    openArtifact.value = null;
    openMockup.value = null;
    await refresh();
    view.value = 'launcher';
    showToast('Хранилище открыто');
  } catch (err) {
    showToast(`Не удалось открыть хранилище: ${err}`);
  } finally {
    vaultBusy.value = false;
  }
}

async function pickExistingVault() {
  vaultBusy.value = true;
  try {
    const chosen = await api.pickVaultFolder();
    if (chosen) {
      await selectVault(chosen);
    }
  } catch (err) {
    showToast(`Ошибка выбора папки: ${err}`);
  } finally {
    vaultBusy.value = false;
  }
}

async function openVaultSwitcher() {
  try {
    vaultInfo.value = await api.getVaultConfig();
  } catch {
    // ignore
  }
  view.value = 'onboarding';
}

async function connectOneHarness(name: string) {
  try {
    const msg = await api.connectHarness(name);
    await refresh();
    showToast(msg);
  } catch (err) {
    showToast(`Ошибка подключения: ${err}`);
  }
}

async function connectAllHarnesses() {
  try {
    const msg = await api.connectAllHarnesses();
    await refresh();
    showToast(msg);
  } catch (err) {
    showToast(`Ошибка синхронизации: ${err}`);
  }
}

async function linkCurrentProject() {
  const p = currentProject.value;
  if (!p) return;
  try {
    const msg = await api.linkProjectRepo(p.id);
    await refresh();
    showToast(msg);
  } catch (err) {
    showToast(`${err}`);
  }
}

function isSkillConflicting(d: DocEntry, conflicts: string[]) {
  if (!conflicts || conflicts.length === 0) return false;
  const parts = d.relPath.split('/');
  const folder = parts.length >= 2 ? parts[parts.length - 2] : d.title;
  return conflicts.includes(folder);
}

function formatDate(ms: number) {
  if (!ms) return '—';
  return new Date(ms).toLocaleDateString('ru-RU', { day: '2-digit', month: 'short' });
}

function onGlobalKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (mod && e.code === 'KeyK') {
    e.preventDefault();
    showCmdK.value = !showCmdK.value;
    cmdQuery.value = '';
    return;
  }
  if (view.value !== 'onboarding' && mod && !e.altKey) {
    if (e.code === 'KeyT' && !e.shiftKey) {
      e.preventDefault();
      openNewTab();
      return;
    }
    if (e.code === 'KeyT' && e.shiftKey) {
      e.preventDefault();
      reopenClosedTab();
      return;
    }
    if (e.code === 'KeyW') {
      e.preventDefault();
      if (activeTab.value) closeTab(activeTab.value.id);
      return;
    }
    if (e.code === 'KeyR') {
      e.preventDefault();
      if (activeTab.value) reloadTab(activeTab.value.id);
      return;
    }
    if (e.code === 'BracketLeft' && !e.shiftKey) {
      e.preventDefault();
      goBack();
      return;
    }
    if (e.code === 'BracketRight' && !e.shiftKey) {
      e.preventDefault();
      goForward();
      return;
    }
    if (e.code === 'BracketLeft' && e.shiftKey) {
      e.preventDefault();
      const idx = tabs.value.findIndex((t) => t.id === activeTabId.value);
      if (idx >= 0 && tabs.value.length > 1) {
        activateTab(tabs.value[(idx - 1 + tabs.value.length) % tabs.value.length].id);
      }
      return;
    }
    if (e.code === 'BracketRight' && e.shiftKey) {
      e.preventDefault();
      const idx = tabs.value.findIndex((t) => t.id === activeTabId.value);
      if (idx >= 0 && tabs.value.length > 1) {
        activateTab(tabs.value[(idx + 1) % tabs.value.length].id);
      }
      return;
    }
    if (/^Digit[1-9]$/.test(e.code) && !e.shiftKey) {
      const n = Number(e.code.replace('Digit', ''));
      const target = n === 9 ? tabs.value[tabs.value.length - 1] : tabs.value[n - 1];
      if (target) {
        e.preventDefault();
        activateTab(target.id);
      }
      return;
    }
  }
  if (e.altKey && e.key === 'ArrowLeft') {
    e.preventDefault();
    goBack();
    return;
  }
  if (e.altKey && e.key === 'ArrowRight') {
    e.preventDefault();
    goForward();
    return;
  }
  if (e.key === 'Escape') {
    showCmdK.value = false;
    showTabsMenu.value = false;
    tabCtxMenu.value = null;
    showAddProject.value = false;
    showEditProject.value = false;
    showAddNote.value = null;
    showAddSkill.value = null;
    showAddMcp.value = false;
    showAddArtifact.value = false;
    showAddMockup.value = false;
    showAddTask.value = false;
    showAddTaskArtifact.value = false;
    showAddTaskMockup.value = false;
    coverModalProject.value = null;
    confirmDelete.value = null;
  }
}

function onWindowFocus() {
  if (overview.value && view.value !== 'onboarding') {
    refresh(true);
  }
}

const bgVideoRef = ref<HTMLVideoElement | null>(null);

function onVisibilityChange() {
  const v = bgVideoRef.value;
  if (!v) return;
  if (document.hidden) v.pause();
  else v.play().catch(() => {});
}

interface OpenTargetPayload {
  kind: 'mockup' | 'artifact' | 'task' | 'doc';
  id?: string;
  dirPath?: string;
  path?: string;
  projectId?: string;
  taskId?: string;
}

function isEmptyNewTab(tab: BrowserTab | undefined): boolean {
  if (!tab) return false;
  const cur = tab.history[tab.historyIndex];
  return Boolean(cur && cur.view === 'launcher' && !tab.artifact && !tab.mockup && tab.history.length === 1);
}

async function openTargetInTabs(
  kind: 'mockup' | 'artifact' | 'task' | 'doc',
  matchFn: (t: BrowserTab) => boolean,
  snap: NavSnapshot,
  title: string,
  buildViewer?: () => Promise<{ artifact?: ArtifactViewerState | null; mockup?: MockupViewerState | null }>
) {
  // 1. Reuse existing open tab for the exact same entity (no duplicates!)
  const existing = tabs.value.find(matchFn);
  if (existing) {
    if (buildViewer) {
      const built = await buildViewer();
      if (built.artifact !== undefined) existing.artifact = built.artifact;
      if (built.mockup !== undefined) existing.mockup = built.mockup;
    }
    existing.history[existing.historyIndex] = snap;
    updateTabMeta(existing);
    if (existing.id === activeTabId.value) {
      await applySnapshotToActiveState(existing, snap);
      showToast(`Обновлено «${title}»`);
    } else if (agentOpenMode.value === 'focus') {
      await activateTab(existing.id);
      showToast(`Обновлено «${title}»`);
    } else {
      existing.badge = 'updated';
      showAgentToast('Агент обновил вкладку', title, existing.id);
    }
    return;
  }

  // 2. If active tab is a blank "Новая вкладка", open right inside it
  const cur = activeTab.value;
  if (cur && isEmptyNewTab(cur)) {
    if (buildViewer) {
      const built = await buildViewer();
      cur.artifact = built.artifact ?? null;
      cur.mockup = built.mockup ?? null;
    }
    cur.history.push(snap);
    cur.historyIndex = cur.history.length - 1;
    updateTabMeta(cur);
    await applySnapshotToActiveState(cur, snap);
    showToast(`Открыто «${title}»`);
    return;
  }

  // 3. Otherwise open in a brand-new tab so already open tabs are never closed!
  const newTab = makeFreshTab(snap);
  if (buildViewer) {
    const built = await buildViewer();
    newTab.artifact = built.artifact ?? null;
    newTab.mockup = built.mockup ?? null;
  }
  updateTabMeta(newTab);
  tabs.value.push(newTab);

  if (agentOpenMode.value === 'focus') {
    await activateTab(newTab.id);
    showToast(`Открыто в новой вкладке «${title}»`);
  } else {
    newTab.badge = 'new';
    showAgentToast(
      kind === 'mockup' ? 'Агент открыл макет в новой вкладке' : 'Агент открыл в новой вкладке',
      title,
      newTab.id
    );
  }
}

async function handleOpenTarget(payload: OpenTargetPayload) {
  await refresh(true);
  if (!overview.value) return;

  if (payload.kind === 'mockup') {
    const m =
      overview.value.mockups.find((x) => (payload.id && x.id === payload.id) || (payload.dirPath && x.dirPath === payload.dirPath)) ||
      overview.value.projects
        .flatMap((p) => p.tasks.flatMap((t) => t.mockups))
        .find((x) => (payload.id && x.id === payload.id) || (payload.dirPath && x.dirPath === payload.dirPath));
    if (m) {
      const snap: NavSnapshot = {
        ...defaultLauncherSnapshot(),
        view: 'work',
        workTab: 'mockups',
        mockupId: m.id,
      };
      await openTargetInTabs(
        'mockup',
        (t) => t.mockup?.entry.id === m.id,
        snap,
        m.name,
        async () => ({ artifact: null, mockup: await buildMockupState(m, true) })
      );
    }
    return;
  }

  if (payload.kind === 'artifact' && payload.path) {
    const a =
      overview.value.artifacts.find((x) => x.path === payload.path) ||
      overview.value.projects
        .flatMap((p) => p.tasks.flatMap((t) => t.artifacts))
        .find((x) => x.path === payload.path);
    if (a) {
      const snap: NavSnapshot = {
        ...defaultLauncherSnapshot(),
        view: 'work',
        workTab: 'artifacts',
        artifactId: a.id,
      };
      await openTargetInTabs(
        'artifact',
        (t) => t.artifact?.entry.id === a.id,
        snap,
        a.title,
        async () => {
          const prevTab = tabs.value.find((t) => t.artifact?.entry.id === a.id);
          return { artifact: await buildArtifactState(a, true, prevTab?.artifact?.mobile || false), mockup: null };
        }
      );
    }
    return;
  }

  if (payload.kind === 'task' && payload.projectId && payload.taskId) {
    const proj = overview.value.projects.find((p) => p.id === payload.projectId);
    const task = proj?.tasks.find((t) => t.id === payload.taskId);
    if (task) {
      const snap: NavSnapshot = {
        ...defaultLauncherSnapshot(),
        view: 'work',
        workTab: 'projects',
        selectedProjectId: payload.projectId,
        projTab: 'tasks',
        taskFilter: task.archived ? 'archived' : 'active',
        selectedTaskId: task.id,
        taskSubTab: 'context',
      };
      await openTargetInTabs(
        'task',
        (t) => {
          const s = t.history[t.historyIndex];
          return Boolean(s && !t.artifact && !t.mockup && s.selectedProjectId === payload.projectId && s.selectedTaskId === task.id && s.projTab === 'tasks');
        },
        snap,
        `${task.id} ${task.title}`
      );
    }
    return;
  }

  if (payload.kind === 'doc' && payload.path) {
    const p = payload.path;
    let snap: NavSnapshot | null = null;
    let title = 'Документ';
    const mem = overview.value.memory.find((d) => d.path === p);
    if (mem) {
      snap = { ...defaultLauncherSnapshot(), view: 'work', workTab: 'core', coreCat: 'memory', selectedDocPath: mem.path };
      title = mem.title;
    } else {
      const sk = overview.value.skills.find((d) => d.path === p);
      if (sk) {
        snap = { ...defaultLauncherSnapshot(), view: 'work', workTab: 'core', coreCat: 'skills', selectedDocPath: sk.path };
        title = sk.title;
      } else if (overview.value.agentsMd?.path === p) {
        snap = { ...defaultLauncherSnapshot(), view: 'work', workTab: 'core', coreCat: 'rules', selectedDocPath: p };
        title = 'AGENTS.md';
      } else {
        const pers = overview.value.personal.find((d) => d.path === p);
        if (pers) {
          snap = { ...defaultLauncherSnapshot(), view: 'life', lifeCat: (pers.category as LifeCat) || 'health', selectedDocPath: pers.path };
          title = pers.title;
        } else {
          for (const proj of overview.value.projects) {
            const pm = proj.memory.find((d) => d.path === p);
            if (pm) {
              snap = { ...defaultLauncherSnapshot(), view: 'work', workTab: 'projects', selectedProjectId: proj.id, projTab: 'memory', selectedDocPath: pm.path };
              title = pm.title;
              break;
            }
            const ps = proj.skills.find((d) => d.path === p);
            if (ps) {
              snap = { ...defaultLauncherSnapshot(), view: 'work', workTab: 'projects', selectedProjectId: proj.id, projTab: 'skills', selectedDocPath: ps.path };
              title = ps.title;
              break;
            }
          }
        }
      }
    }
    if (snap) {
      const targetSnap = snap;
      await openTargetInTabs(
        'doc',
        (t) => {
          const s = t.history[t.historyIndex];
          return Boolean(s && !t.artifact && !t.mockup && s.selectedDocPath === targetSnap.selectedDocPath);
        },
        targetSnap,
        title
      );
    }
  }
}

let unlistenOpenTarget: UnlistenFn | null = null;

onMounted(() => {
  applyTheme(theme.value);
  updateClock();
  clockInt = window.setInterval(updateClock, 15000);
  window.addEventListener('keydown', onGlobalKey);
  window.addEventListener('focus', onWindowFocus);
  document.addEventListener('visibilitychange', onVisibilityChange);
  listen<OpenTargetPayload>('core-open-target', (ev) => {
    handleOpenTarget(ev.payload).catch(() => {});
  })
    .then((fn) => (unlistenOpenTarget = fn))
    .catch(() => {});
  boot();
});

onUnmounted(() => {
  window.clearInterval(clockInt);
  window.removeEventListener('keydown', onGlobalKey);
  window.removeEventListener('focus', onWindowFocus);
  document.removeEventListener('visibilitychange', onVisibilityChange);
  if (unlistenOpenTarget) unlistenOpenTarget();
});
</script>

<template>
  <div class="scene">
    <div class="drag-strip" data-tauri-drag-region />
    <video
      v-if="bgVideoSrc"
      ref="bgVideoRef"
      :key="bgVideoSrc"
      class="scene-bg"
      :class="{ 'life-bg': view === 'life' && theme === 'dark' }"
      :src="bgVideoSrc"
      :poster="theme === 'light' ? '/bg-day-landscape.jpg' : '/bg-work-landscape.jpg'"
      autoplay
      loop
      muted
      playsinline
      preload="auto"
    />
    <img
      v-else
      class="scene-bg"
      :class="{ 'life-bg': view === 'life' && theme === 'dark' }"
      :src="theme === 'light' ? '/bg-day-landscape.jpg' : '/bg-work-landscape.jpg'"
      alt="Pixel Landscape"
    />
    <div class="scene-vignette" />

    <!-- ==================== ONBOARDING / VAULT PICKER ==================== -->
    <div v-if="view === 'onboarding'" class="launcher-center">
      <div class="onboard-card">
        <div class="onboard-head">
          <img src="/agent-familiar.jpg" alt="Agents Home" class="onboard-icon" />
          <div>
            <h1 class="onboard-title">Agents Home</h1>
            <div class="onboard-sub">Выбери папку-хранилище (Vault), в которой живут память, скиллы, проекты и макеты твоих агентов.</div>
          </div>
        </div>

        <div class="onboard-actions">
          <button
            v-if="vaultInfo?.detectedVaultPath && vaultInfo.detectedVaultPath !== vaultInfo.defaultVaultPath"
            class="onboard-opt onboard-opt-primary"
            :disabled="vaultBusy"
            @click="selectVault(vaultInfo.detectedVaultPath)"
          >
            <div>
              <div class="onboard-opt-title">Открыть найденное хранилище</div>
              <div class="onboard-opt-path mono">{{ vaultInfo.detectedVaultPath }}</div>
            </div>
            <span class="pill pill-green">Найдено →</span>
          </button>

          <button
            class="onboard-opt"
            :class="{ 'onboard-opt-primary': !vaultInfo?.detectedVaultPath }"
            :disabled="vaultBusy"
            @click="selectVault(vaultInfo?.defaultVaultPath || '~/agent-home')"
          >
            <div>
              <div class="onboard-opt-title">Создать новое хранилище</div>
              <div class="onboard-opt-path mono">{{ vaultInfo?.defaultVaultPath || '~/agent-home' }}</div>
            </div>
            <span class="pill pill-work">Создать →</span>
          </button>

          <button class="onboard-opt" :disabled="vaultBusy" @click="pickExistingVault">
            <div>
              <div class="onboard-opt-title">Открыть существующую папку…</div>
              <div class="onboard-opt-path">Выбрать любую папку или клонированный git-репозиторий через Finder</div>
            </div>
            <span class="pill">Finder →</span>
          </button>
        </div>

        <div class="onboard-foot">
          <span class="muted" style="font-size:11.5px;">Все данные остаются обычными файлами на твоём диске.</span>
          <button v-if="overview" class="btn-ghost" @click="view = 'launcher'">← Вернуться</button>
        </div>
      </div>

      <button class="theme-corner" @click="toggleTheme" :title="theme === 'dark' ? 'Включить светлую дневную тему' : 'Включить тёмную сумеречную тему'">
        <span>{{ theme === 'dark' ? '☀ Дневная тема' : '☾ Сумеречная тема' }}</span>
      </button>
    </div>

    <!-- ==================== BROWSER TAB BAR (shown whenever Vault is active) ==================== -->
    <div
      v-if="view !== 'onboarding'"
      class="tabbar-shell"
      :class="{ 'is-floating': view === 'launcher' && !activeTabHasViewer }"
      @click="tabCtxMenu = null"
    >
      <nav class="tabbar">
        <div
          ref="tabStripRef"
          class="tabbar-left"
          @wheel.passive="onTabStripWheel"
        >
          <div
            v-for="t in tabs"
            :key="t.id"
            class="tab-item"
            :class="{
              active: t.id === activeTabId,
              pinned: t.pinned,
              'has-new': t.badge === 'new',
              'has-updated': t.badge === 'updated',
            }"
            :title="t.title"
            @click="activateTab(t.id)"
            @auxclick.middle.prevent="closeTab(t.id)"
            @contextmenu.prevent="openTabContextMenu(t.id, $event)"
          >
            <!-- Kind icon -->
            <svg v-if="t.kind === 'mockup'" class="tab-icon" style="color:var(--green);" viewBox="0 0 24 24">
              <rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/>
              <rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>
            </svg>
            <svg v-else-if="t.kind === 'artifact'" class="tab-icon" style="color:var(--accent-work);" viewBox="0 0 24 24">
              <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>
            </svg>
            <svg v-else-if="t.kind === 'task'" class="tab-icon" style="color:var(--accent-life);" viewBox="0 0 24 24">
              <path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/>
            </svg>
            <svg v-else-if="t.kind === 'project'" class="tab-icon" style="color:var(--text-2);" viewBox="0 0 24 24">
              <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>
            </svg>
            <svg v-else-if="t.kind === 'life'" class="tab-icon" style="color:var(--accent-life);" viewBox="0 0 24 24">
              <path d="M12 21s-7-4.5-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 11c0 5.5-7 10-7 10z"/>
            </svg>
            <svg v-else-if="t.kind === 'home'" class="tab-icon" style="color:var(--accent-work);" viewBox="0 0 24 24">
              <circle cx="12" cy="12" r="9"/><path d="M12 8v8M8 12h8"/>
            </svg>
            <svg v-else class="tab-icon" style="color:var(--text-2);" viewBox="0 0 24 24">
              <path d="M3 10.5L12 3l9 7.5"/><path d="M5 9.5V20h14V9.5"/>
            </svg>

            <span v-if="!t.pinned" class="tab-label">{{ t.title }}</span>
            <span v-if="!t.pinned && t.badge === 'new'" class="tab-tag indigo">Новое</span>
            <span v-else-if="!t.pinned && t.badge === 'updated'" class="tab-tag green">Обновлено</span>
            <button
              v-if="!t.pinned"
              class="tab-close"
              title="Закрыть вкладку (⌘W)"
              @click.stop="closeTab(t.id)"
            >
              ×
            </button>
          </div>

          <button class="tab-add" title="Новая вкладка (⌘T)" @click="openNewTab()">+</button>
        </div>

        <div class="tabbar-right">
          <button
            class="tab-count-btn"
            :class="{ active: showTabsMenu }"
            title="Список всех открытых вкладок и настройки"
            @click.stop="showTabsMenu = !showTabsMenu; tabCtxMenu = null"
          >
            <span>Вкладки {{ tabs.length }}</span>
            <span>▾</span>
          </button>
        </div>
      </nav>
    </div>

    <!-- ==================== LAUNCHER (shown on active New Tab) ==================== -->
    <div v-if="view === 'launcher' && !activeTabHasViewer" class="launcher-center">
      <div class="launcher-time">{{ clockText }}</div>

      <button class="launcher-search" @click="showCmdK = true; cmdQuery = ''">
        <span>Найти файл памяти, скилл, проект, макет или анализы…</span>
        <span class="kbd">⌘K</span>
      </button>

      <div class="doors">
        <button class="door door-work" @click="view = 'work'; workTab = 'core'; coreCat = null; openArtifact = null; openMockup = null">
          <div class="door-kicker">
            <span style="color:var(--work-kicker);">Работа</span>
            <span class="muted">→</span>
          </div>
          <div class="door-title">Агенты и проекты</div>
          <div class="door-sub">Глобальный Core (память, скиллы, MCP), репозитории проектов, артефакты и макеты.</div>
        </button>

        <button class="door door-life" @click="view = 'life'; lifeCat = null; openArtifact = null; openMockup = null">
          <div class="door-kicker">
            <span style="color:var(--life-kicker);">Жизнь</span>
            <span class="muted">→</span>
          </div>
          <div class="door-title">Личный контекст</div>
          <div class="door-sub">Здоровье и анализы, ограничения, предпочтения и бытовые факты для агентов.</div>
        </button>
      </div>

      <div class="recents" v-if="recents.length > 0">
        <div class="recents-head">Недавние</div>
        <div class="recents-list">
          <button v-for="item in recents" :key="item.id" class="recent-row" @click="item.open()">
            <span class="recent-title">{{ item.title }}</span>
            <span class="pill" :class="item.tagClass">{{ item.entity }}</span>
          </button>
        </div>
      </div>

      <button v-if="overview" class="vault-corner" @click="openVaultSwitcher" :title="overview.agentHome">
        <span>📁 {{ overview.vaultName }}</span>
        <span class="muted">Сменить</span>
      </button>

      <button class="theme-corner" @click="toggleTheme" :title="theme === 'dark' ? 'Включить светлую дневную тему' : 'Включить тёмную сумеречную тему'">
        <span>{{ theme === 'dark' ? '☀ Дневная тема' : '☾ Сумеречная тема' }}</span>
      </button>
    </div>

    <!-- ==================== PERSISTENT APP WINDOW (LIVE IFRAME TABS + WORK / LIFE) ==================== -->
    <div v-if="view !== 'onboarding'" v-show="view !== 'launcher' || activeTabHasViewer" class="app-window app-window-tabbed">
      <!-- Live Artifact & Mockup Viewers kept alive in DOM via v-show -->
      <template v-for="vt in liveViewerTabs" :key="vt.id">
        <div v-if="vt.artifact" v-show="vt.id === activeTabId" class="viewer-shell">
          <header class="win-bar">
            <div class="win-left">
              <div class="nav-hist">
                <button class="nav-btn" :disabled="!canGoBack" title="Назад в этой вкладке (⌘[)" @click="goBack">
                  <svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"/></svg>
                </button>
                <button class="nav-btn" :disabled="!canGoForward" title="Вперёд (⌘])" @click="goForward">
                  <svg viewBox="0 0 24 24"><path d="M9 18l6-6-6-6"/></svg>
                </button>
                <button class="nav-btn" title="Обновить артефакт (⌘R)" @click="reloadTab(vt.id)">
                  <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
                </button>
              </div>
              <div class="crumbs">
                <button class="crumb-btn" title="Выйти в список артефактов" @click="exitViewerToSection('artifacts')">Артефакты</button>
                <span class="crumb-sep">/</span>
                <button class="crumb-btn" @click="exitViewerToSection('artifacts', vt.artifact.entry.project)">{{ vt.artifact.entry.project }}</button>
                <span class="crumb-sep">/</span>
                <span class="crumb-cur">{{ vt.artifact.entry.title }}</span>
              </div>
            </div>
            <div class="doc-actions">
              <div v-if="vt.artifact.entry.isHtml" class="mode-switch">
                <button class="mode-pill" :class="{ 'work-active': !vt.artifact.mobile }" @click="vt.artifact.mobile = false">Desktop</button>
                <button class="mode-pill" :class="{ 'work-active': vt.artifact.mobile }" @click="vt.artifact.mobile = true">Mobile</button>
              </div>
              <span v-else class="pill">Markdown</span>
              <button class="icon-act" title="Открыть в браузере" @click="api.openExternal(vt.artifact.entry.path)">
                <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
              </button>
              <button class="icon-act" title="Открыть папку с файлом" @click="api.openInFinder(vt.artifact.entry.path)">
                <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
              </button>
              <button class="icon-act" style="color:#fda4af;" title="Удалить артефакт" @click="askDeleteArtifact(vt.artifact.entry)">
                <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
              </button>
            </div>
          </header>
          <div v-if="vt.artifact.entry.isHtml" style="flex:1; padding:16px; background:rgba(0,0,0,0.3); display:flex; justify-content:center; min-height:0;">
            <iframe
              :src="vt.artifact.url"
              :style="{ width: vt.artifact.mobile ? '390px' : '100%', height: '100%', border: '0', borderRadius: '10px', background: '#fff' }"
            />
          </div>
          <div v-else class="col-detail" style="max-width:960px; width:100%; margin:0 auto;">
            <div class="md-body" v-html="vt.artifact.mdHtml" />
          </div>
        </div>

        <div v-else-if="vt.mockup" v-show="vt.id === activeTabId" class="viewer-shell">
          <header class="win-bar">
            <div class="win-left">
              <div class="nav-hist">
                <button class="nav-btn" :disabled="!canGoBack" title="Назад в этой вкладке (⌘[)" @click="goBack">
                  <svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"/></svg>
                </button>
                <button class="nav-btn" :disabled="!canGoForward" title="Вперёд (⌘])" @click="goForward">
                  <svg viewBox="0 0 24 24"><path d="M9 18l6-6-6-6"/></svg>
                </button>
                <button class="nav-btn" title="Обновить макет (⌘R)" @click="reloadTab(vt.id)">
                  <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
                </button>
              </div>
              <div class="crumbs">
                <button class="crumb-btn" title="Выйти в список макетов" @click="exitViewerToSection('mockups')">Макеты</button>
                <span class="crumb-sep">/</span>
                <button class="crumb-btn" @click="exitViewerToSection('mockups', vt.mockup.entry.project)">{{ vt.mockup.entry.project }}</button>
                <span class="crumb-sep">/</span>
                <span class="crumb-cur">{{ vt.mockup.entry.name }}</span>
              </div>
            </div>
            <div class="doc-actions">
              <button class="icon-act" title="Открыть в браузере" @click="api.openExternal(vt.mockup.url)">
                <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
              </button>
              <button class="icon-act" title="Открыть папку макета" @click="api.openInFinder(vt.mockup.entry.dirPath)">
                <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
              </button>
              <button class="icon-act" style="color:#fda4af;" title="Удалить макет" @click="askDeleteMockup(vt.mockup.entry)">
                <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
              </button>
            </div>
          </header>
          <iframe :src="vt.mockup.url" style="flex:1; width:100%; border:0; min-height:0;" />
        </div>
      </template>

      <!-- Main Work / Life shell (hidden while active tab shows a live viewer) -->
      <div v-show="!activeTabHasViewer && view !== 'launcher'" class="viewer-shell">
      <header class="win-bar" data-tauri-drag-region>
        <div class="win-left">
          <div class="nav-hist">
            <button class="nav-btn" :disabled="!canGoBack" title="Назад (⌘[)" @click="goBack">
              <svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"/></svg>
            </button>
            <button class="nav-btn" :disabled="!canGoForward" title="Вперёд (⌘])" @click="goForward">
              <svg viewBox="0 0 24 24"><path d="M9 18l6-6-6-6"/></svg>
            </button>
          </div>
          <button class="home-btn" title="Главная" @click="view = 'launcher'">⌂</button>
          <div class="mode-switch">
            <button class="mode-pill" :class="{ 'work-active': view === 'work' }" @click="view = 'work'">Работа</button>
            <button class="mode-pill" :class="{ 'life-active': view === 'life' }" @click="view = 'life'; lifeCat = null">Жизнь</button>
          </div>
          <nav v-if="view === 'work'" class="subnav">
            <button class="subnav-item" :class="{ active: workTab === 'core' }" @click="workTab = 'core'; coreCat = null">Core</button>
            <button class="subnav-item" :class="{ active: workTab === 'projects' }" @click="workTab = 'projects'; selectedProjectId = ''; projTab = null">Проекты</button>
            <button class="subnav-item" :class="{ active: workTab === 'artifacts' }" @click="workTab = 'artifacts'; projectFilter = 'all'">Артефакты</button>
            <button class="subnav-item" :class="{ active: workTab === 'mockups' }" @click="workTab = 'mockups'; projectFilter = 'all'">Макеты</button>
          </nav>
        </div>
        <div class="doc-actions">
          <button class="icon-act" title="Обновить данные с диска" @click="reloadAll">
            <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
          </button>
          <button class="cmd-pill" @click="showCmdK = true; cmdQuery = ''">
            <span>Поиск…</span><span class="kbd">⌘K</span>
          </button>
          <button class="icon-act" :title="theme === 'dark' ? 'Светлая дневная тема' : 'Тёмная тема'" @click="toggleTheme">
            {{ theme === 'dark' ? '☀' : '☾' }}
          </button>
        </div>
      </header>

      <!-- WORK -> CORE HUB (Systemic Glass Cards, no double sidebar) -->
      <main v-if="view === 'work' && workTab === 'core' && overview && !coreCat" class="hub-page">
        <div>
          <h1 class="doc-title" style="font-size:20px;">Глобальный Core</h1>
          <div class="muted" style="font-size:12.5px; margin-top:3px;">Общие знания, скиллы, MCP и правила для всех ИИ-харнесов.</div>
        </div>

        <div class="sys-grid">
          <button class="sys-card" style="--card-glow: rgba(129, 140, 248, 0.22); --icon-col: #a5b4fc;" @click="coreCat = 'memory'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>
                </div>
                <div class="sys-title">Память</div>
              </div>
              <span class="pill pill-work">{{ overview.memory.length }} ф.</span>
            </div>
            <div class="sys-sub">Переносимые факты, инфраструктура и привычки разработки</div>
            <div class="sys-foot"><span class="mono">memory/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(52, 211, 153, 0.18); --icon-col: #6ee7b7;" @click="coreCat = 'skills'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
                </div>
                <div class="sys-title">Скиллы</div>
              </div>
              <span class="pill pill-green">{{ overview.skills.length }} ск.</span>
            </div>
            <div class="sys-sub">Глобальные инструкции, доступные во всех проектах</div>
            <div class="sys-foot"><span class="mono">skills/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(56, 189, 248, 0.18); --icon-col: #7dd3fc;" @click="coreCat = 'mcp'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><rect x="2" y="4" width="20" height="6" rx="2"/><rect x="2" y="14" width="20" height="6" rx="2"/><circle cx="6" cy="7" r="1"/><circle cx="6" cy="17" r="1"/></svg>
                </div>
                <div class="sys-title">MCP конфиг</div>
              </div>
              <span class="pill">{{ overview.mcp.length }} серв.</span>
            </div>
            <div class="sys-sub">Серверы, команды запуска и статус локальных токенов</div>
            <div class="sys-foot"><span class="mono">mcp/servers.json</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(245, 158, 11, 0.18); --icon-col: #fcd34d;" @click="coreCat = 'rules'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="13" y2="17"/></svg>
                </div>
                <div class="sys-title">AGENTS.md</div>
              </div>
              <span class="pill pill-life">Канон</span>
            </div>
            <div class="sys-sub">Главные глобальные правила для Antigravity, Claude и Codex</div>
            <div class="sys-foot"><span class="mono">AGENTS.md</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(192, 132, 252, 0.18); --icon-col: #d8b4fe;" @click="coreCat = 'harnesses'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>
                </div>
                <div class="sys-title">Харнесы</div>
              </div>
              <span class="pill pill-green">{{ overview.harnesses.filter(h => h.skillsOk || h.rulesOk).length }}/{{ overview.harnesses.length }}</span>
            </div>
            <div class="sys-sub">Проверка и подключение симлинков для Antigravity, Claude, Codex, Cursor</div>
            <div class="sys-foot"><span>Встроенный синк</span><span>Открыть →</span></div>
          </button>
        </div>
      </main>

      <!-- WORK -> CORE -> RULES (full-width AGENTS.md) -->
      <div v-else-if="view === 'work' && workTab === 'core' && overview && coreCat === 'rules'" style="flex:1; display:flex; flex-direction:column; min-height:0;">
        <div style="padding:10px 22px; border-bottom:1px solid var(--border-soft); display:flex; align-items:center; gap:10px; flex-shrink:0;">
          <button class="btn-ghost" style="padding:4px 10px;" @click="coreCat = null">← Core</button>
          <strong style="font-size:14px;">AGENTS.md</strong>
        </div>
        <DocViewer
          :doc="overview.agentsMd"
          @saved="refresh(true)"
          @delete="askDeleteDoc"
          @toast="showToast"
        />
      </div>

      <!-- WORK -> CORE -> HARNESSES (full-width) -->
      <main v-else-if="view === 'work' && workTab === 'core' && overview && coreCat === 'harnesses'" class="col-detail">
        <div class="doc-head" style="align-items:center;">
          <div style="display:flex; align-items:center; gap:12px;">
            <button class="btn-ghost" style="padding:4px 10px;" @click="coreCat = null">← Core</button>
            <h1 class="doc-title">Харнесы и симлинки</h1>
          </div>
          <div class="doc-actions">
            <button class="btn-ghost" @click="refresh(true); showToast('Симлинки перепроверены')">Проверить</button>
            <button class="btn-primary" @click="connectAllHarnesses">Подключить все</button>
          </div>
        </div>

        <div class="table-box">
          <table class="data-table">
            <thead>
              <tr>
                <th>Харнес</th>
                <th>Правила (AGENTS.md)</th>
                <th>Скиллы (skills/)</th>
                <th>MCP конфиг</th>
                <th style="width:130px; text-align:right;">Действие</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="h in overview.harnesses" :key="h.name">
                <td><strong style="color:var(--text);">{{ h.name }}</strong></td>
                <td><span class="pill" :class="h.rulesOk ? 'pill-green' : ''">{{ h.rulesStatus }}</span></td>
                <td><span class="pill" :class="h.skillsOk ? 'pill-green' : ''">{{ h.skillsStatus }}</span></td>
                <td><span class="pill" :class="h.mcpOk ? 'pill-green' : ''">{{ h.mcpStatus }}</span></td>
                <td style="text-align:right;">
                  <button class="btn-ghost" style="padding:4px 10px; font-size:11.5px;" @click="connectOneHarness(h.name)">
                    {{ h.skillsOk && h.rulesOk ? 'Переподключить' : 'Подключить' }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </main>

      <!-- WORK -> CORE -> MEMORY / SKILLS / MCP (Single sidebar, zero double tabs) -->
      <div
        v-else-if="view === 'work' && workTab === 'core' && overview && coreCat"
        class="explorer"
        style="grid-template-columns: 270px 1fr;"
      >
        <section v-if="coreCat === 'memory' || coreCat === 'skills'" class="col-list">
          <div class="col-back">
            <button class="btn-ghost col-back-btn" @click="coreCat = null">← Core</button>
            <span class="col-back-title">{{ coreCatLabel }}</span>
            <button
              v-if="coreCat === 'memory'"
              class="add-btn"
              title="Новый файл памяти"
              @click="showAddNote = { dir: `${overview.agentHome}/memory`, label: 'Новый файл памяти' }"
            >+</button>
            <button
              v-else
              class="add-btn"
              title="Новый скилл"
              @click="showAddSkill = { dir: `${overview.agentHome}/skills`, label: 'Новый глобальный скилл' }"
            >+</button>
          </div>
          <input v-model="listFilter" class="search-input" placeholder="Фильтр…" />
          <button
            v-for="d in coreDocList"
            :key="d.id"
            class="list-item"
            :class="{ active: selectedDoc?.path === d.path }"
            @click="selectedDoc = d"
          >
            <div class="list-item-t">{{ d.title }}</div>
            <div class="list-item-s">{{ d.snippet || d.filename }}</div>
          </button>
          <div v-if="coreDocList.length === 0" class="muted" style="font-size:12px; padding:12px;">Пусто</div>
        </section>

        <section v-else-if="coreCat === 'mcp'" class="col-list">
          <div class="col-back">
            <button class="btn-ghost col-back-btn" @click="coreCat = null">← Core</button>
            <span class="col-back-title">MCP конфиг</span>
            <button class="add-btn" title="Добавить MCP-сервер" @click="showAddMcp = true">+</button>
          </div>
          <input v-model="listFilter" class="search-input" placeholder="Фильтр по MCP…" />
          <button
            v-for="m in filteredMcp"
            :key="m.name"
            class="list-item"
            :class="{ active: selectedMcp?.name === m.name }"
            @click="selectedMcp = m"
          >
            <div class="list-item-t">{{ m.name }}</div>
            <div class="list-item-s">{{ m.transport }} · {{ m.command }}</div>
          </button>
        </section>

        <DocViewer
          v-if="coreCat === 'memory' || coreCat === 'skills'"
          :doc="selectedDoc"
          @saved="refresh(true)"
          @delete="askDeleteDoc"
          @toast="showToast"
        />

        <main v-else-if="coreCat === 'mcp'" class="col-detail">
          <template v-if="selectedMcp">
            <div class="doc-head" style="align-items:center;">
              <h1 class="doc-title">{{ selectedMcp.name }}</h1>
              <div class="doc-actions">
                <button class="icon-act" title="Открыть servers.json" @click="api.openExternal(`${overview.agentHome}/mcp/servers.json`)">
                  <svg viewBox="0 0 24 24"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>
                </button>
                <button class="icon-act" title="Открыть папку mcp/" @click="api.openInFinder(`${overview.agentHome}/mcp`)">
                  <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                </button>
                <button class="icon-act" style="color:#fda4af;" title="Удалить MCP-сервер" @click="askDeleteMcp(selectedMcp)">
                  <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                </button>
              </div>
            </div>
            <div class="table-box">
              <table class="data-table">
                <tbody>
                  <tr><td class="mono muted" style="width:160px;">Транспорт</td><td class="mono">{{ selectedMcp.transport }}</td></tr>
                  <tr><td class="mono muted">Команда / URL</td><td class="mono" style="word-break:break-all;">{{ selectedMcp.command || '—' }}</td></tr>
                  <tr>
                    <td class="mono muted">Токен на диске</td>
                    <td class="mono">
                      {{ selectedMcp.tokenHint }}
                      <span v-if="selectedMcp.tokenExists" class="pill pill-green" style="margin-left:8px;">папка найдена</span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div class="md-body"><pre><code>{{ selectedMcp.rawJson }}</code></pre></div>
          </template>
          <div v-else class="muted" style="margin:auto;">Выбери MCP-сервер слева</div>
        </main>
      </div>

      <!-- WORK -> PROJECTS INDEX (3-col Cards with Custom Covers & Drag-and-Drop, no counters) -->
      <main v-else-if="view === 'work' && workTab === 'projects' && overview && !currentProject" class="hub-page">
        <div style="display:flex; justify-content:space-between; align-items:center; gap:14px; flex-wrap:wrap;">
          <div>
            <h1 class="doc-title" style="font-size:20px;">Проекты ({{ overview.projects.length }})</h1>
            <div class="muted" style="font-size:12.5px; margin-top:3px;">Перетаскивай карточки для сортировки и меняй задник по иконке 🖼.</div>
          </div>
          <div style="display:flex; gap:8px; align-items:center;">
            <input v-model="listFilter" class="search-input" style="width:220px; margin:0;" placeholder="Поиск проекта…" />
            <button class="add-btn" style="width:30px; height:30px;" title="Добавить проект" @click="showAddProject = true">+</button>
          </div>
        </div>

        <div class="proj-grid">
          <div
            v-for="p in filteredProjects"
            :key="p.id"
            :data-proj-id="p.id"
            class="proj-card"
            :class="{ dragging: draggingProjId === p.id }"
            @click="onProjClick(p.id)"
            @pointerdown="onProjPointerDown(p, $event)"
          >
            <video
              v-if="projectCoverVideoUrl(p)"
              :key="projectCoverVideoUrl(p)"
              class="proj-bg proj-bg-video"
              :src="projectCoverVideoUrl(p)"
              :poster="projectCoverPoster(p) || undefined"
              autoplay
              loop
              muted
              playsinline
              preload="auto"
            />
            <div v-else class="proj-bg" :style="projectCoverStyle(p)" />
            <div class="proj-scrim" />

            <div class="proj-top">
              <div class="proj-top-left">
                <span class="drag-grip" title="Перетащить для сортировки">⋮⋮</span>
                <span class="pill" :class="p.repoLinked ? 'pill-green' : ''">
                  {{ p.repoLinked ? 'Привязан ✓' : 'Не привязан' }}
                </span>
                <span v-if="p.skillConflicts.length > 0" class="pill pill-coral" :title="`Конфликт имён скиллов: ${p.skillConflicts.join(', ')}`">
                  Конфликт
                </span>
              </div>
              <div class="doc-actions" @click.stop>
                <button class="card-act" title="Сменить задник карточки" @click="coverModalProject = p">
                  <svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="8.5" cy="8.5" r="1.5"/><path d="M21 15l-5-5L5 21"/></svg>
                </button>
                <button v-if="p.repoUrl" class="card-act" title="Открыть репозиторий" @click="api.openExternal(p.repoUrl)">
                  <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                </button>
                <button v-if="p.localPath" class="card-act" title="Открыть папку проекта" @click="api.openInFinder(p.localPath)">
                  <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                </button>
                <button class="card-act" title="Настроить проект" @click="openEditProjectModal(p)">
                  <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
                </button>
              </div>
            </div>

            <div class="proj-mid">
              <div class="proj-name">{{ p.name }}</div>
              <div class="proj-desc">{{ p.description || 'Задачи, память, скиллы, артефакты и макеты проекта' }}</div>
            </div>

            <div class="proj-foot">
              <span class="mono" style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{{ shortLocalPath(p.localPath) }}</span>
              <span style="flex-shrink:0;">Открыть →</span>
            </div>
          </div>
        </div>
      </main>

      <!-- WORK -> INSIDE PROJECT -> PROJECT HUB (Systemic Glass Cards) -->
      <main v-else-if="view === 'work' && workTab === 'projects' && overview && currentProject && !projTab" class="hub-page">
        <div class="proj-bar">
          <div class="proj-bar-left">
            <button class="btn-ghost" style="padding:4px 10px;" @click="selectedProjectId = ''; projTab = null">← Проекты</button>
            <h1 class="doc-title">{{ currentProject.name }}</h1>
            <span class="pill" :class="currentProject.repoLinked ? 'pill-green' : ''">
              {{ currentProject.repoLinked ? 'Привязан к репо ✓' : 'Не привязан' }}
            </span>
            <span
              v-if="currentProject.skillConflicts.length > 0"
              class="pill pill-coral"
              :title="`В репозитории уже есть командные скиллы с этими именами — они в приоритете и не перезаписаны: ${currentProject.skillConflicts.join(', ')}`"
            >
              Конфликт имён: {{ currentProject.skillConflicts.join(', ') }}
            </span>
          </div>
          <div class="doc-actions">
            <button
              class="btn-ghost"
              title="Создать симлинки скиллов, памяти и задач в папке репо и скрыть их в .git/info/exclude"
              @click="linkCurrentProject"
            >
              {{ currentProject.repoLinked ? 'Обновить связь' : 'Привязать к репо' }}
            </button>
            <button v-if="currentProject.repoUrl" class="icon-act" title="Открыть репозиторий" @click="api.openExternal(currentProject.repoUrl)">
              <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
            </button>
            <button v-if="currentProject.localPath" class="icon-act" title="Открыть папку проекта" @click="api.openInFinder(currentProject.localPath)">
              <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
            </button>
            <button class="icon-act" title="Настроить проект" @click="openEditProjectModal()">
              <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
            </button>
          </div>
        </div>

        <div class="sys-grid">
          <button class="sys-card" style="--card-glow: rgba(129, 140, 248, 0.22); --icon-col: #a5b4fc;" @click="projTab = 'tasks'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>
                </div>
                <div class="sys-title">Задачи</div>
              </div>
              <span class="pill pill-work">{{ currentProject.tasks.filter(t => !t.archived).length }} активн.</span>
            </div>
            <div class="sys-sub">Контекст, ресурсы и артефакты по каждой рабочей таске для переключения харнесов</div>
            <div class="sys-foot"><span class="mono">.agent-tasks/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(56, 189, 248, 0.18); --icon-col: #7dd3fc;" @click="projTab = 'memory'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>
                </div>
                <div class="sys-title">Память</div>
              </div>
              <span class="pill">{{ currentProject.memory.length }} ф.</span>
            </div>
            <div class="sys-sub">Архитектура, окружения, стенды и договорённости конкретно по этому проекту</div>
            <div class="sys-foot"><span class="mono">.agent-memory/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(52, 211, 153, 0.18); --icon-col: #6ee7b7;" @click="projTab = 'skills'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
                </div>
                <div class="sys-title">Скиллы</div>
              </div>
              <span class="pill" :class="currentProject.skillConflicts.length > 0 ? 'pill-coral' : ''">
                {{ currentProject.skillConflicts.length > 0 ? `${currentProject.skillConflicts.length} конфликт` : `${currentProject.skills.length} ск.` }}
              </span>
            </div>
            <div class="sys-sub">Локальные инструкции и скрипты, подключённые только в этот репозиторий</div>
            <div class="sys-foot"><span class="mono">skills/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(245, 158, 11, 0.16); --icon-col: #fcd34d;" @click="projTab = 'artifacts'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M3 9h18"/><path d="M9 21V9"/></svg>
                </div>
                <div class="sys-title">Артефакты</div>
              </div>
              <span class="pill">{{ currentProject.artifacts.length }} шт.</span>
            </div>
            <div class="sys-sub">HTML-отчёты, сравнения до/после, прототипы и разборы багов по проекту</div>
            <div class="sys-foot"><span class="mono">artifacts/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(192, 132, 252, 0.18); --icon-col: #d8b4fe;" @click="projTab = 'mockups'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/></svg>
                </div>
                <div class="sys-title">Макеты</div>
              </div>
              <span class="pill">{{ currentProject.mockups.length }} шт.</span>
            </div>
            <div class="sys-sub">Интерактивные доски экранов и комментарии для ревью интерфейса</div>
            <div class="sys-foot"><span class="mono">mockups/</span><span>Открыть →</span></div>
          </button>
        </div>
      </main>

      <!-- WORK -> INSIDE PROJECT -> TASKS (single sidebar, zero double tabs) -->
      <div v-else-if="view === 'work' && workTab === 'projects' && overview && currentProject && projTab === 'tasks'" class="explorer" style="grid-template-columns: 270px 1fr;">
        <section class="col-list">
          <div class="col-back">
            <button class="btn-ghost col-back-btn" @click="projTab = null">← {{ currentProject.name }}</button>
            <span class="col-back-title">Задачи</span>
            <button class="add-btn" title="Новая задача" @click="showAddTask = true">+</button>
          </div>
          <div class="seg-row">
            <button class="seg-btn" :class="{ active: taskFilter === 'active' }" @click="taskFilter = 'active'">
              Активные ({{ currentProject.tasks.filter(t => !t.archived).length }})
            </button>
            <button class="seg-btn" :class="{ active: taskFilter === 'archived' }" @click="taskFilter = 'archived'">
              Архив ({{ currentProject.tasks.filter(t => t.archived).length }})
            </button>
          </div>

          <button
            v-for="t in projectTasksFiltered"
            :key="t.id"
            class="list-item"
            :class="{ active: currentTask?.id === t.id }"
            @click="selectedTaskId = t.id; taskSubTab = 'context'"
          >
            <div class="list-item-t">{{ t.title }}</div>
            <div class="list-item-s mono">{{ t.id }}</div>
          </button>
          <div v-if="projectTasksFiltered.length === 0" class="muted" style="font-size:12px; padding:12px;">
            {{ taskFilter === 'active' ? 'Пока нет активных задач. Нажми +, чтобы создать.' : 'Архив пуст.' }}
          </div>
        </section>

        <div v-if="currentTask" style="display:flex; flex-direction:column; min-height:0; overflow:hidden;">
          <div style="padding:10px 24px; border-bottom:1px solid var(--border-soft); display:flex; justify-content:space-between; align-items:center; gap:12px; flex-shrink:0;">
            <div style="display:flex; align-items:center; gap:10px; flex-wrap:wrap; min-width:0;">
              <button
                class="pill pill-work mono"
                style="cursor:pointer; font-size:11.5px; padding:3px 9px;"
                title="Нажми, чтобы скопировать ID задачи для харнеса"
                @click="copyTaskId(currentTask.id)"
              >
                {{ currentTask.id }}
              </button>
              <div class="subnav">
                <button class="subnav-item" :class="{ active: taskSubTab === 'context' }" @click="taskSubTab = 'context'">Контекст</button>
                <button class="subnav-item" :class="{ active: taskSubTab === 'resources' }" @click="taskSubTab = 'resources'">Ресурсы ({{ currentTask.resources.length }})</button>
                <button class="subnav-item" :class="{ active: taskSubTab === 'artifacts' }" @click="taskSubTab = 'artifacts'">Артефакты ({{ currentTask.artifacts.length }})</button>
                <button class="subnav-item" :class="{ active: taskSubTab === 'mockups' }" @click="taskSubTab = 'mockups'">Макеты ({{ currentTask.mockups.length }})</button>
              </div>
            </div>
            <div class="doc-actions">
              <button class="icon-act" title="Открыть папку задачи" @click="api.openInFinder(currentTask.dirPath)">
                <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
              </button>
              <button class="icon-act" :title="currentTask.archived ? 'Вернуть из архива' : 'Убрать в архив'" @click="toggleArchiveTask(currentTask)">
                <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/></svg>
              </button>
              <button class="icon-act" style="color:#fda4af;" title="Удалить задачу" @click="askDeleteTask(currentTask)">
                <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
              </button>
            </div>
          </div>

          <DocViewer
            v-if="taskSubTab === 'context'"
            :doc="currentTask.contextDoc"
            compact-head
            @saved="refresh(true)"
            @delete="() => askDeleteTask(currentTask!)"
            @toast="showToast"
          />

          <div v-else-if="taskSubTab === 'resources'" class="col-detail">
            <div style="display:flex; justify-content:space-between; align-items:center;">
              <div class="muted" style="font-size:12.5px;">Скрины, PDF, логи и файлы этой задачи (<span class="mono">{{ currentTask.relDir }}resources/</span>)</div>
              <button class="btn-primary" @click="pickAndAddTaskResource">+ Добавить файл</button>
            </div>
            <div v-if="currentTask.resources.length > 0" class="res-grid">
              <div v-for="r in currentTask.resources" :key="r.path" class="res-card" @click="api.openExternal(r.path)">
                <div class="res-thumb">
                  <img v-if="r.isImage && serverBaseUrl" :src="vaultFileUrl(r.relPath)" :alt="r.name" style="width:100%; height:100%; object-fit:cover; border-radius:6px;" />
                  <span v-else>{{ (r.ext || 'FILE').toUpperCase() }}</span>
                </div>
                <div style="display:flex; justify-content:space-between; align-items:center; gap:6px;">
                  <div style="min-width:0;">
                    <div class="res-name" :title="r.name">{{ r.name }}</div>
                    <div class="res-meta">{{ formatBytes(r.sizeBytes) }}</div>
                  </div>
                  <button class="icon-act" style="width:26px; height:26px; color:#fda4af;" title="Удалить файл" @click.stop="askDeleteTaskResource(r)">
                    <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                  </button>
                </div>
              </div>
            </div>
            <div v-else class="muted" style="font-size:13px;">Ресурсов пока нет — добавь файл кнопкой выше или положи прямо в папку задачи.</div>
          </div>

          <div v-else-if="taskSubTab === 'artifacts'" class="col-detail">
            <div style="display:flex; justify-content:space-between; align-items:center;">
              <div class="muted" style="font-size:12.5px;">Артефакты и отчёты этой задачи (<span class="mono">{{ currentTask.relDir }}artifacts/</span>)</div>
              <button class="btn-primary" @click="showAddTaskArtifact = true">+ Новый HTML</button>
            </div>
            <div v-if="currentTask.artifacts.length > 0" class="table-box">
              <table class="data-table">
                <tbody>
                  <tr
                    v-for="a in currentTask.artifacts"
                    :key="a.id"
                    class="clickable"
                    @click="openArtifactInside(a, false, $event.metaKey || $event.ctrlKey)"
                    @auxclick.middle.prevent="openArtifactInside(a, false, true)"
                  >
                    <td>
                      <strong style="color:var(--text);">{{ a.title }}</strong>
                      <span
                        v-if="openArtifactTabMap.has(a.id)"
                        class="pill pill-green"
                        style="margin-left:8px; cursor:pointer;"
                        @click.stop="activateTab(openArtifactTabMap.get(a.id)!)"
                      >Открыто</span>
                    </td>
                    <td class="mono muted" style="text-align:right;">{{ formatDate(a.modifiedMs) }}</td>
                    <td style="text-align:right; width:124px;" @click.stop>
                      <div class="doc-actions">
                        <button class="icon-act" title="Открыть в браузере" @click="api.openExternal(a.path)">
                          <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                        </button>
                        <button class="icon-act" title="Открыть папку" @click="api.openInFinder(a.path)">
                          <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                        </button>
                        <button class="icon-act" style="color:#fda4af;" title="Удалить" @click="askDeleteArtifact(a)">
                          <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                        </button>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div v-else class="muted" style="font-size:13px;">Артефактов в этой задаче пока нет.</div>
          </div>

          <div v-else-if="taskSubTab === 'mockups'" class="col-detail">
            <div style="display:flex; justify-content:space-between; align-items:center;">
              <div class="muted" style="font-size:12.5px;">Макеты и холсты этой задачи (<span class="mono">{{ currentTask.relDir }}mockups/</span>)</div>
              <button class="btn-primary" @click="showAddTaskMockup = true">+ Новый макет</button>
            </div>
            <div v-if="currentTask.mockups.length > 0" class="table-box">
              <table class="data-table">
                <tbody>
                  <tr
                    v-for="m in currentTask.mockups"
                    :key="m.id"
                    class="clickable"
                    @click="openMockupInside(m, false, $event.metaKey || $event.ctrlKey)"
                    @auxclick.middle.prevent="openMockupInside(m, false, true)"
                  >
                    <td>
                      <strong style="color:var(--text);">{{ m.name }}</strong>
                      <span
                        v-if="openMockupTabMap.has(m.id)"
                        class="pill pill-green"
                        style="margin-left:8px; cursor:pointer;"
                        @click.stop="activateTab(openMockupTabMap.get(m.id)!)"
                      >Открыто</span>
                    </td>
                    <td class="mono">{{ m.pagesCount }} холст · {{ m.framesCount }} экр</td>
                    <td><span class="pill" :class="m.openComments > 0 ? 'pill-coral' : 'pill-green'">{{ m.openComments > 0 ? `${m.openComments} комм.` : 'Все решены' }}</span></td>
                    <td style="text-align:right; width:124px;" @click.stop>
                      <div class="doc-actions">
                        <button class="icon-act" title="Открыть в браузере" @click="openMockupExternal(m)">
                          <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                        </button>
                        <button class="icon-act" title="Открыть папку" @click="api.openInFinder(m.dirPath)">
                          <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                        </button>
                        <button class="icon-act" style="color:#fda4af;" title="Удалить" @click="askDeleteMockup(m)">
                          <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                        </button>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div v-else class="muted" style="font-size:13px;">Макетов в этой задаче пока нет — нажми «+ Новый макет», чтобы создать холст прямо внутри задачи.</div>
          </div>
        </div>

        <div v-else class="col-detail" style="align-items:center; justify-content:center;">
          <div class="muted" style="font-size:13.5px;">Выбери задачу слева или создай новую кнопкой «+»</div>
        </div>
      </div>

      <!-- WORK -> INSIDE PROJECT -> MEMORY / SKILLS (single sidebar, zero double tabs) -->
      <div v-else-if="view === 'work' && workTab === 'projects' && overview && currentProject && (projTab === 'memory' || projTab === 'skills')" class="explorer" style="grid-template-columns: 270px 1fr;">
        <section class="col-list">
          <div class="col-back">
            <button class="btn-ghost col-back-btn" @click="projTab = null">← {{ currentProject.name }}</button>
            <span class="col-back-title">{{ projTab === 'memory' ? 'Память' : 'Скиллы' }}</span>
            <button
              v-if="projTab === 'memory'"
              class="add-btn"
              title="Новый файл памяти проекта"
              @click="showAddNote = { dir: `${overview.agentHome}/projects/${currentProject.id}/memory`, label: `Память · ${currentProject.name}` }"
            >+</button>
            <button
              v-else
              class="add-btn"
              title="Новый скилл проекта"
              @click="showAddSkill = { dir: `${overview.agentHome}/projects/${currentProject.id}/skills`, label: `Скилл · ${currentProject.name}` }"
            >+</button>
          </div>
          <input v-model="listFilter" class="search-input" placeholder="Фильтр…" />
          <button
            v-for="d in filteredProjectDocs"
            :key="d.id"
            class="list-item"
            :class="{ active: selectedDoc?.path === d.path }"
            :style="projTab === 'skills' && isSkillConflicting(d, currentProject.skillConflicts) ? { borderColor: 'rgba(251,113,133,0.45)', background: selectedDoc?.path === d.path ? 'rgba(251,113,133,0.14)' : 'rgba(251,113,133,0.06)' } : undefined"
            @click="selectedDoc = d"
          >
            <div class="list-item-t" style="display:flex; align-items:center; justify-content:space-between; gap:6px;">
              <span style="overflow:hidden; text-overflow:ellipsis;">{{ d.title }}</span>
              <span
                v-if="projTab === 'skills' && isSkillConflicting(d, currentProject.skillConflicts)"
                class="pill pill-coral"
                style="font-size:10px; padding:1px 6px;"
                title="В репозитории уже есть командный скилл с таким же именем — он в приоритете"
              >Конфликт</span>
            </div>
            <div class="list-item-s">{{ d.snippet || d.filename }}</div>
          </button>
          <div v-if="filteredProjectDocs.length === 0" class="muted" style="font-size:12px; padding:12px;">
            Пока пусто
          </div>
        </section>
        <DocViewer
          :doc="selectedDoc"
          :warning="
            projTab === 'skills' && selectedDoc && isSkillConflicting(selectedDoc, currentProject.skillConflicts)
              ? `Конфликт имён с репозиторием: в проекте уже есть командный скилл с таким же именем — он в приоритете и не перезаписан. Переименуй свой скилл, чтобы подключить его рядом.`
              : ''
          "
          @saved="refresh(true)"
          @delete="askDeleteDoc"
          @toast="showToast"
        />
      </div>

      <!-- WORK -> INSIDE PROJECT -> ARTIFACTS (full-width) -->
      <div v-else-if="view === 'work' && workTab === 'projects' && overview && currentProject && projTab === 'artifacts'" class="col-detail">
        <div class="doc-head" style="align-items:center;">
          <div style="display:flex; align-items:center; gap:12px;">
            <button class="btn-ghost" style="padding:4px 10px;" @click="projTab = null">← {{ currentProject.name }}</button>
            <h1 class="doc-title">Артефакты</h1>
          </div>
          <button class="btn-primary" @click="newArtifact = { title: '', project: currentProject.id }; showAddArtifact = true">+ Новый HTML</button>
        </div>
        <div v-if="currentProject.artifacts.length > 0" class="table-box">
          <table class="data-table">
            <tbody>
              <tr
                v-for="a in currentProject.artifacts"
                :key="a.id"
                class="clickable"
                @click="openArtifactInside(a, false, $event.metaKey || $event.ctrlKey)"
                @auxclick.middle.prevent="openArtifactInside(a, false, true)"
              >
                <td>
                  <strong style="color:var(--text);">{{ a.title }}</strong>
                  <span
                    v-if="openArtifactTabMap.has(a.id)"
                    class="pill pill-green"
                    style="margin-left:8px; cursor:pointer;"
                    @click.stop="activateTab(openArtifactTabMap.get(a.id)!)"
                  >Открыто</span>
                </td>
                <td class="mono muted" style="text-align:right;">{{ formatDate(a.modifiedMs) }}</td>
                <td style="text-align:right; width:124px;" @click.stop>
                  <div class="doc-actions">
                    <button class="icon-act" title="Открыть в браузере" @click="api.openExternal(a.path)">
                      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                    </button>
                    <button class="icon-act" title="Открыть папку" @click="api.openInFinder(a.path)">
                      <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                    </button>
                    <button class="icon-act" style="color:#fda4af;" title="Удалить" @click="askDeleteArtifact(a)">
                      <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else class="muted" style="font-size:13px;">Артефактов для этого проекта пока нет.</div>
      </div>

      <!-- WORK -> INSIDE PROJECT -> MOCKUPS (full-width) -->
      <div v-else-if="view === 'work' && workTab === 'projects' && overview && currentProject && projTab === 'mockups'" class="col-detail">
        <div class="doc-head" style="align-items:center;">
          <div style="display:flex; align-items:center; gap:12px;">
            <button class="btn-ghost" style="padding:4px 10px;" @click="projTab = null">← {{ currentProject.name }}</button>
            <h1 class="doc-title">Макеты</h1>
          </div>
          <button class="btn-primary" @click="newMockup = { name: '', project: currentProject.id }; showAddMockup = true">+ Новый макет</button>
        </div>
        <div v-if="currentProject.mockups.length > 0" class="table-box">
          <table class="data-table">
            <tbody>
              <tr
                v-for="m in currentProject.mockups"
                :key="m.id"
                class="clickable"
                @click="openMockupInside(m, false, $event.metaKey || $event.ctrlKey)"
                @auxclick.middle.prevent="openMockupInside(m, false, true)"
              >
                <td>
                  <strong style="color:var(--text);">{{ m.name }}</strong>
                  <span
                    v-if="openMockupTabMap.has(m.id)"
                    class="pill pill-green"
                    style="margin-left:8px; cursor:pointer;"
                    @click.stop="activateTab(openMockupTabMap.get(m.id)!)"
                  >Открыто</span>
                </td>
                <td class="mono">{{ m.pagesCount }} холст · {{ m.framesCount }} экр</td>
                <td><span class="pill" :class="m.openComments > 0 ? 'pill-coral' : 'pill-green'">{{ m.openComments > 0 ? `${m.openComments} комм.` : 'Все решены' }}</span></td>
                <td style="text-align:right; width:124px;" @click.stop>
                  <div class="doc-actions">
                    <button class="icon-act" title="Открыть в браузере" @click="openMockupExternal(m)">
                      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                    </button>
                    <button class="icon-act" title="Открыть папку" @click="api.openInFinder(m.dirPath)">
                      <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                    </button>
                    <button class="icon-act" style="color:#fda4af;" title="Удалить" @click="askDeleteMockup(m)">
                      <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else class="muted" style="font-size:13px;">Макетов для этого проекта пока нет.</div>
      </div>

      <!-- WORK -> ARTIFACTS -->
      <div v-else-if="view === 'work' && workTab === 'artifacts' && overview" class="col-detail">
        <div style="display:flex; justify-content:space-between; align-items:center; gap:12px; flex-wrap:wrap;">
          <div class="subnav">
            <button class="subnav-item" :class="{ active: projectFilter === 'all' }" @click="projectFilter = 'all'">Все ({{ overview.artifacts.length }})</button>
            <button v-for="pr in artifactProjects" :key="pr" class="subnav-item" :class="{ active: projectFilter === pr }" @click="projectFilter = pr">{{ pr }}</button>
          </div>
          <div style="display:flex; gap:8px; align-items:center;">
            <input v-model="listFilter" class="search-input" style="width:220px; margin:0;" placeholder="Поиск по названию…" />
            <button class="icon-act" title="Обновить список артефактов" @click="reloadAll">
              <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
            </button>
            <button class="add-btn" style="width:30px; height:30px;" title="Новый артефакт" @click="showAddArtifact = true">+</button>
          </div>
        </div>

        <div class="table-box">
          <table class="data-table">
            <thead>
              <tr>
                <th>Название</th>
                <th>Проект</th>
                <th style="text-align:right;">Обновлён</th>
                <th style="width:124px;"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="a in filteredArtifacts"
                :key="a.id"
                class="clickable"
                @click="openArtifactInside(a, false, $event.metaKey || $event.ctrlKey)"
                @auxclick.middle.prevent="openArtifactInside(a, false, true)"
              >
                <td>
                  <strong style="color:var(--text);">{{ a.title }}</strong>
                  <span
                    v-if="openArtifactTabMap.has(a.id)"
                    class="pill pill-green"
                    style="margin-left:8px; cursor:pointer;"
                    @click.stop="activateTab(openArtifactTabMap.get(a.id)!)"
                  >Открыто</span>
                </td>
                <td><span class="pill pill-work">{{ a.project }}</span></td>
                <td class="mono muted" style="text-align:right;">{{ formatDate(a.modifiedMs) }}</td>
                <td style="text-align:right;" @click.stop>
                  <div class="doc-actions">
                    <button class="icon-act" title="Открыть в браузере" @click="api.openExternal(a.path)">
                      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                    </button>
                    <button class="icon-act" title="Открыть папку с файлом" @click="api.openInFinder(a.path)">
                      <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                    </button>
                    <button class="icon-act" style="color:#fda4af;" title="Удалить артефакт" @click="askDeleteArtifact(a)">
                      <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <!-- WORK -> MOCKUPS -->
      <div v-else-if="view === 'work' && workTab === 'mockups' && overview" class="col-detail">
        <div style="display:flex; justify-content:space-between; align-items:center; gap:12px; flex-wrap:wrap;">
          <div class="subnav">
            <button class="subnav-item" :class="{ active: projectFilter === 'all' }" @click="projectFilter = 'all'">Все ({{ overview.mockups.length }})</button>
            <button v-for="pr in mockupProjects" :key="pr" class="subnav-item" :class="{ active: projectFilter === pr }" @click="projectFilter = pr">{{ pr }}</button>
          </div>
          <div style="display:flex; gap:8px; align-items:center;">
            <input v-model="listFilter" class="search-input" style="width:220px; margin:0;" placeholder="Поиск по макетам…" />
            <button class="icon-act" title="Обновить список макетов" @click="reloadAll">
              <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
            </button>
            <button class="add-btn" style="width:30px; height:30px;" title="Новый макет" @click="showAddMockup = true">+</button>
          </div>
        </div>

        <div class="table-box">
          <table class="data-table">
            <thead>
              <tr>
                <th>Макет</th>
                <th>Проект</th>
                <th>Холсты</th>
                <th>Комменты</th>
                <th style="width:124px;"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="m in filteredMockups"
                :key="m.id"
                class="clickable"
                @click="openMockupInside(m, false, $event.metaKey || $event.ctrlKey)"
                @auxclick.middle.prevent="openMockupInside(m, false, true)"
              >
                <td>
                  <strong style="color:var(--text);">{{ m.name }}</strong>
                  <span
                    v-if="openMockupTabMap.has(m.id)"
                    class="pill pill-green"
                    style="margin-left:8px; cursor:pointer;"
                    @click.stop="activateTab(openMockupTabMap.get(m.id)!)"
                  >Открыто</span>
                </td>
                <td><span class="pill pill-work">{{ m.project }}</span></td>
                <td class="mono">{{ m.pagesCount }} холст · {{ m.framesCount }} экр</td>
                <td><span class="pill" :class="m.openComments > 0 ? 'pill-coral' : 'pill-green'">{{ m.openComments > 0 ? `${m.openComments} открытых` : 'Все решены' }}</span></td>
                <td style="text-align:right;" @click.stop>
                  <div class="doc-actions">
                    <button class="icon-act" title="Открыть в браузере" @click="openMockupExternal(m)">
                      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
                    </button>
                    <button class="icon-act" title="Открыть папку макета" @click="api.openInFinder(m.dirPath)">
                      <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
                    </button>
                    <button class="icon-act" style="color:#fda4af;" title="Удалить макет" @click="askDeleteMockup(m)">
                      <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/></svg>
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <!-- LIFE MODE -> HUB (Systemic Glass Cards) -->
      <main v-else-if="view === 'life' && overview && !lifeCat" class="hub-page">
        <div>
          <h1 class="doc-title" style="font-size:20px;">Личный контекст</h1>
          <div class="muted" style="font-size:12.5px; margin-top:3px;">Приватные факты, здоровье и предпочтения для бытовых задач (не пушатся в git).</div>
        </div>

        <div class="sys-grid">
          <button class="sys-card" style="--card-glow: rgba(251, 113, 133, 0.22); --icon-col: #fda4af;" @click="lifeCat = 'health'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"/></svg>
                </div>
                <div class="sys-title">Здоровье и анализы</div>
              </div>
              <span class="pill pill-coral">{{ overview.personal.filter(p => p.category === 'health').length }} ф.</span>
            </div>
            <div class="sys-sub">PDF анализов, динамика показателей, врачи и добавки</div>
            <div class="sys-foot"><span class="mono">personal/health/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(245, 158, 11, 0.22); --icon-col: #fcd34d;" @click="lifeCat = 'preferences'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>
                </div>
                <div class="sys-title">Предпочтения</div>
              </div>
              <span class="pill pill-life">{{ overview.personal.filter(p => p.category === 'preferences').length }} ф.</span>
            </div>
            <div class="sys-sub">Еда, покупки, техника, путешествия и стиль общения</div>
            <div class="sys-foot"><span class="mono">personal/preferences/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(239, 68, 68, 0.18); --icon-col: #fca5a5;" @click="lifeCat = 'constraints'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>
                </div>
                <div class="sys-title">Ограничения</div>
              </div>
              <span class="pill">{{ overview.personal.filter(p => p.category === 'constraints').length }} ф.</span>
            </div>
            <div class="sys-sub">Аллергии, непереносимости и важные ограничения для агентов</div>
            <div class="sys-foot"><span class="mono">personal/constraints/</span><span>Открыть →</span></div>
          </button>

          <button class="sys-card" style="--card-glow: rgba(52, 211, 153, 0.18); --icon-col: #6ee7b7;" @click="lifeCat = 'profile'">
            <div class="sys-head">
              <div class="sys-head-left">
                <div class="sys-icon">
                  <svg viewBox="0 0 24 24"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>
                </div>
                <div class="sys-title">Бытовой профиль</div>
              </div>
              <span class="pill pill-green">{{ overview.personal.filter(p => p.category === 'profile').length }} ф.</span>
            </div>
            <div class="sys-sub">Базовые факты, размеры, адреса и бытовой контекст</div>
            <div class="sys-foot"><span class="mono">personal/profile/</span><span>Открыть →</span></div>
          </button>
        </div>
      </main>

      <!-- LIFE MODE -> INSIDE CATEGORY (Single sidebar, zero double tabs) -->
      <div v-else-if="view === 'life' && overview && lifeCat" class="explorer" style="grid-template-columns: 270px 1fr;">
        <section class="col-list">
          <div class="col-back">
            <button class="btn-ghost col-back-btn" @click="lifeCat = null">← Жизнь</button>
            <span class="col-back-title">{{ lifeCatLabel }}</span>
            <button
              class="add-btn"
              title="Новая заметка"
              @click="showAddNote = { dir: `${overview.agentHome}/personal/${lifeCat}`, label: 'Новая личная заметка' }"
            >+</button>
          </div>
          <input v-model="listFilter" class="search-input" placeholder="Фильтр…" />
          <button
            v-for="d in filteredLifeDocs"
            :key="d.id"
            class="list-item"
            :class="{ active: selectedDoc?.path === d.path }"
            @click="selectedDoc = d"
          >
            <div class="list-item-t">{{ d.title }}</div>
            <div class="list-item-s">{{ d.snippet || d.filename }}</div>
          </button>
          <div v-if="filteredLifeDocs.length === 0" class="muted" style="font-size:12px; padding:12px;">Пусто</div>
        </section>

        <DocViewer :doc="selectedDoc" @saved="refresh(true)" @delete="askDeleteDoc" @toast="showToast" />
      </div>
      </div>
    </div>

    <!-- ==================== TABS DROPDOWN & CONTEXT MENU ==================== -->
    <div v-if="showTabsMenu" class="pop-backdrop" @click="showTabsMenu = false">
      <div class="tabs-dropdown" @click.stop>
        <div class="tabs-dd-head">
          <span>Открытые вкладки ({{ tabs.length }})</span>
          <button class="tabs-dd-clear" @click="closeAllUnpinnedTabs">Закрыть все</button>
        </div>
        <div class="tabs-dd-list">
          <div
            v-for="(t, i) in tabs"
            :key="t.id"
            class="tabs-dd-row"
            :class="{ active: t.id === activeTabId }"
            @click="activateTab(t.id)"
          >
            <span class="tabs-dd-title">{{ t.title }}</span>
            <div class="tabs-dd-right">
              <span v-if="t.pinned" class="pill pill-work" style="font-size:10px; padding:1px 6px;">Закреплена</span>
              <span v-else-if="i < 9" class="kbd" style="font-size:10px;">⌘{{ i + 1 }}</span>
              <button
                v-if="!t.pinned"
                class="tab-close"
                title="Закрыть"
                @click.stop="closeTab(t.id)"
              >
                ×
              </button>
            </div>
          </div>
        </div>
        <div class="tabs-dd-mode">
          <div class="tabs-dd-mode-lbl">Когда агент открывает новую страницу</div>
          <div class="tabs-dd-mode-pair">
            <button
              class="tabs-dd-opt"
              :class="{ selected: agentOpenMode === 'background' }"
              @click="setAgentOpenMode('background')"
            >
              В фоне рядом
            </button>
            <button
              class="tabs-dd-opt"
              :class="{ selected: agentOpenMode === 'focus' }"
              @click="setAgentOpenMode('focus')"
            >
              Сразу переходить
            </button>
          </div>
        </div>
      </div>
    </div>

    <div v-if="tabCtxMenu" class="pop-backdrop" @click="tabCtxMenu = null" @contextmenu.prevent="tabCtxMenu = null">
      <div
        class="tab-ctx-menu"
        :style="{ left: `${tabCtxMenu.x}px`, top: `${tabCtxMenu.y}px` }"
        @click.stop
      >
        <button class="ctx-row" @click="reloadTab(tabCtxMenu.tabId)">
          <span>Обновить вкладку</span>
          <span class="ctx-kbd">⌘R</span>
        </button>
        <button class="ctx-row" @click="togglePinTab(tabCtxMenu.tabId)">
          <span>{{ tabs.find((x) => x.id === tabCtxMenu?.tabId)?.pinned ? 'Открепить вкладку' : 'Закрепить вкладку' }}</span>
        </button>
        <button class="ctx-row" @click="duplicateTab(tabCtxMenu.tabId)">
          <span>Дублировать вкладку</span>
        </button>
        <template v-if="tabs.find((x) => x.id === tabCtxMenu?.tabId)?.artifact || tabs.find((x) => x.id === tabCtxMenu?.tabId)?.mockup">
          <div class="ctx-sep" />
          <button class="ctx-row" @click="openTabExternal(tabCtxMenu.tabId)">
            <span>Открыть в браузере</span>
          </button>
          <button class="ctx-row" @click="revealTabInFinder(tabCtxMenu.tabId)">
            <span>Показать в Finder</span>
          </button>
        </template>
        <div class="ctx-sep" />
        <button class="ctx-row" @click="closeTabsToRight(tabCtxMenu.tabId)">
          <span>Закрыть вкладки справа</span>
        </button>
        <button class="ctx-row" @click="closeOtherTabs(tabCtxMenu.tabId)">
          <span>Закрыть другие вкладки</span>
        </button>
        <button
          v-if="!tabs.find((x) => x.id === tabCtxMenu?.tabId)?.pinned"
          class="ctx-row danger"
          @click="closeTab(tabCtxMenu.tabId)"
        >
          <span>Закрыть вкладку</span>
          <span class="ctx-kbd">⌘W</span>
        </button>
      </div>
    </div>

    <!-- ==================== MODALS ==================== -->
    <div v-if="showCmdK" class="modal-bg" @click.self="showCmdK = false">
      <div class="modal-box" style="width:540px; padding:14px;">
        <input v-model="cmdQuery" class="search-input" style="font-size:14px; padding:10px 12px;" placeholder="Поиск по памяти, скиллам, проектам, макетам, анализам…" autofocus />
        <div style="display:flex; flex-direction:column; gap:3px; max-height:340px; overflow-y:auto;">
          <button
            v-for="r in cmdResults"
            :key="r.id"
            class="recent-row"
            @click="openArtifact = null; openMockup = null; r.open(); showCmdK = false"
          >
            <span class="recent-title">{{ r.title }}</span>
            <span class="pill" :class="r.tagClass">{{ r.entity }}</span>
          </button>
        </div>
      </div>
    </div>

    <div v-if="showAddProject" class="modal-bg" @click.self="showAddProject = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новый проект</h3>
          <button class="add-btn" @click="showAddProject = false">✕</button>
        </div>
        <div class="field"><label>Название</label><input v-model="newProj.name" placeholder="my-app" /></div>
        <div class="field"><label>Ссылка на репозиторий</label><input v-model="newProj.repoUrl" placeholder="https://github.com/..." /></div>
        <div class="field">
          <label>Локальная папка</label>
          <div style="display:flex; gap:6px;">
            <input v-model="newProj.localPath" style="flex:1;" placeholder="~/Projects/..." />
            <button class="btn-ghost" type="button" @click="pickProjectFolder('new')">Выбрать…</button>
          </div>
        </div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddProject = false">Отмена</button>
          <button class="btn-primary" @click="submitAddProject">Создать</button>
        </div>
      </div>
    </div>

    <div v-if="showEditProject" class="modal-bg" @click.self="showEditProject = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Настройки проекта</h3>
          <button class="add-btn" @click="showEditProject = false">✕</button>
        </div>
        <div class="field"><label>Название</label><input v-model="editProj.name" /></div>
        <div class="field"><label>Краткое описание (для карточки)</label><input v-model="editProj.description" placeholder="Например: Основной витринный фронт Nuxt 3 + Vue" /></div>
        <div class="field">
          <label>Ссылка на репозиторий</label>
          <div style="display:flex; gap:6px;">
            <input v-model="editProj.repoUrl" style="flex:1;" />
            <button class="btn-ghost" @click="editProj.repoUrl = ''">Убрать</button>
          </div>
        </div>
        <div class="field">
          <label>Локальная папка</label>
          <div style="display:flex; gap:6px;">
            <input v-model="editProj.localPath" style="flex:1;" />
            <button class="btn-ghost" type="button" @click="pickProjectFolder('edit')">Выбрать…</button>
          </div>
        </div>
        <div class="modal-foot" style="justify-content:space-between; padding-top:8px; border-top:1px solid var(--border-soft);">
          <button class="btn-ghost" style="color:#fda4af;" @click="confirmDeleteProject">Удалить</button>
          <div style="display:flex; gap:8px;">
            <button class="btn-ghost" @click="showEditProject = false">Отмена</button>
            <button class="btn-primary" @click="submitEditProject">Сохранить</button>
          </div>
        </div>
      </div>
    </div>

    <div v-if="showAddNote" class="modal-bg" @click.self="showAddNote = null">
      <div class="modal-box">
        <div class="modal-head">
          <h3>{{ showAddNote.label }}</h3>
          <button class="add-btn" @click="showAddNote = null">✕</button>
        </div>
        <div class="field"><label>Заголовок</label><input v-model="newNote.title" placeholder="Например: Биохимия крови · Декабрь 2026" /></div>
        <div class="field"><label>Имя файла (опционально)</label><input v-model="newNote.filename" placeholder="2026-12-biochemistry.md" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddNote = null">Отмена</button>
          <button class="btn-primary" @click="submitAddNote">Создать</button>
        </div>
      </div>
    </div>

    <div v-if="showAddSkill" class="modal-bg" @click.self="showAddSkill = null">
      <div class="modal-box">
        <div class="modal-head">
          <h3>{{ showAddSkill.label }}</h3>
          <button class="add-btn" @click="showAddSkill = null">✕</button>
        </div>
        <div class="field"><label>Имя скилла</label><input v-model="newSkill.name" placeholder="например, deploy-helper" /></div>
        <div class="field"><label>Краткое описание</label><input v-model="newSkill.description" placeholder="Когда и зачем агенту использовать скилл" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddSkill = null">Отмена</button>
          <button class="btn-primary" @click="submitAddSkill">Создать скилл</button>
        </div>
      </div>
    </div>

    <div v-if="showAddMcp" class="modal-bg" @click.self="showAddMcp = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Добавить MCP-сервер</h3>
          <button class="add-btn" @click="showAddMcp = false">✕</button>
        </div>
        <div class="field"><label>Название</label><input v-model="newMcp.name" placeholder="например, linear" /></div>
        <div class="field"><label>Команда запуска или URL</label><input v-model="newMcp.command" placeholder="~/agent-home/mcp/..." /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddMcp = false">Отмена</button>
          <button class="btn-primary" @click="submitAddMcp">Добавить</button>
        </div>
      </div>
    </div>

    <div v-if="showAddArtifact" class="modal-bg" @click.self="showAddArtifact = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новый артефакт</h3>
          <button class="add-btn" @click="showAddArtifact = false">✕</button>
        </div>
        <div class="field"><label>Название</label><input v-model="newArtifact.title" placeholder="Например: Схема архитектуры" /></div>
        <div class="field"><label>Проект</label><input v-model="newArtifact.project" placeholder="general" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddArtifact = false">Отмена</button>
          <button class="btn-primary" @click="submitAddArtifact">Создать HTML</button>
        </div>
      </div>
    </div>

    <div v-if="showAddMockup" class="modal-bg" @click.self="showAddMockup = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новый макет</h3>
          <button class="add-btn" @click="showAddMockup = false">✕</button>
        </div>
        <div class="field"><label>Название макета</label><input v-model="newMockup.name" placeholder="Например: Новый чекаут" /></div>
        <div class="field"><label>Проект</label><input v-model="newMockup.project" placeholder="agent-home" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddMockup = false">Отмена</button>
          <button class="btn-primary" @click="submitAddMockup">Создать холст</button>
        </div>
      </div>
    </div>

    <div v-if="showAddTask" class="modal-bg" @click.self="showAddTask = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новая задача</h3>
          <button class="add-btn" @click="showAddTask = false">✕</button>
        </div>
        <div class="field"><label>Название задачи</label><input v-model="newTaskTitle" placeholder="Например: Пресеты каталога на мобилке" @keydown.enter="submitAddTask" /></div>
        <div class="field"><label>ID задачи (опционально)</label><input v-model="newTaskId" placeholder="По умолчанию T-01, T-02… или свой, напр. WEBFRONT-1985" @keydown.enter="submitAddTask" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddTask = false">Отмена</button>
          <button class="btn-primary" @click="submitAddTask">Создать задачу</button>
        </div>
      </div>
    </div>

    <div v-if="showAddTaskArtifact" class="modal-bg" @click.self="showAddTaskArtifact = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новый артефакт задачи</h3>
          <button class="add-btn" @click="showAddTaskArtifact = false">✕</button>
        </div>
        <div class="field"><label>Название</label><input v-model="newTaskArtifactTitle" placeholder="Например: Багрепорт по сетке" @keydown.enter="submitAddTaskArtifact" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddTaskArtifact = false">Отмена</button>
          <button class="btn-primary" @click="submitAddTaskArtifact">Создать HTML</button>
        </div>
      </div>
    </div>

    <div v-if="showAddTaskMockup" class="modal-bg" @click.self="showAddTaskMockup = false">
      <div class="modal-box">
        <div class="modal-head">
          <h3>Новый макет задачи</h3>
          <button class="add-btn" @click="showAddTaskMockup = false">✕</button>
        </div>
        <div class="field"><label>Название макета</label><input v-model="newTaskMockupName" placeholder="Например: Редизайн фильтров каталога" @keydown.enter="submitAddTaskMockup" /></div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="showAddTaskMockup = false">Отмена</button>
          <button class="btn-primary" @click="submitAddTaskMockup">Создать холст</button>
        </div>
      </div>
    </div>

    <div v-if="coverModalProject" class="modal-bg" @click.self="coverModalProject = null">
      <div class="modal-box" style="width:420px;">
        <div class="modal-head">
          <h3>Задник · {{ coverModalProject.name }}</h3>
          <button class="add-btn" @click="coverModalProject = null">✕</button>
        </div>
        <div class="muted" style="font-size:12px;">Выбери градиент, живой видео-фон или загрузи свою картинку / видео (MP4, WebM, MOV).</div>
        <div class="cover-grid">
          <button
            v-for="pr in COVER_PRESETS"
            :key="pr.id"
            class="cover-swatch"
            :class="{ active: activeCoverPresetId(coverModalProject) === pr.id }"
            :style="pr.image ? { backgroundImage: `url('${pr.image}')` } : { background: pr.css }"
            @click="selectCoverPreset(coverModalProject, pr.id)"
          >
            <span class="cover-swatch-label">{{ pr.label }}</span>
          </button>
        </div>
        <div class="modal-foot" style="justify-content:space-between; padding-top:8px; border-top:1px solid var(--border-soft);">
          <button class="btn-ghost" @click="pickCustomCover(coverModalProject)">🎬 Картинка или видео…</button>
          <button class="btn-primary" @click="coverModalProject = null">Готово</button>
        </div>
      </div>
    </div>

    <div v-if="confirmDelete" class="modal-bg" @click.self="confirmDelete = null">
      <div class="modal-box" style="width:390px;">
        <div class="modal-head">
          <h3>{{ confirmDelete.title }}</h3>
          <button class="add-btn" @click="confirmDelete = null">✕</button>
        </div>
        <div style="font-size:13px; color:var(--text-2); line-height:1.5;">{{ confirmDelete.text }}</div>
        <div class="modal-foot">
          <button class="btn-ghost" @click="confirmDelete = null">Отмена</button>
          <button class="btn-primary" style="background:#dc2626; border-color:#dc2626;" @click="runConfirmedDelete">Удалить</button>
        </div>
      </div>
    </div>

    <div
      v-if="dragGhost"
      class="drag-ghost"
      :style="{ left: `${dragGhost.x}px`, top: `${dragGhost.y}px` }"
    >
      ⋮⋮ {{ dragGhost.name }}
    </div>

    <div v-if="agentToast" class="agent-toast">
      <div class="agent-toast-text">
        <span class="agent-toast-kicker">{{ agentToast.kicker }}</span>
        <span class="agent-toast-title">{{ agentToast.title }}</span>
      </div>
      <div class="agent-toast-actions">
        <button class="btn-primary" style="padding:5px 11px; font-size:12px;" @click="activateTab(agentToast.tabId); agentToast = null">
          Перейти
        </button>
        <button class="icon-act" style="width:26px; height:26px;" @click="agentToast = null">×</button>
      </div>
    </div>

    <div v-if="toastMsg" class="toast">{{ toastMsg }}</div>
  </div>
</template>

<style scoped>
.launcher-center {
  position: relative;
  z-index: 2;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 22px;
  padding: 24px 20px;
}
.launcher-time {
  font-size: 58px;
  font-weight: 700;
  letter-spacing: -0.04em;
  line-height: 1;
  color: var(--time-color);
  text-shadow: var(--time-shadow);
}
.launcher-search {
  width: 600px;
  max-width: 100%;
  background: var(--card-bg);
  backdrop-filter: blur(22px);
  -webkit-backdrop-filter: blur(22px);
  border: 1px solid var(--card-border);
  border-radius: 16px;
  padding: 15px 18px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-family: inherit;
  font-size: 14.5px;
  color: var(--text-2);
  cursor: pointer;
  box-shadow: var(--card-shadow);
}
.launcher-search:hover { border-color: var(--accent-work); }
.doors {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 16px;
  width: 600px;
  max-width: 100%;
}
.door {
  background: var(--card-bg);
  backdrop-filter: blur(20px);
  -webkit-backdrop-filter: blur(20px);
  border: 1px solid var(--card-border);
  border-radius: 18px;
  padding: 20px 22px;
  text-align: left;
  font-family: inherit;
  color: var(--text);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 8px;
  box-shadow: var(--card-shadow);
  transition: transform 0.14s, border-color 0.14s;
}
.door:hover { transform: translateY(-2px); border-color: var(--accent-work); }
.door-work { border-top: 2px solid var(--accent-work); }
.door-life { border-top: 2px solid var(--accent-life); }
.door-kicker {
  font-size: 11.5px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  display: flex;
  justify-content: space-between;
}
.door-title { font-size: 20px; font-weight: 700; letter-spacing: -0.02em; }
.door-sub { font-size: 12.5px; color: var(--text-2); line-height: 1.45; }

.recents {
  width: 600px;
  max-width: 100%;
  background: var(--card-bg);
  backdrop-filter: blur(18px);
  -webkit-backdrop-filter: blur(18px);
  border: 1px solid var(--card-border);
  border-radius: 16px;
  padding: 12px 14px;
  box-shadow: var(--card-shadow);
}
.recents-head {
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--muted);
  padding: 2px 8px 8px;
}
.recents-list { display: flex; flex-direction: column; gap: 2px; }
.recent-row {
  border: 0;
  background: transparent;
  width: 100%;
  text-align: left;
  font-family: inherit;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 12px;
  padding: 8px;
  border-radius: 9px;
  font-size: 13px;
  cursor: pointer;
}
.recent-row:hover { background: var(--glass-hover); }
.recent-title {
  font-weight: 600;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  min-width: 0;
}
.vault-corner {
  position: fixed;
  left: 22px;
  bottom: 18px;
  z-index: 10;
  background: var(--glass);
  backdrop-filter: blur(14px);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 7px 13px;
  font-family: inherit;
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
}
.vault-corner:hover { border-color: var(--accent-work); }

.onboard-card {
  width: 580px;
  max-width: 100%;
  background: var(--glass);
  backdrop-filter: blur(24px) saturate(140%);
  -webkit-backdrop-filter: blur(24px) saturate(140%);
  border: 1px solid var(--border);
  border-radius: 20px;
  padding: 26px 28px;
  box-shadow: 0 28px 80px rgba(0, 0, 0, 0.52);
  display: flex;
  flex-direction: column;
  gap: 20px;
}
.onboard-head {
  display: flex;
  align-items: center;
  gap: 16px;
}
.onboard-icon {
  width: 60px;
  height: 60px;
  border-radius: 14px;
  object-fit: cover;
  image-rendering: pixelated;
  border: 1px solid var(--border);
  flex-shrink: 0;
}
.onboard-title {
  margin: 0 0 4px;
  font-size: 22px;
  font-weight: 700;
  letter-spacing: -0.02em;
}
.onboard-sub {
  font-size: 13px;
  color: var(--text-2);
  line-height: 1.45;
}
.onboard-actions {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.onboard-opt {
  width: 100%;
  text-align: left;
  font-family: inherit;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  border-radius: 13px;
  padding: 14px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  cursor: pointer;
  color: var(--text);
  transition: transform 0.12s, border-color 0.12s, background 0.12s;
}
.onboard-opt:hover {
  background: var(--glass-hover);
  border-color: var(--border);
  transform: translateY(-1px);
}
.onboard-opt-primary {
  border-color: rgba(129, 140, 248, 0.45);
  background: rgba(129, 140, 248, 0.1);
}
.onboard-opt-primary:hover {
  border-color: var(--accent-work);
  background: rgba(129, 140, 248, 0.16);
}
.onboard-opt-title {
  font-size: 14px;
  font-weight: 600;
  margin-bottom: 3px;
}
.onboard-opt-path {
  font-size: 11.5px;
  color: var(--text-2);
  word-break: break-all;
}
.onboard-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border-soft);
}

.theme-corner {
  position: fixed;
  right: 22px;
  bottom: 18px;
  z-index: 10;
  background: var(--glass);
  backdrop-filter: blur(14px);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 7px 13px;
  font-family: inherit;
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  cursor: pointer;
}
.theme-corner:hover { border-color: var(--accent-work); }

.stat-chip {
  font-family: var(--mono);
  font-size: 11px;
  color: var(--text-2);
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  border-radius: 6px;
  padding: 2px 7px;
}
.seg-row {
  display: flex;
  gap: 4px;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  border-radius: 8px;
  padding: 3px;
  margin-bottom: 4px;
}
.seg-btn {
  flex: 1;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-family: inherit;
  font-size: 11.5px;
  font-weight: 600;
  padding: 5px 8px;
  border-radius: 6px;
  cursor: pointer;
}
.seg-btn.active {
  background: var(--glass-active);
  color: var(--text);
}
.res-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
  gap: 10px;
}
.res-card {
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  border-radius: 10px;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  cursor: pointer;
}
.res-card:hover {
  background: var(--glass-hover);
  border-color: var(--border);
}
.res-thumb {
  height: 92px;
  border-radius: 7px;
  background: rgba(129, 140, 248, 0.1);
  border: 1px dashed rgba(129, 140, 248, 0.28);
  display: grid;
  place-items: center;
  font-family: var(--mono);
  font-size: 12px;
  color: var(--accent-work);
  overflow: hidden;
}
.res-name {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.res-meta {
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--muted);
}

/* ==================== BROWSER TAB BAR & NAVIGATION ==================== */
.tabbar-shell {
  position: relative;
  z-index: 15;
  flex-shrink: 0;
  width: 100%;
}
.tabbar-shell.is-floating {
  margin-bottom: 4px;
}
.tabbar {
  height: 42px;
  padding: 5px 10px 0 10px;
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 8px;
  background: var(--glass);
  backdrop-filter: blur(22px) saturate(135%);
  -webkit-backdrop-filter: blur(22px) saturate(135%);
  border: 1px solid var(--border);
  border-radius: 16px 16px 0 0;
  border-bottom: 1px solid var(--border-soft);
}
.tabbar-shell.is-floating .tabbar {
  border-radius: 14px;
  border-bottom: 1px solid var(--border);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.28);
}
.app-window-tabbed {
  border-top: none !important;
  border-radius: 0 0 18px 18px !important;
}
.viewer-shell {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
}
.tabbar-left {
  display: flex;
  align-items: flex-end;
  gap: 4px;
  min-width: 0;
  flex: 1;
  overflow-x: auto;
  overflow-y: hidden;
  scrollbar-width: none;
}
.tabbar-left::-webkit-scrollbar {
  display: none;
}
.tab-item {
  height: 35px;
  padding: 0 8px 0 10px;
  border-radius: 10px 10px 0 0;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-2);
  background: var(--glass-panel);
  border: 1px solid transparent;
  border-bottom: none;
  min-width: 112px;
  max-width: 220px;
  position: relative;
  flex-shrink: 0;
  cursor: pointer;
  user-select: none;
  transition: background 0.12s, color 0.12s, border-color 0.12s;
}
.tab-item:hover {
  background: var(--glass-hover);
  color: var(--text);
}
.tab-item.pinned {
  min-width: 38px;
  max-width: 38px;
  padding: 0;
  justify-content: center;
  background: var(--accent-work-soft);
  border-color: rgba(129, 140, 248, 0.22);
}
.tab-item.active {
  background: var(--glass-solid);
  border-color: var(--border);
  color: var(--text);
  font-weight: 600;
}
.tab-item.has-new {
  border-top: 2px solid var(--accent-work);
  background: var(--accent-work-soft);
  color: var(--text);
}
.tab-item.has-updated {
  border-top: 2px solid var(--green);
  background: var(--green-soft);
  color: var(--text);
}
.tab-icon {
  width: 14px;
  height: 14px;
  flex-shrink: 0;
  stroke: currentColor;
  fill: none;
  stroke-width: 1.9;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.tab-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
  min-width: 0;
}
.tab-tag {
  font-size: 9.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 999px;
  flex-shrink: 0;
}
.tab-tag.indigo {
  background: rgba(129, 140, 248, 0.26);
  color: var(--work-kicker);
}
.tab-tag.green {
  background: var(--green-soft);
  color: var(--green);
}
.tab-close {
  width: 18px;
  height: 18px;
  border-radius: 5px;
  border: 0;
  background: transparent;
  color: var(--muted);
  display: inline-grid;
  place-items: center;
  font-size: 13px;
  line-height: 1;
  flex-shrink: 0;
  cursor: pointer;
  padding: 0;
}
.tab-close:hover {
  background: var(--glass-active);
  color: var(--text);
}
.tab-add {
  width: 28px;
  height: 28px;
  margin-bottom: 4px;
  margin-left: 2px;
  border-radius: 8px;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  color: var(--text-2);
  display: inline-grid;
  place-items: center;
  font-size: 16px;
  font-family: inherit;
  line-height: 1;
  flex-shrink: 0;
  cursor: pointer;
}
.tab-add:hover {
  background: var(--glass-hover);
  color: var(--text);
  border-color: var(--border);
}
.tabbar-right {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 5px;
  flex-shrink: 0;
}
.tab-count-btn {
  height: 27px;
  padding: 0 9px;
  border-radius: 8px;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  color: var(--text-2);
  font-family: inherit;
  font-size: 11.5px;
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  cursor: pointer;
}
.tab-count-btn:hover,
.tab-count-btn.active {
  background: var(--accent-work-soft);
  border-color: rgba(129, 140, 248, 0.42);
  color: var(--text);
}

/* Back / Forward / Refresh + Breadcrumbs */
.nav-hist {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
.nav-btn {
  width: 27px;
  height: 27px;
  border-radius: 7px;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
  color: var(--text);
  display: inline-grid;
  place-items: center;
  cursor: pointer;
  padding: 0;
}
.nav-btn:hover:not(:disabled) {
  background: var(--glass-hover);
  border-color: var(--border);
}
.nav-btn:disabled {
  opacity: 0.34;
  color: var(--muted);
  cursor: default;
}
.nav-btn svg {
  width: 14px;
  height: 14px;
  stroke: currentColor;
  fill: none;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.crumbs {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12.5px;
  min-width: 0;
  padding: 3px 9px;
  border-radius: 8px;
  background: var(--glass-panel);
  border: 1px solid var(--border-soft);
}
.crumb-btn {
  border: 0;
  background: transparent;
  color: var(--text-2);
  font-family: inherit;
  font-size: 12.5px;
  padding: 2px 6px;
  border-radius: 6px;
  white-space: nowrap;
  cursor: pointer;
}
.crumb-btn:hover {
  background: var(--glass-hover);
  color: var(--text);
}
.crumb-sep {
  color: var(--muted);
  font-size: 11px;
}
.crumb-cur {
  color: var(--text);
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Tabs Dropdown & Context Menu */
.pop-backdrop {
  position: fixed;
  inset: 0;
  z-index: 60;
}
.tabs-dropdown {
  position: fixed;
  top: 82px;
  right: 22px;
  width: 330px;
  max-width: calc(100vw - 32px);
  background: var(--glass-solid);
  backdrop-filter: blur(22px);
  -webkit-backdrop-filter: blur(22px);
  border: 1px solid var(--border);
  border-radius: 13px;
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.48);
  overflow: hidden;
}
.tabs-dd-head {
  padding: 11px 14px;
  border-bottom: 1px solid var(--border-soft);
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
}
.tabs-dd-clear {
  border: 0;
  background: transparent;
  color: var(--coral);
  font-family: inherit;
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.tabs-dd-list {
  max-height: 280px;
  overflow-y: auto;
}
.tabs-dd-row {
  padding: 9px 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12.5px;
  border-bottom: 1px solid var(--border-soft);
  cursor: pointer;
}
.tabs-dd-row:hover {
  background: var(--glass-hover);
}
.tabs-dd-row.active {
  background: var(--accent-work-soft);
  font-weight: 600;
}
.tabs-dd-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
.tabs-dd-right {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.tabs-dd-mode {
  padding: 12px 14px;
  background: var(--glass-panel);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.tabs-dd-mode-lbl {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-2);
}
.tabs-dd-mode-pair {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
}
.tabs-dd-opt {
  padding: 7px 9px;
  border-radius: 8px;
  border: 1px solid var(--border-soft);
  background: transparent;
  font-family: inherit;
  font-size: 11.5px;
  color: var(--muted);
  font-weight: 500;
  cursor: pointer;
}
.tabs-dd-opt.selected {
  background: var(--accent-work-soft);
  border-color: rgba(129, 140, 248, 0.45);
  color: var(--text);
  font-weight: 600;
}

.tab-ctx-menu {
  position: fixed;
  width: 236px;
  padding: 6px;
  background: var(--glass-solid);
  backdrop-filter: blur(22px);
  -webkit-backdrop-filter: blur(22px);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: 0 22px 54px rgba(0, 0, 0, 0.5);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.ctx-row {
  width: 100%;
  border: 0;
  background: transparent;
  padding: 7px 10px;
  border-radius: 7px;
  font-family: inherit;
  font-size: 12.5px;
  color: var(--text);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  cursor: pointer;
  text-align: left;
}
.ctx-row:hover {
  background: var(--glass-hover);
}
.ctx-row.danger {
  color: var(--coral);
}
.ctx-sep {
  height: 1px;
  background: var(--border-soft);
  margin: 4px 6px;
}
.ctx-kbd {
  font-family: var(--mono);
  font-size: 11px;
  color: var(--muted);
}

/* Interactive toast when agent opens/updates a background tab */
.agent-toast {
  position: fixed;
  right: 24px;
  bottom: 24px;
  z-index: 55;
  width: 370px;
  max-width: calc(100vw - 40px);
  background: var(--glass-solid);
  backdrop-filter: blur(20px);
  -webkit-backdrop-filter: blur(20px);
  border: 1px solid rgba(129, 140, 248, 0.45);
  border-radius: 13px;
  padding: 11px 13px;
  box-shadow: 0 20px 50px rgba(0, 0, 0, 0.48);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.agent-toast-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.agent-toast-kicker {
  font-size: 10.5px;
  font-weight: 700;
  color: var(--work-kicker);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.agent-toast-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.agent-toast-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
</style>
