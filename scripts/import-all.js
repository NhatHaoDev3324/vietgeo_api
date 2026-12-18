import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const root = fileURLToPath(new URL('..', import.meta.url));
const usage = 'Cách dùng: bun run dataset:import --data <dir> [--skip-migrate] [--dry-run]';

function parse() {
  try {
    return parseArgs({
      options: {
        data: { type: 'string' },
        'skip-migrate': { type: 'boolean' },
        'dry-run': { type: 'boolean' },
        help: { type: 'boolean', short: 'h' },
      },
    }).values;
  } catch (error) {
    console.error(`${error.message}\n${usage}`);
    process.exit(2);
  }
}

const options = parse();
if (options.help) {
  console.log(`${usage}\n<dir> phải chứa v1/ và v2/. Với dữ liệu ban đầu, dùng bun run migrate. --dry-run chỉ in lệnh.`);
  process.exit(0);
}
if (!options.data) {
  console.error(usage);
  process.exit(2);
}
const dataDir = path.resolve(options.data);

function run(binary, ...args) {
  const argv = ['run', '--locked', '--bin', binary, '--', ...args];
  if (options['dry-run']) {
    console.log(`cargo ${argv.map(arg => /\s/.test(arg) ? JSON.stringify(arg) : arg).join(' ')}`);
    return;
  }
  const result = spawnSync('cargo', argv, { cwd: root, stdio: 'inherit' });
  if (result.status !== 0) {
    console.error(`${binary} thất bại: ${result.error?.message ?? result.signal ?? result.status}`);
    process.exit(result.status ?? 1);
  }
}

if (!options['skip-migrate']) run('migrate_database', 'migrations');
run('catalog_data', 'import-all', dataDir);
