// Import lại cả v1 và v2 trong một lệnh: migrate -> import v1 -> plan v2 -> apply v2.
// Lệnh plan/apply cần --expect-active/--expect-sha256 lấy từ bản preview; script này
// tự chạy plan, đọc sha256 + base_version rồi truyền vào apply, nên không phải copy tay.
// Chạy lại trên DB đã có dữ liệu là idempotent: v1 ghi lại toàn bộ trong một transaction,
// v2 trùng version + nội dung thì apply trả "skipped" mà không đổi snapshot active.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));

const USAGE = `Import lại danh mục v1 + v2 trong một lệnh.

Usage:
  bun run dataset:import-all [--version <key>] [--data <dir>] [--skip-migrate]
                             [--effective-on YYYY-MM-DD --effective-source <https-url>]
                             [--dry-run]

Mặc định:
  --data          data (thư mục chứa manifest.json/provinces.json/wards.json ở gốc và v1/)
  --version       vietgeo-<built_on>-v<format_version> đọc từ <data>/manifest.json,
                  ví dụ vietgeo-2026-11-02-v5. Chỉ truyền tay khi nội dung v2 đã đổi
                  nhưng muốn dùng khóa riêng; giữ version cũ sẽ lỗi version_conflict.
  --skip-migrate  bỏ bước chạy migrations trước khi import
  --dry-run       chỉ in các lệnh sẽ chạy, không đụng vào PostgreSQL`;

function fail(message, code = 1) {
  console.error(message);
  process.exit(code);
}

function parseArgs(argv) {
  const options = { data: null, version: null, effectiveOn: null, effectiveSource: null, skipMigrate: false, dryRun: false };
  for (let i = 0; i < argv.length; i++) {
    const flag = argv[i];
    const value = () => {
      const next = argv[++i];
      if (!next || next.startsWith('--')) fail(`Thiếu giá trị cho ${flag}.\n\n${USAGE}`, 2);
      return next;
    };
    if (flag === '--help' || flag === '-h') {
      console.log(USAGE);
      process.exit(0);
    } else if (flag === '--data') options.data = value();
    else if (flag === '--version') options.version = value();
    else if (flag === '--effective-on') options.effectiveOn = value();
    else if (flag === '--effective-source') options.effectiveSource = value();
    else if (flag === '--skip-migrate') options.skipMigrate = true;
    else if (flag === '--dry-run') options.dryRun = true;
    else fail(`Không nhận tùy chọn "${flag}".\n\n${USAGE}`, 2);
  }
  if (Boolean(options.effectiveOn) !== Boolean(options.effectiveSource)) {
    fail('--effective-on và --effective-source phải đi cùng nhau.', 2);
  }
  return options;
}

// Khóa version v2 suy từ chính dữ liệu nguồn, để chạy lại đúng khóa đã công bố
// (trùng nội dung -> skipped) thay vì phải gõ tay vietgeo-2026-11-02-v5.
function deriveVersion(dataDir) {
  const manifestPath = path.join(dataDir, 'manifest.json');
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  } catch (error) {
    fail(`Không đọc được ${manifestPath}: ${error.message}`);
  }
  const { built_on: builtOn, format_version: format } = manifest;
  if (!builtOn || format === undefined) {
    fail(`${manifestPath} thiếu built_on/format_version; truyền --version <key> thủ công.`);
  }
  return `vietgeo-${builtOn}-v${format}`;
}

function isVersionKey(value) {
  return value.length >= 1 && value.length <= 96 && value !== 'none' && /^[A-Za-z0-9._-]+$/.test(value);
}

function cargoArgs(...args) {
  return ['run', '--locked', ...args];
}

function printCommand(args) {
  console.log(`  cargo ${args.join(' ')}`);
}

// stdout của import_dataset là một dòng JSON; cargo ghi tiến trình biên dịch ra stderr.
function parseReport(stdout) {
  const lines = (stdout ?? '').split(/\r?\n/).filter(line => line.trim().startsWith('{'));
  for (let i = lines.length - 1; i >= 0; i--) {
    try { return JSON.parse(lines[i]); } catch { /* thử dòng trước */ }
  }
  return null;
}

function run(args, { capture = false } = {}) {
  if (options.dryRun) {
    printCommand(args);
    return { status: 0, stdout: '' };
  }
  const result = spawnSync('cargo', args, {
    cwd: root,
    encoding: 'utf8',
    stdio: capture ? ['inherit', 'pipe', 'inherit'] : 'inherit',
  });
  if (result.error) fail(`Không chạy được cargo: ${result.error.message}`);
  return result;
}

function requireStep(result, label) {
  if (result.status !== 0) fail(`${label} thất bại (cargo exit ${result.status}). Dừng tại đây, chưa chạy bước tiếp.`);
}

function effectiveArgs() {
  return options.effectiveOn
    ? ['--effective-on', options.effectiveOn, '--effective-source', options.effectiveSource]
    : [];
}

function reportHint(code) {
  if (code === 'version_conflict') {
    return '\nGợi ý: khóa version này đã tồn tại với nội dung khác (hoặc nội dung hiện tại đã có ở khóa khác).\n' +
      'Nếu dữ liệu ở data/ đã đổi, chạy lại với khóa mới: bun run dataset:import-all --version <key-mới>';
  }
  if (code === 'older_snapshot') {
    return '\nGợi ý: dữ liệu nguồn cũ hơn snapshot đang active; kiểm tra built_on/law_coverage_through trong data/manifest.json.';
  }
  if (code === 'stale_base' || code === 'source_changed') {
    return '\nGợi ý: snapshot active hoặc dữ liệu nguồn vừa thay đổi giữa plan và apply. Chạy lại lệnh để plan lại.';
  }
  return '';
}

const options = parseArgs(process.argv.slice(2));
const dataDir = options.data ? path.resolve(process.cwd(), options.data) : path.join(root, 'data');
const version = options.version ?? deriveVersion(dataDir);
if (!isVersionKey(version)) {
  fail(`--version "${version}" không hợp lệ (1-96 ký tự [A-Za-z0-9._-], không dùng "none").`);
}
const v1Dir = path.join(dataDir, 'v1');

console.log(`VietGeo import-all: data=${path.relative(root, dataDir) || dataDir}, version v2=${version}`);

if (!options.skipMigrate) {
  console.log('[1/4] Chạy migrations...');
  requireStep(run(cargoArgs('--bin', 'migrate_database', '--', 'migrations')), 'Migrations');
} else {
  console.log('[1/4] Bỏ qua migrations (--skip-migrate).');
}

console.log('[2/4] Import danh mục v1...');
requireStep(run(cargoArgs('--bin', 'catalog_data', '--', 'import-v1', v1Dir)), 'Import v1');

console.log('[3/4] Plan snapshot v2...');
const planArgs = cargoArgs('--bin', 'import_dataset', '--', 'plan', '--data', dataDir, '--version', version, ...effectiveArgs());
const planResult = run(planArgs, { capture: true });
const plan = parseReport(planResult.stdout);
if (options.dryRun) {
  console.log('[4/4] Apply snapshot v2 (dùng sha256 + base_version từ plan ở trên)...');
  printCommand(cargoArgs('--bin', 'import_dataset', '--', 'apply', '--data', dataDir, '--version', version,
    '--expect-active', '<base_version từ plan>', '--expect-sha256', '<sha256 từ plan>', ...effectiveArgs()));
  console.log('Dry-run: chưa đụng vào PostgreSQL.');
  process.exit(0);
}
if (!plan) fail(`Không đọc được báo cáo plan từ import_dataset (exit ${planResult.status}).`);
if (plan.error) {
  console.error(JSON.stringify(plan, null, 2));
  fail(`Plan v2 thất bại: ${plan.error.code} — ${plan.error.message}${reportHint(plan.error.code)}`);
}
const expectActive = plan.base_version ?? 'none';
console.log(`  plan: base_version=${expectActive}, sha256=${plan.sha256}`);

console.log('[4/4] Apply snapshot v2...');
const applyResult = run(cargoArgs('--bin', 'import_dataset', '--', 'apply', '--data', dataDir, '--version', version,
  '--expect-active', expectActive, '--expect-sha256', plan.sha256, ...effectiveArgs()), { capture: true });
const applied = parseReport(applyResult.stdout);
if (!applied) fail(`Không đọc được báo cáo apply từ import_dataset (exit ${applyResult.status}).`);
if (applied.error) {
  console.error(JSON.stringify(applied, null, 2));
  fail(`Apply v2 thất bại: ${applied.error.code} — ${applied.error.message}${reportHint(applied.error.code)}`);
}

const outcome = applied.status === 'skipped'
  ? 'đã có sẵn (skipped), không đổi snapshot active'
  : 'đã công bố snapshot mới';
console.log(`Hoàn tất: v1 đã import lại; v2 ${version} ${outcome}.`);
if (applied.status === 'succeeded') {
  const { counts } = applied;
  console.log(`  v2 diff so với bản trước: +${counts.added} mới, ${counts.changed} đổi, ${counts.absent} không có trong nguồn mới, ${counts.unchanged} giữ nguyên.`);
}
