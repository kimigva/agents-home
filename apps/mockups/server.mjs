import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT || 4321);
const HOST = process.env.HOST || '0.0.0.0';
const PUBLIC_DIR = path.join(__dirname, 'public');
const PROJECTS_DIR = path.join(__dirname, 'projects');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.gif': 'image/gif',
  '.mp4': 'video/mp4',
  '.webm': 'video/webm',
};

function safeSegment(seg) {
  if (!seg || seg.includes('..') || seg.includes('/') || seg.includes('\\')) return null;
  return seg;
}

function sendJson(res, status, data) {
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
  });
  res.end(JSON.stringify(data));
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    let body = '';
    req.on('data', (chunk) => {
      body += chunk;
      if (body.length > 2_000_000) {
        reject(new Error('Body too large'));
        req.destroy();
      }
    });
    req.on('end', () => resolve(body));
    req.on('error', reject);
  });
}

function listProjects() {
  if (!fs.existsSync(PROJECTS_DIR)) return [];
  const entries = fs.readdirSync(PROJECTS_DIR, { withFileTypes: true });
  const projects = [];
  for (const e of entries) {
    if (!e.isDirectory()) continue;
    const manifestPath = path.join(PROJECTS_DIR, e.name, 'project.json');
    if (!fs.existsSync(manifestPath)) continue;
    try {
      const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
      const comments = readComments(e.name);
      projects.push({
        id: e.name,
        name: manifest.name || e.name,
        description: manifest.description || '',
        pagesCount: Array.isArray(manifest.pages) ? manifest.pages.length : 0,
        openComments: comments.filter((c) => c.status !== 'resolved').length,
      });
    } catch {
      // skip invalid manifest
    }
  }
  return projects;
}

function readManifest(projectId) {
  const safe = safeSegment(projectId);
  if (!safe) return null;
  const p = path.join(PROJECTS_DIR, safe, 'project.json');
  if (!fs.existsSync(p)) return null;
  return JSON.parse(fs.readFileSync(p, 'utf8'));
}

function commentsPath(projectId) {
  return path.join(PROJECTS_DIR, projectId, 'comments.json');
}

function readComments(projectId) {
  const p = commentsPath(projectId);
  try {
    if (!fs.existsSync(p)) return [];
    const parsed = JSON.parse(fs.readFileSync(p, 'utf8'));
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeComments(projectId, list) {
  fs.writeFileSync(commentsPath(projectId), JSON.stringify(list, null, 2) + '\n', 'utf8');
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url || '/', `http://localhost:${PORT}`);
  const pathname = decodeURIComponent(url.pathname);

  // Main shell UI
  if (req.method === 'GET' && (pathname === '/' || pathname === '/index.html')) {
    const html = fs.readFileSync(path.join(PUBLIC_DIR, 'index.html'), 'utf8');
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
    res.end(html);
    return;
  }

  // API: list projects
  if (req.method === 'GET' && pathname === '/api/projects') {
    sendJson(res, 200, listProjects());
    return;
  }

  // API: get project manifest
  const projectMatch = pathname.match(/^\/api\/projects\/([^/]+)$/);
  if (req.method === 'GET' && projectMatch) {
    const id = safeSegment(projectMatch[1]);
    const manifest = id ? readManifest(id) : null;
    if (!manifest) return sendJson(res, 404, { error: 'Project not found' });
    sendJson(res, 200, { id, ...manifest });
    return;
  }

  // API: rename canvas page
  const pageMatch = pathname.match(/^\/api\/projects\/([^/]+)\/pages\/([^/]+)$/);
  if (req.method === 'PATCH' && pageMatch) {
    const id = safeSegment(pageMatch[1]);
    const pageId = decodeURIComponent(pageMatch[2]);
    const manifest = id ? readManifest(id) : null;
    if (!manifest) return sendJson(res, 404, { error: 'Project not found' });
    try {
      const body = JSON.parse(await readBody(req));
      const newName = String(body.name || '').trim();
      if (!newName) return sendJson(res, 400, { error: 'Page name required' });
      const page = (manifest.pages || []).find((p) => p.id === pageId);
      if (!page) return sendJson(res, 404, { error: 'Page not found' });
      page.name = newName;
      fs.writeFileSync(
        path.join(PROJECTS_DIR, id, 'project.json'),
        JSON.stringify(manifest, null, 2) + '\n',
        'utf8',
      );
      sendJson(res, 200, { id, ...manifest });
    } catch (err) {
      sendJson(res, 400, { error: err.message });
    }
    return;
  }

  // API: project comments list / create
  const commentsMatch = pathname.match(/^\/api\/projects\/([^/]+)\/comments$/);
  if (commentsMatch) {
    const id = safeSegment(commentsMatch[1]);
    if (!id || !readManifest(id)) return sendJson(res, 404, { error: 'Project not found' });

    if (req.method === 'GET') {
      sendJson(res, 200, readComments(id));
      return;
    }

    if (req.method === 'POST') {
      try {
        const body = JSON.parse(await readBody(req));
        const text = String(body.text || '').trim();
        if (!text) return sendJson(res, 400, { error: 'Comment text required' });
        const list = readComments(id);
        const item = {
          id: `c_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          pageId: String(body.pageId || ''),
          frameId: body.frameId ? String(body.frameId) : null,
          frameTitle: body.frameTitle ? String(body.frameTitle) : 'Холст',
          x: Math.round(Number(body.x ?? 0)),
          y: Math.round(Number(body.y ?? 0)),
          text,
          status: 'open',
          author: String(body.author || 'Ты'),
          replies: [],
          createdAt: new Date().toISOString(),
        };
        list.push(item);
        writeComments(id, list);
        sendJson(res, 201, item);
      } catch (err) {
        sendJson(res, 400, { error: err.message });
      }
      return;
    }

    if (req.method === 'DELETE') {
      writeComments(id, []);
      sendJson(res, 200, { ok: true });
      return;
    }
  }

  // API: single comment update / delete
  const singleCommentMatch = pathname.match(/^\/api\/projects\/([^/]+)\/comments\/([^/]+)$/);
  if (singleCommentMatch) {
    const id = safeSegment(singleCommentMatch[1]);
    const commentId = singleCommentMatch[2];
    if (!id || !readManifest(id)) return sendJson(res, 404, { error: 'Project not found' });

    const list = readComments(id);
    const idx = list.findIndex((c) => c.id === commentId);
    if (idx === -1) return sendJson(res, 404, { error: 'Comment not found' });

    if (req.method === 'PATCH') {
      try {
        const body = JSON.parse(await readBody(req));
        if (typeof body.text === 'string' && body.text.trim()) list[idx].text = body.text.trim();
        if (typeof body.status === 'string') list[idx].status = body.status;
        if (typeof body.agentReply === 'string') list[idx].agentReply = body.agentReply;
        list[idx].updatedAt = new Date().toISOString();
        writeComments(id, list);
        sendJson(res, 200, list[idx]);
      } catch (err) {
        sendJson(res, 400, { error: err.message });
      }
      return;
    }

    if (req.method === 'DELETE') {
      const next = list.filter((c) => c.id !== commentId);
      writeComments(id, next);
      sendJson(res, 200, { ok: true });
      return;
    }
  }

  // API: append reply to a comment thread
  const replyMatch = pathname.match(/^\/api\/projects\/([^/]+)\/comments\/([^/]+)\/replies$/);
  if (replyMatch && req.method === 'POST') {
    const id = safeSegment(replyMatch[1]);
    const commentId = replyMatch[2];
    if (!id || !readManifest(id)) return sendJson(res, 404, { error: 'Project not found' });

    const list = readComments(id);
    const idx = list.findIndex((c) => c.id === commentId);
    if (idx === -1) return sendJson(res, 404, { error: 'Comment not found' });

    try {
      const body = JSON.parse(await readBody(req));
      const text = String(body.text || '').trim();
      if (!text) return sendJson(res, 400, { error: 'Reply text required' });

      const comment = list[idx];
      if (!Array.isArray(comment.replies)) {
        comment.replies = [];
        if (comment.agentReply) {
          comment.replies.push({
            id: `r_legacy_${Date.now()}`,
            author: 'Агент',
            text: comment.agentReply,
            createdAt: comment.updatedAt || comment.createdAt,
          });
          delete comment.agentReply;
        }
      }

      const author = String(body.author || 'Ты');
      comment.replies.push({
        id: `r_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        author,
        text,
        createdAt: new Date().toISOString(),
      });
      if (author !== 'Агент' && comment.status === 'resolved') {
        comment.status = 'open';
      }
      comment.updatedAt = new Date().toISOString();
      writeComments(id, list);
      sendJson(res, 201, comment);
    } catch (err) {
      sendJson(res, 400, { error: err.message });
    }
    return;
  }

  // API: edit or delete a single reply inside a comment thread
  const singleReplyMatch = pathname.match(/^\/api\/projects\/([^/]+)\/comments\/([^/]+)\/replies\/([^/]+)$/);
  if (singleReplyMatch) {
    const id = safeSegment(singleReplyMatch[1]);
    const commentId = singleReplyMatch[2];
    const replyId = singleReplyMatch[3];
    if (!id || !readManifest(id)) return sendJson(res, 404, { error: 'Project not found' });

    const list = readComments(id);
    const idx = list.findIndex((c) => c.id === commentId);
    if (idx === -1) return sendJson(res, 404, { error: 'Comment not found' });

    const comment = list[idx];
    if (!Array.isArray(comment.replies)) comment.replies = [];
    const rIdx = comment.replies.findIndex((r) => r.id === replyId);
    if (rIdx === -1) return sendJson(res, 404, { error: 'Reply not found' });

    if (req.method === 'PATCH') {
      try {
        const body = JSON.parse(await readBody(req));
        const text = String(body.text || '').trim();
        if (!text) return sendJson(res, 400, { error: 'Reply text required' });
        comment.replies[rIdx].text = text;
        comment.replies[rIdx].updatedAt = new Date().toISOString();
        comment.updatedAt = new Date().toISOString();
        writeComments(id, list);
        sendJson(res, 200, comment);
      } catch (err) {
        sendJson(res, 400, { error: err.message });
      }
      return;
    }

    if (req.method === 'DELETE') {
      comment.replies.splice(rIdx, 1);
      comment.updatedAt = new Date().toISOString();
      writeComments(id, list);
      sendJson(res, 200, comment);
      return;
    }
  }

  // Serve frame HTML/assets: /frames/:project/:file
  const frameMatch = pathname.match(/^\/frames\/([^/]+)\/(.+)$/);
  if (req.method === 'GET' && frameMatch) {
    const id = safeSegment(frameMatch[1]);
    const rel = frameMatch[2];
    if (!id || rel.includes('..')) {
      res.writeHead(400);
      res.end('Bad path');
      return;
    }
    const filePath = path.join(PROJECTS_DIR, id, 'frames', rel);
    if (!fs.existsSync(filePath) || !fs.statSync(filePath).isFile()) {
      res.writeHead(404);
      res.end('Frame not found');
      return;
    }
    const ext = path.extname(filePath).toLowerCase();
    res.writeHead(200, {
      'Content-Type': MIME[ext] || 'application/octet-stream',
      'Cache-Control': 'no-store',
    });
    fs.createReadStream(filePath).pipe(res);
    return;
  }

  res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
  res.end('Not found');
});

server.listen(PORT, HOST, () => {
  console.log(`Mockups Engine running at http://localhost:${PORT} (host ${HOST})`);
});
