const url = `http://127.0.0.1:3000${process.argv[2]}`;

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
