export interface VaultInfo {
  vaultPath: string | null;
  defaultVaultPath: string;
  detectedVaultPath: string | null;
}

export interface DocEntry {
  id: string;
  title: string;
  filename: string;
  path: string;
  relPath: string;
  snippet: string;
  category: string;
  kind: string;
  modifiedMs: number;
}

export interface McpEntry {
  name: string;
  transport: string;
  command: string;
  rawJson: string;
  tokenHint: string;
  tokenExists: boolean | null;
}

export interface HarnessStatus {
  name: string;
  rulesStatus: string;
  rulesOk: boolean;
  skillsStatus: string;
  skillsOk: boolean;
  mcpStatus: string;
  mcpOk: boolean;
}

export interface ArtifactEntry {
  id: string;
  title: string;
  project: string;
  path: string;
  relPath: string;
  isHtml: boolean;
  modifiedMs: number;
}

export interface MockupEntry {
  id: string;
  name: string;
  project: string;
  pagesCount: number;
  framesCount: number;
  openComments: number;
  dirPath: string;
  modifiedMs: number;
}

export interface TaskResource {
  name: string;
  path: string;
  relPath: string;
  ext: string;
  sizeBytes: number;
  isImage: boolean;
  modifiedMs: number;
}

export interface TaskEntry {
  id: string;
  title: string;
  archived: boolean;
  dirPath: string;
  relDir: string;
  contextDoc: DocEntry;
  resources: TaskResource[];
  artifacts: ArtifactEntry[];
  mockups: MockupEntry[];
  modifiedMs: number;
}

export interface ProjectSummary {
  id: string;
  name: string;
  repoUrl: string;
  localPath: string;
  cover: string;
  description: string;
  repoLinked: boolean;
  skillConflicts: string[];
  tasks: TaskEntry[];
  memory: DocEntry[];
  skills: DocEntry[];
  artifacts: ArtifactEntry[];
  mockups: MockupEntry[];
}

export interface CoreOverview {
  agentHome: string;
  vaultName: string;
  memory: DocEntry[];
  skills: DocEntry[];
  mcp: McpEntry[];
  agentsMd: DocEntry | null;
  harnesses: HarnessStatus[];
  projects: ProjectSummary[];
  artifacts: ArtifactEntry[];
  mockups: MockupEntry[];
  personal: DocEntry[];
}
