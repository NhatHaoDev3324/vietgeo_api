#!/usr/bin/env python3
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path


VERSION = r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}"
BRANCH = re.compile(rf"release/v({VERSION})/release-plz-[^/]+")


def version_at(directory):
    version = tomllib.loads((directory / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(VERSION, version):
        raise SystemExit(f"Phiên bản phát hành phải có dạng X.Y.Z: {version}")
    return version


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def supersede_other_versions(repo, version, replacement):
    pages = json.loads(output(
        "gh", "api", "--paginate", "--slurp", "--method", "GET", f"repos/{repo}/pulls",
        "-f", "state=open", "-f", "base=main", "-F", "per_page=100",
    ))
    for page in pages:
        for pr in page:
            branch = BRANCH.fullmatch(pr["head"]["ref"])
            if (
                branch and branch[1] != version
                and (pr["head"]["repo"] or {}).get("full_name") == repo
                and pr["user"]["login"] == "github-actions[bot]"
                and any(label["name"] == "release" for label in pr["labels"])
            ):
                subprocess.run(
                    ["gh", "pr", "close", str(pr["number"]), "--repo", repo,
                     "--comment", f"Đã có Release PR thay thế: {replacement}"],
                    check=True,
                )


def prepare():
    repo = os.environ["GITHUB_REPOSITORY"]
    repo_url = f"{os.environ['GITHUB_SERVER_URL']}/{repo}"
    common = ("--forge", "github", "--repo-url", repo_url)
    with tempfile.TemporaryDirectory(prefix="vietgeo-release-") as temporary:
        preview = Path(temporary) / "preview"
        # release-plz nhận tiền tố tĩnh; chỉ bản sao này được sửa khi tính phiên bản.
        subprocess.run(
            ["git", "clone", "--quiet", "--local", "--branch", "main", ".", preview], check=True,
        )
        subprocess.run(["release-plz", "update", *common], cwd=preview, check=True)
        if not output("git", "-C", preview, "status", "--porcelain"):
            print("Không có thay đổi cần phát hành.")
            return

        version = version_at(preview)
        subprocess.run(
            [sys.executable, str(Path(__file__).with_name("sync-sdk-version.py")), "--version", version],
            check=True,
        )
        prefix = f"release/v{version}/release-plz-"
        config = Path("release-plz.toml").read_text(encoding="utf-8")
        config = re.sub(r"(?m)^pr_branch_prefix\s*=.*$", f'pr_branch_prefix = "{prefix}"', config)
        if tomllib.loads(config)["workspace"]["pr_branch_prefix"] != prefix:
            raise SystemExit("Không đặt được tiền tố nhánh Release PR.")
        generated = Path(temporary) / "release-plz.toml"
        generated.write_text(config, encoding="utf-8")
        prs = json.loads(
            output("release-plz", "release-pr", *common, "--config", generated, "--allow-dirty", "-o", "json")
        )["prs"]
        if prs:
            print(prs[0]["html_url"])
            supersede_other_versions(repo, version, prs[0]["html_url"])


if __name__ == "__main__":
    if sys.argv[1:] == ["prepare"]:
        prepare()
    elif len(sys.argv) == 3 and sys.argv[1] == "verify":
        version = version_at(Path.cwd())
        branch = BRANCH.fullmatch(sys.argv[2])
        if not branch or branch[1] != version:
            raise SystemExit(f"Nhánh của Release PR phải có dạng release/v{version}/release-plz-<mốc-thời-gian>.")
    else:
        raise SystemExit("Cách dùng: release-pr.py prepare | verify <nhánh>")
