import { readFileSync } from 'node:fs';

// Bun không tự nạp .env (bunfig.toml tắt), nên đọc APP_HOST/APP_PORT từ .env ở thư mục gốc.
// Biến môi trường của tiến trình được ưu tiên hơn .env, giống cơ chế cấu hình của Rust;
// thiếu cả hai thì dùng mặc định local 127.0.0.1:3000.
function envValue(key) {
  if (process.env[key]) return process.env[key];
  try {
    for (const line of readFileSync(new URL('../.env', import.meta.url), 'utf8').split(/\r?\n/)) {
      const match = line.match(/^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*?)\s*$/);
      if (match && match[1] === key) return match[2].replace(/^"(.*)"$|^'(.*)'$/, '$1$2');
    }
  } catch {
    // Không có .env thì dùng mặc định bên dưới.
  }
  return undefined;
}

const host = envValue('APP_HOST') || '127.0.0.1';
const rawPort = envValue('APP_PORT') || '3000';
const port = /^\d+$/.test(rawPort) ? rawPort : '3000';
const urlHost = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
const url = `http://${urlHost}:${port}${process.argv[2]}`;

try {
  const response = await fetch(url, { signal: AbortSignal.timeout(5000) });
  console.log(JSON.stringify(await response.json(), null, 2));
  if (!response.ok) {
    console.error(`HTTP ${response.status} — ${url}`);
    process.exitCode = 1;
  }
} catch (error) {
  console.error(`Không đọc được ${url}: ${error.message}`);
  process.exitCode = 1;
}
