#!/usr/bin/env bun
// Benchmark HTTP cho VietGeo API. Chạy: bun run scripts/bench.js -- <base_url> [case...]
// Đo p50/p95/p99, RPS, payload bytes. Warmup trước, concurrency 1/10/50.
// Không thêm dependency npm/bun.

const BASE = process.argv[2] ?? "http://127.0.0.1:3100";
const DURATION_MS = Number(process.env.BENCH_DURATION_MS ?? 30000);
const WARMUP_MS = Number(process.env.BENCH_WARMUP_MS ?? 1000);
const REPEATS = Number(process.env.BENCH_REPEATS ?? 1);
const MIN_REQUESTS = Number(process.env.BENCH_MIN_REQUESTS ?? 10000);
const CONCurrencies = (process.env.BENCH_CONCURRENCY ?? "1,10,50").split(",").map(Number);

const CASES = {
  "v1-tree-vn": "/api/v1/",
  "v1-tree-en": "/api/v1/?local=en",
  "v2-tree-vn": "/api/v2/",
  "v2-tree-en": "/api/v2/?local=en",
  "v1-p": "/api/v1/p/",
  "v1-d": "/api/v1/d/",
  "v1-d-parent": "/api/v1/d/?parent_code=01",
  "v1-w": "/api/v1/w/",
  "v1-w-parent": "/api/v1/w/?parent_code=01",
  "v1-w-type": "/api/v1/w/?type=ward",
  "v1-w-sort-name": "/api/v1/w/?sort=name",
  "v1-w-en": "/api/v1/w/?local=en",
  "v1-w-slug": "/api/v1/w/?slug=phuc-xa",
  "v2-p": "/api/v2/p/",
  "v2-w": "/api/v2/w/",
  "v2-w-parent": "/api/v2/w/?parent_code=01",
  "v2-w-type": "/api/v2/w/?type=ward",
  "v2-w-sort-name": "/api/v2/w/?sort=name",
  "v2-w-en": "/api/v2/w/?local=en",
  "v2-w-slug": "/api/v2/w/?slug=tan-thanh",
  "v1-p-detail": "/api/v1/p/01",
  "v1-d-detail": "/api/v1/d/001",
  "v1-w-detail": "/api/v1/w/00001",
  "v2-w-detail": "/api/v2/w/00008",
  "v1-w-slug-detail": "/api/v1/w/phuc-xa",
  "v2-w-slug-detail": "/api/v2/w/tan-thanh",
  "v1-d-path": "/api/v1/d/001/path",
  "v1-w-path": "/api/v1/w/00001/path",
  "v2-w-path": "/api/v2/w/00008/path",
  "not-found": "/api/v1/w/99999",
  "validation": "/api/v1/p/?slug=AB",
  "head-v1-tree": { method: "HEAD", path: "/api/v1/" },
  "head-v1-wards": { method: "HEAD", path: "/api/v1/w/" },
  "head-v2-tree": { method: "HEAD", path: "/api/v2/" },
  "cv-old-to-new": {
    method: "POST",
    path: "/api/cv/old-to-new",
    body: JSON.stringify({ province_code: "01", ward_code: "00016" }),
  },
  "cv-new-to-old": {
    method: "POST",
    path: "/api/cv/new-to-old?local=en",
    body: JSON.stringify({ province_code: "01", ward_code: "00004" }),
  },
};

const only = process.argv.slice(3);
const names = only.length ? only : Object.keys(CASES);

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx];
}

async function runCase(name, config, concurrency) {
  const request = typeof config === "string" ? { path: config } : config;
  const url = BASE + request.path;
  const method = request.method ?? "GET";
  const latencies = [];
  let bytes = 0;
  let errors = 0;
  let rejected = 0;
  const end = Date.now() + DURATION_MS;
  const started = performance.now();

  const worker = async () => {
    const controller = new AbortController();
    while (Date.now() < end && latencies.length + errors < MIN_REQUESTS) {
      const start = performance.now();
      try {
        const res = await fetch(url, {
          method,
          headers: request.body ? { "content-type": "application/json" } : undefined,
          body: request.body,
          signal: controller.signal,
        });
        const body = await res.arrayBuffer();
        const ms = performance.now() - start;
        latencies.push(ms);
        bytes += Number(res.headers.get("content-length") ?? body.byteLength);
        if (res.status >= 500) errors++;
        if (res.status === 429) rejected++;
      } catch {
        errors++;
      }
    }
  };

  await Promise.all(Array.from({ length: concurrency }, worker));
  latencies.sort((a, b) => a - b);
  const elapsed = (performance.now() - started) / 1000;
  return {
    name,
    concurrency,
    rps: Math.round(latencies.length / elapsed),
    p50: +percentile(latencies, 50).toFixed(2),
    p95: +percentile(latencies, 95).toFixed(2),
    p99: +percentile(latencies, 99).toFixed(2),
    avgBytes: latencies.length ? Math.round(bytes / latencies.length) : 0,
    errors,
    rejected,
    count: latencies.length,
    elapsedSeconds: +elapsed.toFixed(2),
  };
}

async function warmup(config) {
  const request = typeof config === "string" ? { path: config } : config;
  const end = Date.now() + WARMUP_MS;
  while (Date.now() < end) {
    try {
      const res = await fetch(BASE + request.path, {
        method: request.method ?? "GET",
        headers: request.body ? { "content-type": "application/json" } : undefined,
        body: request.body,
      });
      await res.arrayBuffer();
    } catch { /* ignore */ }
  }
}

const results = [];
for (const name of names) {
  const config = CASES[name];
  if (!config) { console.error(`Unknown case: ${name}`); continue; }
  await warmup(config);
  for (const c of CONCurrencies) {
    for (let repeat = 0; repeat < REPEATS; repeat++) {
      const r = await runCase(name, config, c);
      results.push(r);
      console.log(JSON.stringify({ ...r, repeat: repeat + 1 }));
    }
  }
}

// Summary table
console.log("\n=== SUMMARY ===");
console.log("case\tconc\trps\tp50\tp95\tp99\tbytes\terrs\trejected");
for (const r of results) {
  console.log(`${r.name}\t${r.concurrency}\t${r.rps}\t${r.p50}\t${r.p95}\t${r.p99}\t${r.avgBytes}\t${r.errors}\t${r.rejected}`);
}