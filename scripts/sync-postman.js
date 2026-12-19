import { watch } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const specUrl = new URL('../docs/api/openapi.yaml', import.meta.url);
const methods = new Set(['get', 'head', 'post', 'put', 'delete', 'patch', 'options', 'trace']);
const usage = 'Cách dùng: bun run postman:sync [--dry-run | --watch]';

function findFolder(items, folderId) {
  for (const { id, item } of items) {
    if (!Array.isArray(item)) continue;
    if (id === folderId) return { item };
    const nested = findFolder(item, folderId);
    if (nested) return nested;
  }
}

function identity(method, url) {
  const path = url.match(/\/api\/v[12]\/[^?#]*/)?.[0];
  if (!path) return;
  const template = path.replace(/\{\{[^{}]+\}\}|\{[^{}]+\}|(?<=\/):[\w-]+/g, '{}');
  return `${method.toUpperCase()} ${template}`;
}

export function planRequests(spec, folder) {
  if (!spec.paths || !spec.openapi?.startsWith('3.')) throw Error('OpenAPI không hợp lệ.');
  const seen = new Set();
  const collect = (items) => {
    for (const { item, request } of items) {
      if (item) collect(item);
      if (!request) continue;
      const { url } = request;
      const path = typeof url === 'string' ? url
        : url?.raw || (Array.isArray(url?.path) ? `/${url.path.join('/')}` : undefined);
      const key = path && identity(request.method, path);
      if (key) seen.add(key);
    }
  };
  collect(folder.item ?? []);
  const requests = [];
  for (const [path, entry] of Object.entries(spec.paths)) {
    if (!/^\/api\/v[12]\//.test(path)) continue;
    for (const [method, operation] of Object.entries(entry)) {
      if (!methods.has(method) || !operation.tags?.includes('Administrative units')) continue;
      const key = identity(method, path);
      if (seen.has(key)) continue;
      if (!operation.summary) throw Error(`${key}: cần summary tiếng Việt trong OpenAPI.`);
      seen.add(key);
      requests.push({
        name: operation.summary,
        description: operation.description ?? '',
        method: method.toUpperCase(),
        url: `{{baseUrl}}${path.replace(/\{([\w-]+)\}/g, ':$1')}`,
        headerData: [{ key: 'Accept', value: 'application/json' }],
      });
    }
  }
  return requests;
}

async function main() {
  const { values } = parseArgs({
    options: {
      'dry-run': { type: 'boolean' },
      watch: { type: 'boolean' },
      help: { type: 'boolean', short: 'h' },
    },
  });
  if (values.help) {
    console.log(usage);
    return;
  }
  const loadSpec = async () => Bun.YAML.parse(await Bun.file(specUrl).text());
  if (values['dry-run']) {
    if (values.watch) throw Error('Không kết hợp --dry-run và --watch.');
    const requests = planRequests(await loadSpec(), { item: [] });
    console.log(`Chạy thử: ${requests.length} endpoint từ OpenAPI; không kết nối Postman.`);
    for (const { method, url } of requests) console.log(`${method} ${url}`);
    return;
  }

  const key = process.env.POSTMAN_API_KEY;
  const collectionId = process.env.POSTMAN_COLLECTION_ID;
  const folderId = process.env.POSTMAN_FOLDER_ID;
  const uuid = '[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}';
  if (!key || !new RegExp(`^(?:[0-9]+-)?${uuid}$`, 'i').test(collectionId ?? '') ||
      !new RegExp(`^${uuid}$`, 'i').test(folderId ?? '')) {
    throw Error('Cần POSTMAN_API_KEY, POSTMAN_COLLECTION_ID và POSTMAN_FOLDER_ID trong môi trường.');
  }
  const base = 'https://api.postman.com/collections';
  const rawId = collectionId.slice(-36);
  async function postman(url, options = {}) {
    const response = await fetch(url, {
      ...options,
      headers: { 'X-Api-Key': key, 'Content-Type': 'application/json' },
      redirect: 'error',
      signal: AbortSignal.timeout(15000),
    });
    if (!response.ok) throw Error(`Postman ${options.method ?? 'GET'}: HTTP ${response.status}`);
    return response.json();
  }
  async function sync() {
    const spec = await loadSpec();
    const { collection } = await postman(`${base}/${collectionId}`);
    const folder = findFolder(collection.item ?? [], folderId);
    if (!folder) throw Error('Không tìm thấy folder đích trong collection.');
    const requests = planRequests(spec, folder);
    for (const request of requests) {
      await postman(`${base}/${rawId}/requests?folder=${folderId}`, {
        method: 'POST', body: JSON.stringify(request),
      });
      console.log(`Đã thêm ${request.method} ${request.url}`);
    }
    if (!requests.length) console.log('Không có endpoint mới cần thêm.');
  }
  if (!values.watch) return sync();

  let timer;
  let pending = false;
  let running = false;
  async function drain() {
    pending = true;
    if (running) return;
    running = true;
    try {
      while (pending) {
        pending = false;
        try { await sync(); } catch (error) { console.error(error.message); }
      }
    } finally {
      running = false;
    }
  }
  watch(fileURLToPath(new URL('.', specUrl)), (_, name) => {
    if (name && name !== 'openapi.yaml') return;
    clearTimeout(timer);
    timer = setTimeout(() => void drain(), 250);
  });
  console.log('Đang theo dõi docs/api/openapi.yaml (Ctrl+C để dừng).');
  await drain();
}

if (import.meta.main) {
  try { await main(); } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
