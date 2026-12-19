const usage = 'Cách dùng: bun run ready\nĐọc APP_HOST và APP_PORT từ môi trường hoặc .env.';

function apiUrl() {
  const host = process.env.APP_HOST ?? '127.0.0.1';
  const port = process.env.APP_PORT ?? '3000';
  if (!/^\+?\d+$/.test(port) || Number(port) < 1 || Number(port) > 65535) {
    throw Error('APP_PORT phải là cổng TCP từ 1 đến 65535.');
  }
  if (!host || /[\s/\\@?#]/.test(host)) throw Error('APP_HOST không hợp lệ.');
  const urlHost = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
  return new URL(`http://${urlHost}:${Number(port)}/ready`);
}

const args = process.argv.slice(2);
if (args.length === 1 && ['--help', '-h'].includes(args[0])) {
  console.log(usage);
} else if (args.length) {
  console.error(usage);
  process.exitCode = 2;
} else {
  try {
    const response = await fetch(apiUrl(), { signal: AbortSignal.timeout(5000), redirect: 'error' });
    if (response.status !== 200) {
      console.error(`HTTP ${response.status}`);
      process.exitCode = 1;
    }
    const body = await response.json();
    if (response.status === 200 &&
        (body?.success !== true || body.code !== 'SUCCESS' || body.data?.status !== 'ready')) {
      throw Error('Phản hồi không đúng định dạng readiness của VietGeo.');
    }
    console.log(JSON.stringify(body, null, 2));
  } catch (error) {
    console.error(`Không đọc được API: ${error.message}`);
    process.exitCode = 1;
  }
}
