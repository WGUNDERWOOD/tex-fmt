"""Check that tex-fmt does not change the PDFs of papers from arXiv.

By default, test the current source code, saving results to tmp/arxiv.csv.
With --release, test the latest tagged release, saving to extra/arxiv.csv and
summarising the results in extra/arxiv.md.
Papers with an up-to-date result are skipped, so runs can be resumed.
With --get-papers, add random papers to the list without testing them.
"""

import argparse
import csv
import difflib
import fcntl
import functools
import gzip
import hashlib
import io
import itertools
import json
import os
import random
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import traceback
import xml.etree.ElementTree
import zlib
from concurrent.futures import ThreadPoolExecutor, as_completed
from datetime import datetime, timedelta, timezone
from http.client import HTTPException
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parent.parent
TMP = ROOT / "tmp"
ARXIV_IDS = ROOT / "extra" / "arxiv_ids.txt"

# Files which determine the behaviour of tex-fmt
TEX_FMT_PATHS = ["src", "Cargo.toml", "Cargo.lock"]

# Optional tex-fmt features to test, leaving out the rarely used
# --indent-sections
FLAGS = ["--format-tables", "--format-math"]

# Types of file to format. A .bib file only affects the PDF if the paper does
# not provide a .bbl file.
SUFFIXES = [".tex", ".bib", ".sty", ".cls"]

# Only get papers since arXiv began using IDs such as 0704.0001
FIRST_DATE = datetime(2007, 4, 1, tzinfo=timezone.utc)

# Stop building a PDF, or any other step, after this many seconds
TIMEOUT = 300

# Stop building a PDF after this many pages, as LaTeX can loop forever
MAX_PAGES = 1000

# Do not download papers with more than this many megabytes of source
MAX_MEGABYTES = 5

# Number of papers to check at the same time
THREADS = 8

# LaTeX compilers and their latexmk flags
COMPILERS = {
    "pdflatex": "-pdf",
    "latex": "-pdfps",
    "xelatex": "-pdfxe",
    "lualatex": "-pdflua",
}

# Columns of the results file
COLUMNS = [
    "arxiv_id",
    "input_hash",
    "output_hash",
    "tex_fmt",
    "tex_fmt_hash",
    "flags",
    "latexmk",
    "engine",
    "texlive",
    "result",
]

# Errors for papers which can never be checked, whatever the versions used
UNUSABLE = [
    "ErrDownloadTooLarge",
    "ErrNoSource",
    "ErrExtract",
    "ErrNoMainFile",
]

GREEN = "\033[32m"
PURPLE = "\033[35m"
RED = "\033[31m"

# All results and their colours, in order of increasing severity. Purple errors
# are caused by the paper or the network, and red ones may be tex-fmt bugs.
RESULTS = {
    "OkIdentical": GREEN,
    "OkVisual": GREEN,
    "ErrDownload": PURPLE,
    "ErrDownloadTooLarge": PURPLE,
    "ErrNoSource": PURPLE,
    "ErrExtract": PURPLE,
    "ErrNoMainFile": PURPLE,
    "ErrBuildTimeout": PURPLE,
    "ErrBuildTooLong": PURPLE,
    "ErrBuildFailure": PURPLE,
    "ErrUnreadablePDF": RED,
    "ErrTexFmt": RED,
    "ErrOutputBuildTimeout": RED,
    "ErrOutputBuildTooLong": RED,
    "ErrOutputBuildFailure": RED,
    "ErrDifferent": RED,
}

# Descriptions of the results for the summary page
DESCRIPTIONS = {
    "OkIdentical": "PDF identical",
    "OkVisual": "PDF looks the same",
    "ErrDownload": "Download failed",
    "ErrDownloadTooLarge": f"Source larger than {MAX_MEGABYTES} MB",
    "ErrNoSource": "No LaTeX source available",
    "ErrExtract": "Source could not be extracted",
    "ErrNoMainFile": "No main LaTeX file found",
    "ErrBuildTimeout": "Original paper took too long to compile",
    "ErrBuildTooLong": "Original paper had too many pages",
    "ErrBuildFailure": "Original paper did not compile",
    "ErrUnreadablePDF": "PDF could not be read",
    "ErrTexFmt": "tex-fmt reported an error",
    "ErrOutputBuildTimeout": "Formatted paper took too long to compile",
    "ErrOutputBuildTooLong": "Formatted paper had too many pages",
    "ErrOutputBuildFailure": "Formatted paper did not compile",
    "ErrDifferent": "PDF differs",
}

# Only one thread at a time can download
DOWNLOAD_LOCK = threading.Lock()

# Protects the terminal, the results file and the two collections below
LOCK = threading.Lock()
STATUSES = {}
PROCESSES = set()

# Number of papers in this run, and of terminal lines to redraw
PROGRESS = {"checked": 0, "total": 0, "lines": 0}

# With --retry, build from scratch, one at a time, and show all output
VERBOSE = threading.Event()


class PaperError(Exception):
    """A result such as ErrDifferent, with details to print below it."""

    def __init__(self, result, details):
        super().__init__(result)
        self.result = result
        self.details = details


# Helpers


def log(text):
    """Print the output of a step when using --retry."""
    if VERBOSE.is_set() and text.strip():
        print(text.rstrip(), flush=True)


def short_hash(data):
    """Return the first 12 hex characters of the SHA-256 hash."""
    return hashlib.sha256(data).hexdigest()[:12]


def copy_directory(old, new):
    """Copy a directory, renaming at the end so it is never incomplete."""
    partial = new.with_name(new.name + ".partial")
    if partial.exists():
        shutil.rmtree(partial)
    shutil.copytree(old, partial, symlinks=True)
    partial.rename(new)


def command_output(*command):
    """Run a command in the repository and return its output."""
    result = subprocess.run(
        command, cwd=ROOT, stdout=subprocess.PIPE, check=True, text=True
    )
    return result.stdout.strip()


# Versions


def latest_tag():
    """Get the tag of the latest release."""
    tags = command_output("git", "tag", "--sort=-version:refname").split()
    tags = [tag for tag in tags if re.fullmatch(r"v\d+\.\d+\.\d+", tag)]
    if not tags:
        raise SystemExit("No release tags found")
    return tags[0]


def source_version():
    """Describe the current source code of tex-fmt."""
    tag = latest_tag()
    diff = ["git", "diff", "--quiet", tag, "HEAD", "--", *TEX_FMT_PATHS]
    if subprocess.run(diff, cwd=ROOT).returncode == 0:
        version = tag
    else:
        # Describe the last commit to change tex-fmt
        log = ["git", "log", "-1", "--format=%H", "--", *TEX_FMT_PATHS]
        commit = command_output(*log)
        version = command_output("git", "describe", "--tags", commit)
    status = ["git", "status", "--porcelain", "--", *TEX_FMT_PATHS]
    return version + ("-dirty" if command_output(*status) else "")


def cargo_build(directory, *options):
    """Build tex-fmt in a directory, returning the path to the binary."""
    target = directory / "target"
    command = ["cargo", "build", "-qr", "--target-dir", target, *options]
    if subprocess.run(command, cwd=directory).returncode != 0:
        raise SystemExit("Failed to build tex-fmt")
    return target / "release" / "tex-fmt"


def build_tex_fmt(release):
    """Build tex-fmt, returning its version and the path to the binary."""
    if not release:
        return source_version(), cargo_build(ROOT)
    version = latest_tag()
    binary = TMP / "release" / ("tex-fmt-" + version)
    if binary.exists():
        return version, binary

    # Build in a temporary directory and only keep the binary
    archive = subprocess.run(
        ["git", "archive", "--format=tar", version],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        check=True,
    ).stdout
    with tempfile.TemporaryDirectory() as extracted:
        with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
            tar.extractall(extracted, filter="data")
        binary.parent.mkdir(exist_ok=True)
        partial = binary.with_name(binary.name + ".partial")
        shutil.copy(cargo_build(Path(extracted), "--locked"), partial)
        partial.rename(binary)
    return version, binary


def latexmk_version():
    """Get the version number of latexmk."""
    text = command_output("latexmk", "-norc", "-version")
    match = re.search(r"Version (\S+)", text)
    return match.group(1) if match else text


@functools.cache
def engine_version(compiler):
    """Get the first line of a LaTeX compiler's version message."""
    return command_output(compiler, "--version").splitlines()[0]


def texlive_version(engine_line):
    """Get the TeX Live year, with the revision if installed using Nix."""
    path = shutil.which("latexmk") or ""
    match = re.search(r"texlive-(\d{4}-r\d+)", path)
    match = match or re.search(r"TeX Live (\d{4})", engine_line)
    return match.group(1) if match else "unknown"


# Papers


def read_arxiv_ids():
    """Read the arXiv IDs, ignoring comments, blank lines and repeats."""
    if not ARXIV_IDS.exists():
        raise SystemExit(f"No {ARXIV_IDS.name}, use --get-papers to make it")
    lines = ARXIV_IDS.read_text().splitlines()
    lines = [line.split("#")[0].strip() for line in lines]
    arxiv_ids = list(dict.fromkeys(line for line in lines if line))
    pattern = r"(\d{4}\.\d{4,5}|[a-z-]+(\.[A-Z]{2})?/\d{7})v[1-9]\d*"
    for arxiv_id in arxiv_ids:
        if not re.fullmatch(pattern, arxiv_id):
            message = "Invalid arXiv ID, expected for example 2210.00362v1: "
            raise SystemExit(message + arxiv_id)
    return arxiv_ids


def read_notes():
    """Read the comments written after arXiv IDs."""
    lines = ARXIV_IDS.read_text().splitlines()
    parts = [line.partition("#") for line in lines]
    notes = {key.strip(): note.strip() for key, _, note in parts}
    return {key: note for key, note in notes.items() if key and note}


def download(url, limit=None, on_start=lambda: None):
    """Download a file, one at a time and waiting between requests."""
    request = Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with DOWNLOAD_LOCK:
        on_start()
        # arXiv asks for a delay of three seconds between requests
        time.sleep(3)
        try:
            with urlopen(request, timeout=30) as response:
                size = int(response.headers.get("Content-Length") or 0)
                if limit is None:
                    return response.read()
                # Stop early if possible, as the size is not always given
                if size <= limit:
                    data = response.read(limit + 1)
                    # No error is raised if the connection closes early
                    if len(data) < size:
                        details = f"{url}\nIncomplete download"
                        raise PaperError("ErrDownload", details)
                    if len(data) <= limit:
                        return data
        except (OSError, HTTPException) as error:
            details = url + "\n" + str(error)
            raise PaperError("ErrDownload", details) from error
    raise PaperError("ErrDownloadTooLarge", f"{url}\nMore than {limit} bytes")


def random_papers(number):
    """Get IDs of arXiv papers, each submitted in a different random hour."""
    # Leave a day at the end, so there are papers in the latest hours
    latest = datetime.now(timezone.utc) - timedelta(days=1)
    hour = timedelta(hours=1)
    hours = []
    for _ in range(number):
        start = FIRST_DATE + random.random() * (latest - FIRST_DATE)
        start = start.replace(second=0, microsecond=0)
        hours.append((start, start + hour))
    # Ask for every hour at once, as arXiv limits the rate of requests
    dates = [f"[{a:%Y%m%d%H%M} TO {b:%Y%m%d%H%M}]" for a, b in hours]
    query = {
        "search_query": " OR ".join("submittedDate:" + d for d in dates),
        "max_results": 2000,
    }
    url = "https://export.arxiv.org/api/query?" + urlencode(query)
    try:
        feed = xml.etree.ElementTree.fromstring(download(url))
    except PaperError as error:
        raise SystemExit(error.details) from None
    except xml.etree.ElementTree.ParseError as error:
        raise SystemExit("Invalid response from arXiv: " + str(error)) from None

    atom = "{http://www.w3.org/2005/Atom}"
    papers = []
    for entry in feed.iter(atom + "entry"):
        arxiv_id = entry.findtext(atom + "id", "").partition("/abs/")[2]
        published = entry.findtext(atom + "published", "")
        if arxiv_id and published:
            date = datetime.fromisoformat(published.replace("Z", "+00:00"))
            papers.append((date, arxiv_id))
    # Choose one paper from each hour, ignoring any hours without papers
    choices = [[key for d, key in papers if a <= d < b] for a, b in hours]
    return [random.choice(keys) for keys in choices if keys]


def get_papers(number):
    """Add random arXiv papers, spread uniformly over time, to the list."""
    ARXIV_IDS.touch()
    # Different versions of the same paper are duplicates
    listed = {re.sub(r"v\d+$", "", key) for key in read_arxiv_ids()}
    text = ARXIV_IDS.read_text()
    added = 0
    with ARXIV_IDS.open("a") as file:
        if text and not text.endswith("\n"):
            file.write("\n")
        # Allow for some repeated papers and hours without papers
        for _ in range(number // 20 + 10):
            # With 40 hours there are around 1000 papers, below the limit
            for arxiv_id in random_papers(min(number - added, 40)):
                paper = re.sub(r"v\d+$", "", arxiv_id)
                if paper not in listed:
                    listed.add(paper)
                    file.write(arxiv_id + "\n")
                    print(arxiv_id)
                    added += 1
            # Save the papers so far, in case of errors or interruption
            file.flush()
            if added == number:
                break
    print(f"{added} papers added")


def extract(data, directory):
    """Extract a tarball or a single gzipped file."""
    try:
        try:
            with tarfile.open(fileobj=io.BytesIO(data)) as tar:
                tar.extractall(directory, filter="data")
        except tarfile.ReadError:
            (directory / "main.tex").write_bytes(gzip.decompress(data))
    except (
        EOFError,
        # Files and directories with the same name
        FileExistsError,
        IsADirectoryError,
        NotADirectoryError,
        gzip.BadGzipFile,
        tarfile.TarError,
        zlib.error,
    ) as error:
        raise PaperError("ErrExtract", str(error)) from error


def directory_name(arxiv_id):
    """Name a directory after a paper, as old arXiv IDs contain a slash."""
    return arxiv_id.replace("/", "_")


def download_source(arxiv_id):
    """Download and extract LaTeX source to tmp/source."""
    source = TMP / "source" / directory_name(arxiv_id)
    if source.exists():
        return source

    url = "https://arxiv.org/e-print/" + arxiv_id
    show(arxiv_id, "download queued")
    data = download(
        url,
        limit=MAX_MEGABYTES * 10**6,
        on_start=lambda: show(arxiv_id, "downloading source"),
    )
    if not data:
        raise PaperError("ErrDownload", url + "\nEmpty response")

    # arXiv sends the PDF instead if there is no source, so stop here
    if data.startswith(b"%PDF"):
        raise PaperError("ErrNoSource", url)

    # Extract to the system temporary directory first
    with tempfile.TemporaryDirectory() as extracted:
        extract(data, Path(extracted))
        copy_directory(extracted, source)
    return source


def read_readme(source):
    """Read the build instructions provided with newer arXiv sources."""
    try:
        readme = json.loads((source / "00README.json").read_bytes())
    except (FileNotFoundError, ValueError):
        return {}
    return readme if isinstance(readme, dict) else {}


def find_tex(directory):
    """List the LaTeX files in a directory."""
    return sorted(p for p in directory.rglob("*.tex") if p.is_file())


def find_source(directory):
    """List all the files to format in a directory."""
    paths = [p for p in directory.rglob("*") if p.suffix in SUFFIXES]
    return sorted(p for p in paths if p.is_file())


def hash_source(directory):
    """Hash the contents of all the files to format in a directory."""
    return short_hash(b"".join(p.read_bytes() for p in find_source(directory)))


def find_main(source):
    """Find the main LaTeX file in a source directory."""
    tex = find_tex(source)
    entries = read_readme(source).get("sources")
    for entry in entries if isinstance(entries, list) else []:
        if isinstance(entry, dict) and entry.get("usage") == "toplevel":
            path = source / str(entry.get("filename"))
            if path in tex:
                return path

    # Otherwise take the largest file with an uncommented \documentclass
    pattern = re.compile(rb"^\s*\\document(class|style)\b", re.MULTILINE)
    paths = [path for path in tex if pattern.search(path.read_bytes())]
    if not paths:
        raise PaperError("ErrNoMainFile", str(source))
    return max(paths, key=lambda path: path.stat().st_size)


def find_compilers(source):
    """Get the compiler requested by a paper, or those to try in order."""
    process = read_readme(source).get("process")
    compiler = process.get("compiler") if isinstance(process, dict) else ""
    compiler = str(compiler)
    # For example latex+dvips_ps2pdf
    if compiler.startswith("latex"):
        return ["latex"]
    if compiler in COMPILERS:
        return [compiler]
    # Some papers need latex, for example to include EPS figures
    return ["pdflatex", "latex"]


def format_source(directory, tex_fmt):
    """Format all the LaTeX files in a directory."""
    verbosity = "--verbose" if VERBOSE.is_set() else "--quiet"
    try:
        result = subprocess.run(
            [tex_fmt, "--noconfig", verbosity, *FLAGS, *find_source(directory)],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=TIMEOUT,
        )
    except subprocess.TimeoutExpired as error:
        details = f"Timed out after {TIMEOUT} seconds"
        raise PaperError("ErrTexFmt", details) from error
    details = result.stdout.decode(errors="replace")
    log(details)
    if result.returncode != 0:
        raise PaperError("ErrTexFmt", details)


# Building PDFs


def kill(process):
    """Kill a process and its children."""
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def run_latexmk(command, **kwargs):
    """Run latexmk, returning the type of error and a message if it fails."""
    with LOCK:
        process = subprocess.Popen(
            command,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            start_new_session=True,
            **kwargs,
        )
        PROCESSES.add(process)
    timed_out = threading.Event()
    timer = threading.Timer(TIMEOUT, lambda: (timed_out.set(), kill(process)))
    timer.start()
    error = None
    pages = 0
    try:
        for line in process.stdout:
            if not error:
                log(line.decode(errors="replace"))
            # Each program run by latexmk starts counting pages again
            if line.startswith((b"Running '", b"This is ")):
                pages = 0
            # LaTeX prints for example [12] after page 12
            pages += len(re.findall(rb"\[\d+", line))
            if pages > MAX_PAGES and not error:
                error = "TooLong", f"More than {MAX_PAGES} pages"
                kill(process)
        code = process.wait()
    finally:
        timer.cancel()
        with LOCK:
            PROCESSES.discard(process)
    if timed_out.is_set() and not error:
        error = "Timeout", f"Timed out after {TIMEOUT} seconds"
    if code != 0 and not error:
        error = "Failure", "latexmk failed"
    return error


def build_pdf(directory, main, compiler, bibtex, error_name):
    """Build a LaTeX file with latexmk."""
    path = directory / main

    # Fix the date in the PDF metadata and in TeX's \today
    env = os.environ | {
        "SOURCE_DATE_EPOCH": "315532800",
        "FORCE_SOURCE_DATE": "1",
        # Ghostscript can write uninitialised memory, so fill it with a
        # fixed value. This only works with glibc.
        "MALLOC_PERTURB_": "1",
    }

    # The source is untrusted, so ignore its latexmkrc and disable the shell
    command = [
        "latexmk",
        "-norc",
        COMPILERS[compiler],
        bibtex,
        "-interaction=nonstopmode",
        "-halt-on-error",
        "-no-shell-escape",
        path.name,
    ]
    error = run_latexmk(command, cwd=path.parent, env=env)
    pdf = path.with_suffix(".pdf")
    if not error and not pdf.exists():
        error = "Failure", "No PDF created"
    if error:
        kind, message = error
        raise PaperError(error_name + kind, str(path) + "\n" + message)
    return pdf


# Comparing PDFs


def read_pdf(path):
    """Read a PDF without its ID, which can depend on the file name."""
    pattern = rb"/ID\s*\[\s*<[0-9A-Fa-f]*>\s*<[0-9A-Fa-f]*>\s*\]"
    return re.sub(pattern, b"", path.read_bytes())


def run_pdf_tool(command):
    """Run a command which reads a PDF, raising an error if it fails."""
    return subprocess.run(
        command, capture_output=True, check=True, timeout=TIMEOUT
    )


def pdf_text(path):
    """Extract the text of a PDF as a list of lines."""
    command = ["pdftotext", "-layout", path, "-"]
    result = run_pdf_tool(command)
    log(result.stderr.decode(errors="replace"))
    return result.stdout.decode(errors="replace").splitlines()


def pdf_pages(path):
    """Render each page of a PDF and return a list of image hashes."""
    with tempfile.TemporaryDirectory() as directory:
        command = ["pdftoppm", "-png", "-r", "100", path, directory + "/page"]
        result = run_pdf_tool(command)
        log(result.stderr.decode(errors="replace"))
        pages = sorted(Path(directory).iterdir())
        return [short_hash(page.read_bytes()) for page in pages]


def highlight(diff):
    """Highlight a diff using diff-so-fancy, if it is installed."""
    if not diff or not shutil.which("diff-so-fancy"):
        return diff
    result = subprocess.run(
        ["diff-so-fancy"], input=diff.encode() + b"\n", capture_output=True
    )
    if result.returncode != 0:
        return diff
    return result.stdout.decode(errors="replace")


def diff_pdfs(old, new):
    """Compare two PDFs, raising an error if they look different."""
    if read_pdf(old) == read_pdf(new):
        return "OkIdentical"

    try:
        old_text, new_text = pdf_text(old), pdf_text(new)
        # Comparing pages is slow, so only do it if necessary
        if old_text != new_text and not VERBOSE.is_set():
            raise PaperError("ErrDifferent", "")
        old_pages, new_pages = pdf_pages(old), pdf_pages(new)
    except (
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
    ) as error:
        stderr = (error.stderr or b"").decode(errors="replace")
        details = str(error) + "\n" + stderr
        raise PaperError("ErrUnreadablePDF", details) from error
    if old_text == new_text and old_pages == new_pages:
        return "OkVisual"

    if VERBOSE.is_set():
        pairs = itertools.zip_longest(old_pages, new_pages)
        pages = [str(n) for n, (a, b) in enumerate(pairs, 1) if a != b]
        log(f"{old}\n{new}")
        log("Pages that look different: " + (", ".join(pages) or "none"))
        names = ["input", "output"]
        diff = difflib.unified_diff(old_text, new_text, *names, lineterm="")
        log(highlight("\n".join(diff)))
    raise PaperError("ErrDifferent", "")


# Results


def load_results(path):
    """Read the results file as a dictionary from arXiv ID to row."""
    if not path.exists():
        return {}
    with path.open(newline="") as file:
        rows = list(csv.DictReader(file))
    rows = [{key: row.get(key) or "" for key in COLUMNS} for row in rows]
    # Ignore any results which have since been renamed
    return {row["arxiv_id"]: row for row in rows if row["result"] in RESULTS}


def save_results(path, results):
    """Write the results file, sorted by severity."""
    partial = path.with_suffix(".partial")
    with partial.open("w", newline="") as file:
        writer = csv.DictWriter(file, COLUMNS, lineterminator="\n")
        writer.writeheader()
        writer.writerows(sorted(results.values(), key=severity))
    partial.replace(path)


def write_page(path, version, results):
    """Write a Markdown page summarising the results of a release."""
    notes = read_notes()
    groups = {result: [] for result in RESULTS}
    for arxiv_id in sorted(results):
        groups[results[arxiv_id]["result"]].append(arxiv_id)
    groups = {result: ids for result, ids in groups.items() if ids}
    untested = [name for name in groups if RESULTS[name] == PURPLE]
    tested = [name for name in groups if RESULTS[name] != PURPLE]
    total = sum(len(groups[name]) for name in tested)
    flags = " and ".join(f"`{flag}`" for flag in FLAGS)

    lines = [
        f"# Tests on arXiv papers for tex-fmt {version}",
        "",
        "<!-- Generated by just release-arxiv. Do not edit -->",
        "",
        "Each release of tex-fmt is run on a sample of papers from",
        "[arXiv](https://arxiv.org/), to check that formatting the LaTeX",
        "source code does not change the compiled PDF file.",
        f"Uses flags {flags}.",
        "",
        f"Of {len(results)} papers, {total} could be tested;",
        "the others had no usable LaTeX source,",
        "were too large, or did not compile before formatting.",
        "Full results are available in [arxiv.csv](arxiv.csv).",
        "",
        "| Result | Papers |",
        "| --- | ---: |",
    ]
    for name in tested:
        lines.append(f"| {DESCRIPTIONS[name]} | {len(groups[name])} |")
    lines.append(f"| Total | {total} |")

    lines += ["", "## Papers with problems"]
    for name in tested:
        if RESULTS[name] != RED:
            continue
        lines += ["", f"### {DESCRIPTIONS[name]}", ""]
        links = {
            key: f"[{key}](https://arxiv.org/abs/{key})" for key in groups[name]
        }
        noted = [key for key in links if key in notes]
        lines += [f"- {links[key]}: {notes[key]}" for key in noted]
        others = [link for key, link in links.items() if key not in notes]
        if noted and others:
            lines.append("")
        lines += [link + "," for link in others[:-1]] + others[-1:]

    lines += ["", "## Papers excluded from testing", ""]
    lines += ["| Reason | Papers |", "| --- | ---: |"]
    for name in untested:
        lines.append(f"| {DESCRIPTIONS[name]} | {len(groups[name])} |")
    lines.append(f"| Total | {len(results) - total} |")
    path.write_text("\n".join(lines) + "\n")


def is_current(row, versions, release):
    """Check whether a result used the same versions as this run."""
    if row["result"] in UNUSABLE:
        return True
    # A release is identified by its tag, as the same source code can give a
    # different binary on another computer
    keys = ["flags", "latexmk", "tex_fmt" if release else "tex_fmt_hash"]
    if any(row[key] != versions[key] for key in keys):
        return False
    engines = [engine_version(name) for name in COMPILERS if shutil.which(name)]
    texlive = texlive_version(row["engine"])
    return row["engine"] in engines and row["texlive"] == texlive


def build_key(row):
    """Get everything which determines the PDFs of a paper."""
    keys = ["input_hash", "output_hash", "latexmk", "engine", "texlive"]
    return row["arxiv_id"], *[row[key] for key in keys]


def remove_builds(row):
    """Remove the builds of a paper, which are not needed if identical."""
    if row["result"] == "OkIdentical":
        build = TMP / "build" / directory_name(row["arxiv_id"])
        shutil.rmtree(build, ignore_errors=True)


# Terminal


def is_possible_bug(row):
    """Check for a red error, which may be caused by tex-fmt."""
    return RESULTS[row["result"]] == RED


def severity(row):
    """Sort by increasing severity, then by arXiv ID."""
    return list(RESULTS).index(row["result"]), row["arxiv_id"]


def coloured(label, result):
    """Show a label, then a result in colour."""
    return label + ": " + RESULTS[result] + result + "\033[0m"


def print_summary(finished):
    """Count the papers with each result, listing possible tex-fmt bugs."""
    # Align the colons
    width = max((len(row["arxiv_id"]) for row, _ in finished), default=0)
    finished = sorted(finished, key=lambda pair: severity(pair[0]))
    for result, colour in RESULTS.items():
        pairs = [pair for pair in finished if pair[0]["result"] == result]
        # With --retry, list all errors to show their details
        listed = colour == RED or (colour == PURPLE and VERBOSE.is_set())
        if not listed and (pairs or result == "OkIdentical"):
            label = f"{len(pairs)}/{len(finished)}"
            print(coloured(label.rjust(width), result))
        for row, details in pairs if listed else []:
            print(coloured(row["arxiv_id"].rjust(width), result))
            if VERBOSE.is_set() and details:
                print(details)
    if not VERBOSE.is_set() and any(is_possible_bug(r) for r, _ in finished):
        print("Use --retry to show details")
    sys.stdout.flush()


def draw(change, finished=""):
    """Redraw the running papers and progress, below any finished text."""
    if VERBOSE.is_set() or not sys.stdout.isatty():
        change()
        print(finished, end="", flush=True)
        return
    # Move up to the first running paper and clear everything below it
    up = f"\033[{PROGRESS['lines']}A" if PROGRESS["lines"] else ""
    change()
    width = shutil.get_terminal_size().columns - 1
    lines = [(key + ": " + text)[:width] for key, text in STATUSES.items()]
    # Remove the progress line once all papers are checked
    if PROGRESS["checked"] < PROGRESS["total"]:
        lines.append(f"{PROGRESS['checked']}/{PROGRESS['total']} checked")
    PROGRESS["lines"] = len(lines)
    text = "".join(line + "\n" for line in lines)
    print(up + "\r\033[J" + finished + text, end="", flush=True)


def show(arxiv_id, task):
    """Show the current task for a running paper."""
    log(arxiv_id + ": " + task)
    with LOCK:
        draw(lambda: STATUSES.update({arxiv_id: task}))


# Main program


def check_paper(tex_fmt, row, passed):
    """Check formatting keeps a paper's PDF the same, filling in its row."""
    arxiv_id = row["arxiv_id"]
    source = download_source(arxiv_id)
    main = find_main(source).relative_to(source)
    compilers = find_compilers(source)
    row["engine"] = engine_version(compilers[0])
    row["texlive"] = texlive_version(row["engine"])
    row["input_hash"] = hash_source(source)

    # Always start from a clean copy, as leftover files can break a build
    build = TMP / "build" / directory_name(arxiv_id)
    if build.exists():
        shutil.rmtree(build)
    shutil.copytree(source, build / "output", symlinks=True)

    show(arxiv_id, "running tex-fmt")
    tex_fmt_error = None
    try:
        format_source(build / "output", tex_fmt)
        row["output_hash"] = hash_source(build / "output")
        # There is no need to build the same files again
        if build_key(row) in passed:
            return "OkIdentical"
    except PaperError as error:
        # Only report this if the original paper can be built
        tex_fmt_error = error

    # Use the bibliography provided with the paper, if there is one
    has_bbl = (source / main).with_suffix(".bbl").exists()
    bibtex = "-bibtex-" if has_bbl else "-bibtex-cond1"

    # Use the first compiler which can build the original paper
    for compiler in compilers:
        row["engine"] = engine_version(compiler)
        row["texlive"] = texlive_version(row["engine"])
        shutil.rmtree(build / "input", ignore_errors=True)
        shutil.copytree(source, build / "input", symlinks=True)
        show(arxiv_id, f"building input PDF with {compiler}")
        options = [main, compiler, bibtex]
        try:
            old = build_pdf(build / "input", *options, "ErrBuild")
            break
        except PaperError as error:
            failed = error.result == "ErrBuildFailure"
            if not failed or compiler == compilers[-1]:
                raise

    if tex_fmt_error:
        raise tex_fmt_error

    show(arxiv_id, f"building output PDF with {compiler}")
    new = build_pdf(build / "output", *options, "ErrOutputBuild")
    show(arxiv_id, "comparing PDFs")
    return diff_pdfs(old, new)


def run_paper(arxiv_id, finished, versions, check, save):
    """Check one paper, then print and save the result."""

    def finish():
        STATUSES.pop(arxiv_id, None)
        PROGRESS["checked"] += 1

    row = dict.fromkeys(COLUMNS, "") | versions | {"arxiv_id": arxiv_id}
    details = ""
    try:
        row["result"] = check(row)
    except PaperError as error:
        row["result"] = error.result
        details = error.details.rstrip("\n")
    with LOCK:
        text = coloured(arxiv_id, row["result"]) + "\n"
        draw(finish, text)
        finished.append((row, details))
        # Versions are not relevant if the paper could not be used
        if row["result"] in UNUSABLE:
            row = dict.fromkeys(COLUMNS, "") | {
                "arxiv_id": arxiv_id,
                "result": row["result"],
            }
        # Do not record failed downloads, so that they are tried again
        if row["result"] != "ErrDownload":
            save(row)
    remove_builds(row)


def run_papers(arxiv_ids, finished, *args):
    """Check several papers at once, adding to the finished list."""
    threads = 1 if VERBOSE.is_set() else THREADS
    PROGRESS.update(checked=0, total=len(arxiv_ids), lines=0)
    with ThreadPoolExecutor(threads) as executor:
        try:
            futures = [
                executor.submit(run_paper, arxiv_id, finished, *args)
                for arxiv_id in arxiv_ids
            ]
            for future in as_completed(futures):
                future.result()
        except BaseException as error:
            # Keep the lock so no thread can start a build or save a result
            LOCK.acquire()
            for process in PROCESSES:
                kill(process)
            if isinstance(error, KeyboardInterrupt):
                print()
                print_summary(finished)
                print("Interrupted", flush=True)
            else:
                traceback.print_exc()
            shutil.rmtree(tempfile.gettempdir(), ignore_errors=True)
            os._exit(1)


def run(release, retry):
    """Check all the papers without an up-to-date result.

    If retry is a list, check only those papers, or possible bugs if empty.
    """
    arxiv_ids = read_arxiv_ids()
    for arxiv_id in retry or []:
        if arxiv_id not in arxiv_ids:
            raise SystemExit("Not in " + ARXIV_IDS.name + ": " + arxiv_id)
    path = (ROOT / "extra" if release else TMP) / "arxiv.csv"
    version, binary = build_tex_fmt(release)

    # Use a copy, in case tex-fmt is rebuilt during the run
    tex_fmt = Path(tempfile.gettempdir()) / "tex-fmt"
    shutil.copy(binary, tex_fmt)
    versions = {
        "tex_fmt": version,
        "tex_fmt_hash": short_hash(tex_fmt.read_bytes()),
        "flags": " ".join(FLAGS),
        "latexmk": latexmk_version(),
    }

    # Papers do not need building if they have already passed with the same
    # files and LaTeX versions, unless using --retry
    passed = set()
    if retry is None:
        for file in [TMP / "arxiv.csv", ROOT / "extra" / "arxiv.csv"]:
            rows = load_results(file).values()
            passed |= {
                build_key(row) for row in rows if row["result"] == "OkIdentical"
            }

    # Remove results for papers no longer listed, and for other releases
    saved = load_results(path)
    results = {key: row for key, row in saved.items() if key in arxiv_ids}
    current = {
        key: row
        for key, row in results.items()
        if is_current(row, versions, release)
    }
    if release:
        results = current.copy()
    if results != saved:
        save_results(path, results)

    if retry is None:
        skipped = list(current.values())
        pending = [key for key in arxiv_ids if key not in current]
    else:
        errors = [key for key in results if is_possible_bug(results[key])]
        skipped = []
        pending = list(dict.fromkeys(retry or errors))
    counts = f"{len(pending)} to check, {len(skipped)} skipped"
    print("tex-fmt " + version + ": " + counts, flush=True)
    for row in skipped:
        remove_builds(row)
    finished = [(row, "") for row in skipped]

    def check(row):
        return check_paper(tex_fmt, row, passed)

    def save(row):
        results[row["arxiv_id"]] = row
        save_results(path, results)

    run_papers(pending, finished, versions, check, save)
    if pending:
        print()
    print_summary(finished)
    if release:
        write_page(path.with_suffix(".md"), version, results)
    return not any(is_possible_bug(row) for row, _ in finished)


def run_alone(function):
    """Call a function, unless another run is in progress."""
    # Two runs at once would use the same build directories
    with (TMP / "arxiv.lock").open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit("Already running") from None

        # Put all temporary files in one directory so they are easy to remove
        with tempfile.TemporaryDirectory(prefix="tex-fmt-") as temporary:
            tempfile.tempdir = temporary
            return function()


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "--release", action="store_true", help="test the latest release"
    )
    parser.add_argument(
        "--retry",
        nargs="*",
        metavar="ID",
        help="retry these papers, or all possible bugs, showing all output",
    )
    parser.add_argument(
        "--get-papers",
        type=int,
        nargs="?",
        const=10,
        metavar="N",
        help="add N random papers, spread uniformly over time (default 10)",
    )
    args = parser.parse_args()
    if args.retry is not None:
        VERBOSE.set()
    if args.get_papers is not None:
        if args.get_papers < 1:
            parser.error("N must be at least 1")
        get_papers(args.get_papers)
        return
    (TMP / "source").mkdir(parents=True, exist_ok=True)

    success = run_alone(lambda: run(args.release, args.retry))
    raise SystemExit(0 if success else 1)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        raise SystemExit("Interrupted") from None
