"""Compare installed converters in separate, sequential Python processes."""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import os
import platform
import random
import re
import statistics
import subprocess
import sys
import time
from collections import Counter
from datetime import UTC, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent
CORPUS = ROOT / "corpus"
ENGINES = ("x2md", "markitdown")
FORMATS = {
    "csv": "Csv",
    "docx": "Docx",
    "epub": "Epub",
    "html": "Html",
    "pdf": "Pdf",
    "pptx": "Pptx",
    "txt": "Txt",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def worker(args: argparse.Namespace) -> None:
    import_start = time.perf_counter_ns()
    if args.engine == "x2md":
        from x2md import FileFormat, Ocr, OcrMode, convert

        format_ = getattr(FileFormat, FORMATS[args.format])
        ocr = Ocr(OcrMode.Off)

        def convert_file() -> str:
            return convert(args.input, format_, ocr).markdown

    else:
        from markitdown import MarkItDown

        converter = MarkItDown(enable_plugins=False)

        def convert_file() -> str:
            return converter.convert(str(args.input)).text_content

    initialized = time.perf_counter_ns()
    first = convert_file()
    first_done = time.perf_counter_ns()
    first_hash = sha256(first.encode("utf-8"))
    args.markdown.write_text(first, encoding="utf-8", newline="\n")
    for _ in range(args.warmups):
        if sha256(convert_file().encode("utf-8")) != first_hash:
            raise RuntimeError("Output changed during warmup")
    durations = []
    for _ in range(args.iterations):
        start = time.perf_counter_ns()
        output = convert_file()
        durations.append(time.perf_counter_ns() - start)
        if sha256(output.encode("utf-8")) != first_hash:
            raise RuntimeError("Output changed during measurement")
    peak_rss = None
    if sys.platform in {"linux", "darwin"}:
        import resource

        peak_rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        if sys.platform == "linux":
            peak_rss *= 1024
    print(
        json.dumps(
            {
                "import_init_ns": initialized - import_start,
                "first_conversion_ns": first_done - initialized,
                # perf_counter uses the same monotonic clock across processes in Python 3.13.
                "first_done_ns": first_done,
                "warm_ns": durations,
                "peak_worker_rss_bytes": peak_rss,
                "output_sha256": first_hash,
                "output_bytes": len(first.encode("utf-8")),
            }
        )
    )


def quality(case: dict, output: str) -> dict:
    from markdown_it import MarkdownIt

    tokens = MarkdownIt("commonmark").enable("table").parse(output)
    headings, rows, links = [], [], []
    row = None
    previous = None
    for token in tokens:
        if token.type == "tr_open":
            row = []
        elif token.type == "tr_close":
            rows.append(row)
            row = None
        if token.type == "inline":
            text = "".join(
                child.content for child in token.children if child.type in {"text", "code_inline"}
            )
            if previous is not None and previous.type == "heading_open":
                headings.append(text)
            if row is not None:
                row.append(text)
            for i, child in enumerate(token.children):
                if child.type == "link_open":
                    label = []
                    for part in token.children[i + 1 :]:
                        if part.type == "link_close":
                            break
                        if part.type in {"text", "code_inline"}:
                            label.append(part.content)
                    links.append({"text": "".join(label), "url": child.attrGet("href")})
        previous = token
    structure = {}
    for name, value in case["structure_checks"].items():
        if name == "heading":
            structure[name] = value in headings
        elif name == "table":
            structure[name] = value in rows
        elif name == "link":
            structure[name] = value in links
        else:
            raise ValueError(f"Unknown structure check: {name}")
    reference = (CORPUS / case["reference"]).read_text(encoding="utf-8")
    expected = Counter(re.findall(r"\w+", reference.casefold()))
    actual = Counter(re.findall(r"\w+", output.casefold()))
    markers = [f"RECORD{i:05d}" for i in range(1, case["sections"] + 1)]
    found = re.findall(r"\bRECORD\d{5}\b", output)
    distinct = list(dict.fromkeys(found))
    positions = [markers.index(marker) for marker in distinct if marker in markers]
    return {
        "token_recall": sum((expected & actual).values()) / sum(expected.values()),
        "markers_found": len(set(markers) & set(found)),
        "markers_expected": len(markers),
        "markers_in_order": positions == sorted(positions),
        "duplicate_markers": len(found) - len(set(found)),
        "structure": structure,
    }


def command_output(*command: str) -> str | None:
    try:
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
    except FileNotFoundError:
        return None
    return result.stdout.strip() if result.returncode == 0 else None


def system_state() -> dict:
    state = {}
    if hasattr(os, "getloadavg"):
        state["load_average"] = list(os.getloadavg())
    if sys.platform == "linux":
        info = {}
        for line in Path("/proc/meminfo").read_text().splitlines():
            key, value = line.split(":", 1)
            if key in {"MemTotal", "MemAvailable", "SwapTotal", "SwapFree"}:
                info[key] = int(value.split()[0]) * 1024
        state["memory_bytes"] = info
    return state


def environment(args: argparse.Namespace) -> dict:
    cpu = platform.processor()
    if sys.platform == "linux":
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
    affinity = sorted(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None
    files = [
        "run.py",
        "generate_corpus.py",
        "chart.html",
        "pyproject.toml",
        ".python-version",
        "uv.lock",
        "corpus/manifest.json",
    ]
    return {
        "created_at": datetime.now(UTC).isoformat(),
        "python": sys.version,
        "platform": platform.platform(),
        "machine": platform.machine(),
        "cpu": cpu,
        "logical_cpus": os.cpu_count(),
        "cpu_affinity": affinity,
        "system_before": system_state(),
        "thread_environment": {
            key: os.environ[key]
            for key in (
                "OMP_NUM_THREADS",
                "OPENBLAS_NUM_THREADS",
                "MKL_NUM_THREADS",
                "RAYON_NUM_THREADS",
            )
            if key in os.environ
        },
        "git_commit": command_output("git", "rev-parse", "HEAD"),
        "git_status": command_output("git", "status", "--short"),
        "uv": command_output("uv", "--version"),
        "versions": dict(
            sorted(
                (dist.metadata["Name"], dist.version) for dist in importlib.metadata.distributions()
            )
        ),
        "source_sha256": {name: sha256((ROOT / name).read_bytes()) for name in files},
        "reference_sha256": {
            path.name: sha256(path.read_bytes()) for path in sorted(CORPUS.glob("*.txt"))
        },
        "settings": {
            "samples": args.samples,
            "iterations": args.iterations,
            "warmups": args.warmups,
            "seed": args.seed,
            "timeout_seconds": args.timeout,
            "formats": args.formats,
            "sizes": args.sizes,
            "pythonhashseed": "0",
            "ocr": "off",
            "plugins": False,
            "input": "file path",
            "workers": "sequential, fresh process per engine/case/sample",
        },
    }


def median(samples: list[dict], field: str, divisor: float = 1) -> float | None:
    values = [sample[field] / divisor for sample in samples if sample.get(field) is not None]
    return statistics.median(values) if values else None


def summarize(samples: list[dict]) -> dict:
    successful = [sample for sample in samples if sample["status"] == "success"]
    if not successful:
        return {"status": "error", "samples": len(samples)}
    # Give every fresh worker equal weight, rather than treating its iterations as independent.
    worker_medians = [statistics.median(s["warm_ns"]) / 1e6 for s in successful]
    all_times = [ns / 1e6 for s in successful for ns in s["warm_ns"]]
    return {
        "status": "success" if len(successful) == len(samples) else "partial",
        "samples": len(samples),
        "successful_samples": len(successful),
        "warm_median_ms": statistics.median(worker_medians),
        "warm_worker_medians_ms": worker_medians,
        "warm_min_ms": min(all_times),
        "warm_max_ms": max(all_times),
        "startup_to_first_median_ms": median(successful, "startup_to_first_ns", 1e6),
        "first_conversion_median_ms": median(successful, "first_conversion_ns", 1e6),
        "peak_worker_rss_median_mib": median(successful, "peak_worker_rss_bytes", 1024**2),
        "output_stable_across_samples": len({s["output_sha256"] for s in successful}) == 1,
        "quality": successful[0]["quality"],
        "output": successful[0]["output"],
    }


def number(value: float | None) -> str:
    return f"{value:.3f}" if value is not None else "n/a"


def report(results: dict) -> str:
    env = results["environment"]
    lines = [
        "# x2md / MarkItDown benchmark",
        "",
        f"Recorded: {env['created_at']}. Python {env['python'].split()[0]}; {env['platform']}.",
        f"CPU: {env['cpu']}; {env['logical_cpus']} logical CPUs.",
        f"Packages: x2md {env['versions']['x2md']}; MarkItDown {env['versions']['markitdown']}.",
        "",
        "See [the methodology](../../README.md), [interactive chart](report.html) "
        "and [raw measurements](results.json).",
        "Times are medians in milliseconds. Ratio = MarkItDown / x2md warm time; "
        "values above 1 mean x2md completed sooner. RSS includes interpreter, imports, "
        "initialization and all conversions in one worker.",
        "",
        "| Case | Input bytes | x2md warm ms | MarkItDown warm ms | Ratio | "
        "x2md first result ms | MarkItDown first result ms | x2md RSS MiB | MarkItDown RSS MiB |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for row in results["cases"]:
        x, m = (row["engines"][engine] for engine in ENGINES)
        ratio = (
            m["warm_median_ms"] / x["warm_median_ms"]
            if all(engine["status"] == "success" for engine in (x, m))
            else None
        )
        lines.append(
            f"| {row['id']} | {row['bytes']} | {number(x.get('warm_median_ms'))} | "
            f"{number(m.get('warm_median_ms'))} | {number(ratio)} | "
            f"{number(x.get('startup_to_first_median_ms'))} | "
            f"{number(m.get('startup_to_first_median_ms'))} | "
            f"{number(x.get('peak_worker_rss_median_mib'))} | "
            f"{number(m.get('peak_worker_rss_median_mib'))} |"
        )
    lines.extend(
        [
            "",
            "## Content checks",
            "",
            "Token recall measures retention of source word occurrences after case folding. "
            "It does not measure semantic accuracy, layout fidelity or unwanted extra text. "
            "Structure checks look for specific Markdown constructs. Inspect the saved outputs.",
            "",
            "| Case | Engine | Token recall | Markers | Ordered | Structure probes | Output |",
            "| --- | --- | ---: | ---: | --- | --- | --- |",
        ]
    )
    for row in results["cases"]:
        for engine, summary in row["engines"].items():
            if summary["status"] != "success":
                lines.append(f"| {row['id']} | {engine} | error | | | | see results.json |")
                continue
            q = summary["quality"]
            checks = (
                ", ".join(
                    f"{key}: {'pass' if value else 'FAIL'}" for key, value in q["structure"].items()
                )
                or "n/a"
            )
            lines.append(
                f"| {row['id']} | {engine} | {q['token_recall']:.2%} | "
                f"{q['markers_found']}/{q['markers_expected']} | {q['markers_in_order']} | "
                f"{checks} | [Markdown]({summary['output']}) |"
            )
    return "\n".join(lines) + "\n"


def run(args: argparse.Namespace) -> int:
    manifest = json.loads((CORPUS / "manifest.json").read_text(encoding="utf-8"))
    cases = [
        case
        for case in manifest["cases"]
        if case["format"] in args.formats and case["id"].split("-")[1] in args.sizes
    ]
    for case in cases:
        data = (CORPUS / case["file"]).read_bytes()
        if sha256(data) != case["sha256"] or len(data) != case["bytes"]:
            raise ValueError(f"Corpus checksum mismatch: {case['file']}")
    args.output.mkdir(parents=True, exist_ok=False)
    (args.output / "outputs").mkdir()
    results = {"schema": 1, "environment": environment(args), "cases": [], "samples": []}
    tasks = [
        (case, engine, sample)
        for sample in range(args.samples)
        for case in cases
        for engine in ENGINES
    ]
    random.Random(args.seed).shuffle(tasks)
    for index, (case, engine, sample) in enumerate(tasks, 1):
        key = f"{case['id']}-{engine}-{sample}"
        output = args.output / "outputs" / f"{key}.md"
        command = [
            sys.executable,
            "-s",
            "-P",
            str(Path(__file__).resolve()),
            "--worker",
            "--engine",
            engine,
            "--input",
            str(CORPUS / case["file"]),
            "--format",
            case["format"],
            "--markdown",
            str(output),
            "--warmups",
            str(args.warmups),
            "--iterations",
            str(args.iterations),
        ]
        started = time.perf_counter_ns()
        try:
            process = subprocess.run(
                command,
                capture_output=True,
                text=True,
                check=False,
                timeout=args.timeout,
                # -I would ignore PYTHONHASHSEED. Keep safe paths and no user site,
                # while honoring the fixed hash seed in the child interpreter.
                env={
                    **{
                        key: value
                        for key, value in os.environ.items()
                        if key not in {"PYTHONPATH", "PYTHONHOME"}
                    },
                    "PYTHONHASHSEED": "0",
                },
                cwd=ROOT,
            )
            if process.returncode:
                raise RuntimeError(f"worker exit {process.returncode}\n{process.stderr}")
            measurement = json.loads(process.stdout)
            measurement["startup_to_first_ns"] = measurement.pop("first_done_ns") - started
            measurement["quality"] = quality(case, output.read_text(encoding="utf-8"))
            measurement["output"] = output.relative_to(args.output).as_posix()
            measurement["status"] = "success"
            if process.stderr:
                measurement["stderr"] = process.stderr
        except (subprocess.TimeoutExpired, RuntimeError, json.JSONDecodeError) as error:
            measurement = {"status": "error", "error": str(error)}
        measurement.update({"case": case["id"], "engine": engine, "sample": sample})
        results["samples"].append(measurement)
        (args.output / "results.json").write_text(
            json.dumps(results, indent=2) + "\n", encoding="utf-8", newline="\n"
        )
        print(f"[{index}/{len(tasks)}] {key}: {measurement['status']}", flush=True)
    for case in cases:
        row = dict(case)
        row["engines"] = {
            engine: summarize(
                [
                    sample
                    for sample in results["samples"]
                    if sample["case"] == case["id"] and sample["engine"] == engine
                ]
            )
            for engine in ENGINES
        }
        results["cases"].append(row)
    results["environment"]["system_after"] = system_state()
    results["environment"]["completed_at"] = datetime.now(UTC).isoformat()
    (args.output / "results.json").write_text(
        json.dumps(results, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    (args.output / "report.md").write_text(report(results), encoding="utf-8", newline="\n")
    chart_data = json.dumps({"environment": results["environment"], "cases": results["cases"]})
    chart = (
        (ROOT / "chart.html")
        .read_text(encoding="utf-8")
        .replace("__RESULTS_JSON__", chart_data.replace("</", "<\\/"))
    )
    (args.output / "report.html").write_text(chart, encoding="utf-8", newline="\n")
    print(f"Report: {args.output / 'report.md'}")
    return int(
        any(s["status"] != "success" for s in results["samples"])
        or any(
            not engine.get("output_stable_across_samples", False)
            for row in results["cases"]
            for engine in row["engines"].values()
        )
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output", type=Path, default=ROOT / "runs" / datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ")
    )
    parser.add_argument("--samples", type=int, default=3)
    parser.add_argument("--iterations", type=int, default=5)
    parser.add_argument("--warmups", type=int, default=1)
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("--seed", type=int, default=20261215)
    parser.add_argument("--formats", nargs="+", choices=FORMATS, default=list(FORMATS))
    parser.add_argument(
        "--sizes",
        nargs="+",
        choices=["small", "medium", "large"],
        default=["small", "medium", "large"],
    )
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--engine", choices=ENGINES, help=argparse.SUPPRESS)
    parser.add_argument("--input", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--format", choices=FORMATS, help=argparse.SUPPRESS)
    parser.add_argument("--markdown", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.samples < 1 or args.iterations < 1 or args.warmups < 0 or args.timeout <= 0:
        parser.error(
            "samples, iterations and timeout must be positive; warmups must be nonnegative"
        )
    args.output = args.output.resolve()
    if args.worker:
        worker(args)
        return 0
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())
