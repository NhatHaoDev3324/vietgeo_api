#!/usr/bin/env bun

const usage = "Cách dùng: bun run bench [<url> [<case>...]] | --list";
const REQUEST_TIMEOUT_MS = 15_000;

const CASES = {
  "v1-tree-vn": "/api/v1",
  "v1-tree-en": "/api/v1?local=en",
  "v2-tree-vn": "/api/v2",
  "v2-tree-en": "/api/v2?local=en",
  "v1-provinces-vn": "/api/v1/p",
  "v1-provinces-en": "/api/v1/p?local=en",
  "v1-d-children": "/api/v1/d/01",
  "v1-d-slug-children": "/api/v1/d/ha-noi",
  "v1-w-children": "/api/v1/w/001",
  "v1-w-slug-children": "/api/v1/w/ba-dinh",
  "v2-w-children": "/api/v2/w/01",
  "v2-w-slug-children": "/api/v2/w/ha-noi",
  "v2-provinces-vn": "/api/v2/p",
  "v2-provinces-en": "/api/v2/p?local=en",
  "v1-d-path": "/api/v1/d/001/path",
  "v1-w-path": "/api/v1/w/00001/path",
  "v2-w-path": "/api/v2/w/00008/path",
  "not-found": "/api/v1/d/99",
  "validation": "/api/v1/p?local=fr",
  "head-v1-tree": { method: "HEAD", path: "/api/v1" },
  "head-v1-children": { method: "HEAD", path: "/api/v1/w/001" },
  "head-v2-tree": { method: "HEAD", path: "/api/v2" },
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

function integer(name, raw, min = 1) {
  const value = Number(raw);
  if (!/^\d+$/.test(raw) || !Number.isSafeInteger(value) || value < min) {
    throw Error(`${name} phải là số nguyên từ ${min} trở lên.`);
  }
  return value;
}

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx];
}

async function runCase(name, url, options, concurrency, duration, limit) {
  const latencies = [];
  let attempts = 0;
  let bytes = 0;
  let errors = 0;
  let rejected = 0;
  const started = performance.now();
  const end = started + duration;

  const worker = async () => {
    while (attempts < limit) {
      const start = performance.now();
      if (start >= end) break;
      attempts++;
      try {
        const res = await fetch(url, { ...options, signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS) });
        const body = await res.arrayBuffer();
        latencies.push(performance.now() - start);
        bytes += body.byteLength;
        if (res.status >= 500) errors++;
        if (res.status === 429) rejected++;
      } catch {
        errors++;
      }
    }
  };

  await Promise.all(Array.from({ length: Math.min(concurrency, limit) }, worker));
  const elapsed = (performance.now() - started) / 1000;
  latencies.sort((a, b) => a - b);
  return {
    name,
    concurrency,
    rps: latencies.length ? Math.round(latencies.length / elapsed) : 0,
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

async function warmup(url, options, duration) {
  const end = performance.now() + duration;
  for (let left; (left = end - performance.now()) > 0;) {
    try {
      const signal = AbortSignal.timeout(Math.min(Math.ceil(left), REQUEST_TIMEOUT_MS));
      const res = await fetch(url, { ...options, signal });
      await res.arrayBuffer();
    } catch (error) {
      if (performance.now() >= end) break;
      throw Error(`Không khởi động được benchmark: ${error.message}`);
    }
  }
}

async function main([base = "http://127.0.0.1:3000", ...names]) {
  if (['--help', '-h'].includes(base) && !names.length) {
    console.log(usage);
    return;
  }
  if (base === "--list" && !names.length) {
    console.log(Object.keys(CASES).join("\n"));
    return;
  }
  if (!names.length) names = Object.keys(CASES);
  for (const name of names) {
    if (!Object.hasOwn(CASES, name)) throw Error(`Không có case: ${name}. Dùng --list để xem danh sách.`);
  }

  const address = URL.parse(base);
  if (!address || !["http:", "https:"].includes(address.protocol) ||
      address.username || address.password || address.search || address.hash) {
    throw Error("URL phải dùng HTTP hoặc HTTPS, không kèm thông tin đăng nhập, query hay fragment.");
  }
  const prefix = address.href.replace(/\/+$/, "");
  const duration = integer("BENCH_DURATION_MS", process.env.BENCH_DURATION_MS ?? "30000");
  const warmupMs = integer("BENCH_WARMUP_MS", process.env.BENCH_WARMUP_MS ?? "1000", 0);
  const repeats = integer("BENCH_REPEATS", process.env.BENCH_REPEATS ?? "1");
  const limit = integer("BENCH_MIN_REQUESTS", process.env.BENCH_MIN_REQUESTS ?? "10000");
  const concurrencies = (process.env.BENCH_CONCURRENCY ?? "1,10,50").split(",")
    .map(value => integer("BENCH_CONCURRENCY", value.trim()));

  const results = [];
  for (const name of names) {
    const config = CASES[name];
    const request = typeof config === "string" ? { path: config } : config;
    const url = prefix + request.path;
    const options = {
      method: request.method ?? "GET",
      headers: request.body ? { "content-type": "application/json" } : undefined,
      body: request.body,
      redirect: "manual",
    };
    await warmup(url, options, warmupMs);
    for (const c of concurrencies) {
      for (let repeat = 0; repeat < repeats; repeat++) {
        const r = await runCase(name, url, options, c, duration, limit);
        if (!r.count) process.exitCode = 1;
        results.push(r);
        console.log(JSON.stringify({ ...r, repeat: repeat + 1 }));
      }
    }
  }

  console.log("\n=== TỔNG KẾT ===");
  console.log("case\tconc\trps\tp50\tp95\tp99\tbytes\terrs\trejected");
  for (const r of results) {
    console.log(`${r.name}\t${r.concurrency}\t${r.rps}\t${r.p50}\t${r.p95}\t${r.p99}\t${r.avgBytes}\t${r.errors}\t${r.rejected}`);
  }
}

try {
  await main(process.argv.slice(2));
} catch (error) {
  console.error(`${error.message}\n${usage}`);
  process.exitCode = 1;
}