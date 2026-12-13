function apiUrl() {
  const host = process.env.APP_HOST ?? '127.0.0.1';
  const port = process.env.APP_PORT ?? '3000';
  if (!/^\+?\d+$/.test(port) || Number(port) < 1 || Number(port) > 65535) {
    throw Error('APP_PORT phải là cổng TCP từ 1 đến 65535.');
  }
  if (!host || /[\s/\\@?#]/.test(host)) throw Error('APP_HOST không hợp lệ.');
  if (process.argv.length !== 2) {
    throw Error('Usage: bun --env-file=.env scripts/read-api.js');
  }
  const urlHost = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
  return new URL(`http://${urlHost}:${Number(port)}/ready`);
}

try {
  const response = await fetch(apiUrl(), { signal: AbortSignal.timeout(5000), redirect: 'error' });
  const body = await response.json();
  if (response.status !== 200) {
    console.error(`HTTP ${response.status}`);
    process.exitCode = 1;
  } else if (body?.success !== true || body.code !== 'SUCCESS' || body.data?.status !== 'ready') {
    throw Error('Response không đúng định dạng readiness của VietGeo.');
  }
  console.log(JSON.stringify(body, null, 2));
} catch (error) {
  console.error(`Không đọc được API: ${error.message}`);
  process.exitCode = 1;
}
