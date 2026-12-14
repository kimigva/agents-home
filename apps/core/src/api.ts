import { invoke } from '@tauri-apps/api/core';
import type { CoreOverview, VaultInfo } from './types';

export const api = {
  getVaultConfig: () => invoke<VaultInfo>('get_vault_config'),
  pickVaultFolder: (prompt?: string) => invoke<string | null>('pick_vault_folder', { prompt }),
  setVaultPath: (path: string) => invoke<string>('set_vault_path', { path }),
  getCoreOverview: () => invoke<CoreOverview>('get_core_overview'),
  connectHarness: (name: string) => invoke<string>('connect_harness', { name }),
  connectAllHarnesses: () => invoke<string>('connect_all_harnesses'),
  linkProjectRepo: (id: string) => invoke<string>('link_project_repo', { id }),
  readTextFile: (path: string) => invoke<string>('read_text_file', { path }),
  writeTextFile: (path: string, content: string) => invoke<void>('write_text_file', { path, content }),
  createProject: (name: string, repoUrl: string, localPath: string) =>
    invoke('create_project', { name, repoUrl, localPath }),
  updateProject: (id: string, name: string, repoUrl: string, localPath: string, description?: string) =>
    invoke<void>('update_project', { id, name, repoUrl, localPath, description }),
  setProjectCover: (id: string, cover: string) =>
    invoke<void>('set_project_cover', { id, cover }),
  pickProjectCoverImage: (id: string) =>
    invoke<string | null>('pick_project_cover_image', { id }),
  reorderProjects: (ids: string[]) =>
    invoke<void>('reorder_projects', { ids }),
  deleteProject: (id: string) => invoke<void>('delete_project', { id }),
  deletePath: (path: string, deleteParentDir = false) =>
    invoke<void>('delete_path', { path, deleteParentDir }),
  createSkill: (skillsDir: string, name: string, description: string) =>
    invoke<string>('create_skill', { skillsDir, name, description }),
  createMockupProject: (name: string, project: string) =>
    invoke<string>('create_mockup_project', { name, project }),
  createArtifact: (title: string, project: string) =>
    invoke<string>('create_artifact', { title, project }),
  createProjectTask: (projectId: string, title: string, customId?: string) =>
    invoke<string>('create_project_task', { projectId, title, customId: customId?.trim() || null }),
  setTaskArchived: (projectId: string, taskId: string, archived: boolean) =>
    invoke<void>('set_task_archived', { projectId, taskId, archived }),
  addTaskResource: (projectId: string, taskId: string) =>
    invoke<string | null>('add_task_resource', { projectId, taskId }),
  createTaskArtifact: (projectId: string, taskId: string, title: string) =>
    invoke<string>('create_task_artifact', { projectId, taskId, title }),
  createTaskMockup: (projectId: string, taskId: string, name: string) =>
    invoke<string>('create_task_mockup', { projectId, taskId, name }),
  upsertMcpServer: (name: string, command: string) =>
    invoke<void>('upsert_mcp_server', { name, command }),
  deleteMcpServer: (name: string) => invoke<void>('delete_mcp_server', { name }),
  openInFinder: (path: string) => invoke<void>('open_in_finder', { path }),
  openExternal: (target: string) => invoke<void>('open_external', { target }),
  ensureMockupsServer: () => invoke<string>('ensure_mockups_server'),
};
