#!/usr/bin/env python3
"""Bardwidth v0.20.0 native canary v1 by Haytam Elbouhmidi, Mechanical Engineer."""

import argparse
import datetime
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

BASE = Path(__file__).resolve().parent
REVISION = "0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9"
MODEL_BASE = "https://huggingface.co/ggml-org/Qwen3.5-0.8B-GGUF/resolve/1c0b5292de5ccd62235595d1557c0d70d46c3d9d/"
ASSETS = [
    ("model_path", "Qwen3.5-0.8B-Q4_0.gguf", 563036064,
     "57d1997790d1744fba5b40a7317df71ea5e2acee28c47e78f0cce39c0703f8cf"),
    ("projector_path", "mmproj-Qwen3.5-0.8B-Q8_0.gguf", 115923616,
     "6c956be1be0cedf25f0c0452c0ec3d084608a5207ffca064f28ced88ace4d84d"),
]


def digest(path):
    value = hashlib.sha256()
    with Path(path).open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            value.update(block)
    return value.hexdigest()


def write_new(path, value):
    with Path(path).open("x", encoding="utf-8") as target:
        json.dump(value, target, indent=2, allow_nan=False)
        target.write("\n")


def text_command(arguments, directory=None):
    return subprocess.check_output(arguments, cwd=directory, text=True, timeout=30).strip()


def run_logged(arguments, path, timeout, directory=None):
    started = time.monotonic()
    with Path(path).open("xb") as log:
        result = subprocess.run(arguments, cwd=directory, stdout=log, stderr=subprocess.STDOUT,
                                timeout=timeout, check=False)
    return {"arguments": arguments, "exit_code": result.returncode,
            "elapsed_ms": (time.monotonic() - started) * 1000,
            "log": Path(path).name, "log_sha256": digest(path)}


def download_asset(directory, name, expected_bytes, expected_hash):
    destination = directory / name
    value = hashlib.sha256()
    count = 0
    url = MODEL_BASE + name
    request = urllib.request.Request(url, headers={"User-Agent": "Bardwidth-0.20.0-research"})
    with urllib.request.urlopen(request, timeout=180) as response, destination.open("xb") as target:
        if response.status != 200 or not response.geturl().startswith("https://"):
            raise ValueError("Model download did not return HTTPS success")
        for block in iter(lambda: response.read(1024 * 1024), b""):
            count += len(block)
            if count > expected_bytes:
                raise ValueError("Model exceeded its frozen byte count")
            value.update(block)
            target.write(block)
    if count != expected_bytes or value.hexdigest() != expected_hash:
        raise ValueError("Model does not match its frozen size and checksum")
    return {"file": name, "source_url": url, "bytes": count, "sha256": expected_hash}


def run(args):
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        raise ValueError("This experiment is limited to native Linux x86_64 CI")
    if args.output.exists() or not args.output.is_absolute():
        raise ValueError("Use a new absolute report directory")
    args.output.mkdir(parents=True)
    protocol = json.loads((BASE / "protocol.json").read_text())
    for entry in protocol["inputs"]:
        path = BASE / entry["file"]
        if path.stat().st_size != entry["bytes"] or digest(path) != entry["sha256"]:
            raise ValueError("The unchanged local v4 source inputs no longer match")
    runtime = BASE / "runtime/llama.cpp"
    if text_command(["git", "rev-parse", "HEAD"], runtime) != REVISION:
        raise ValueError("Native runtime revision changed")
    if text_command(["git", "status", "--porcelain", "--untracked-files=all"], runtime):
        raise ValueError("Native runtime source has unreviewed changes")
    if args.work.exists() or not args.work.is_absolute():
        raise ValueError("Use a new absolute temporary build directory")
    args.work.mkdir(parents=True)
    models = args.work / "models"
    models.mkdir()
    for name in ("screen_probe.cpp", "CMakeLists.txt", "candidate-original.json", "capture-inputs.json",
                 "prompt.txt", "protocol.json", "audit.py", "run.py"):
        shutil.copyfile(BASE / name, args.output / name)
    cpu_lines = Path("/proc/cpuinfo").read_text().splitlines()
    cpu = {key: sorted({line.split(":", 1)[1].strip() for line in cpu_lines
                       if line.startswith(key + "\t")}) for key in ("model name", "flags")}
    provenance = {
        "version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "started_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "scope": protocol["timing_scope"], "runtime_revision": REVISION,
        "platform": platform.platform(), "cpu": cpu,
        "affinity_cpus": sorted(os.sched_getaffinity(0)),
        "compiler": text_command(["c++", "--version"]),
        "cmake": text_command(["cmake", "--version"]),
        "workflow_run": os.environ.get("GITHUB_RUN_ID"), "source_commit": os.environ.get("GITHUB_SHA"),
        "sources": [{"file": name, "sha256": digest(args.output / name)} for name in
                    ("screen_probe.cpp", "CMakeLists.txt", "candidate-original.json", "capture-inputs.json",
                     "prompt.txt", "protocol.json", "audit.py", "run.py")],
    }
    write_new(args.output / "before.json", provenance)
    config = json.loads((BASE / "candidate-original.json").read_text())
    assets = []
    for field, name, count, checksum in ASSETS:
        assets.append(download_asset(models, name, count, checksum))
        config[field] = str(models / name)
    write_new(args.output / "models.json", assets)
    write_new(args.output / "candidate-relocated.json", config)
    build = args.work / "build"
    configure = run_logged(["cmake", "-S", str(BASE), "-B", str(build),
                            "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"], args.output / "configure.log", 120)
    write_new(args.output / "configure.json", configure)
    if configure["exit_code"]:
        raise RuntimeError("Native configure failed, preserved its log")
    compiled = run_logged(["cmake", "--build", str(build), "--target", "bardwidth-vlm-pilot", "-j2"],
                          args.output / "build.log", 1200)
    write_new(args.output / "build.json", compiled)
    if compiled["exit_code"]:
        raise RuntimeError("Native compile failed, preserved its log")
    for name in ("CMakeCache.txt", "compile_commands.json"):
        shutil.copyfile(build / name, args.output / name)
    executable = build / "bardwidth-vlm-pilot"
    command = [str(executable), str(args.output / "candidate-relocated.json"),
               str(args.output / "capture-inputs.json"), str(args.output / "prompt.txt"),
               str(args.output / "result.jsonl"), "canary"]
    write_new(args.output / "execution-freeze.json", {
        **provenance, "assets": assets, "executable_sha256": digest(executable),
        "executable_bytes": executable.stat().st_size, "command": command,
        "relocated_config_sha256": digest(args.output / "candidate-relocated.json"),
        "cmake_cache_sha256": digest(args.output / "CMakeCache.txt"),
        "compile_commands_sha256": digest(args.output / "compile_commands.json"),
        "observations_authorized": 4, "gameplay_predictions_authorized": 0,
    })
    execution = run_logged(command, args.output / "execution.log", 300)
    if (args.output / "result.jsonl").is_file():
        execution["raw_sha256"] = digest(args.output / "result.jsonl")
    write_new(args.output / "execution.json", execution)
    if execution["exit_code"]:
        raise RuntimeError("Synthetic native process failed, preserved every output")
    audited = run_logged([sys.executable, str(BASE / "audit.py"), str(args.output)],
                         args.output / "audit.log", 60)
    write_new(args.output / "audit-process.json", audited)
    if audited["exit_code"]:
        raise RuntimeError("Independent synthetic audit failed")
    result = json.loads((args.output / "audit.json").read_text())
    print(json.dumps({"audit_passed": result["audit_passed"],
                      "advancement_1600_ms": result["advancement_1600_ms"],
                      "non_warmup_cached_ms": result["non_warmup_cached_ms"],
                      "gameplay_accuracy": None}))
    return 0 if result["advancement_1600_ms"] else 2


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    options = parser.parse_args()
    try:
        sys.exit(run(options))
    except Exception as error:
        if options.output.is_dir() and not (options.output / "failure.json").exists():
            write_new(options.output / "failure.json", {"version": "0.20.0", "error": str(error),
                      "scope": "Failure is retained. No repeat or alternative configuration was run."})
        raise
