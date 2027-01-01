"""Check that the source and target files of each test give the same PDF.

Every .tex file in tests/ should be a complete document. Results are saved to
tmp/latex.csv, and tests with an up-to-date result are skipped. In the results,
"Output" refers to the target file.
"""

import argparse
import csv
import shutil

import arxiv

TESTS = arxiv.ROOT / "tests"
RESULTS_FILE = arxiv.TMP / "latex.csv"

# Tests which cannot be complete documents
EXCLUDED = ["empty/empty"]

COMPILER = "lualatex"

# Columns of the results file
COLUMNS = [
    "test",
    "input_hash",
    "output_hash",
    "latexmk",
    "engine",
    "texlive",
    "result",
]

# Unlike for papers from arXiv, every test should compile
for name in arxiv.RESULTS:
    if name.startswith("Err"):
        arxiv.RESULTS[name] = arxiv.RED


def find_tests():
    """List the tests, for example sections/structure."""
    paths = sorted(TESTS.glob("*/source/*.tex"))
    tests = [f"{path.parent.parent.name}/{path.stem}" for path in paths]
    return [test for test in tests if test not in EXCLUDED]


def describe_test(test, versions):
    """Get everything which determines the PDFs of a test."""
    directory = TESTS / test.split("/")[0]
    return versions | {
        "arxiv_id": test,
        "input_hash": arxiv.hash_source(directory / "source"),
        "output_hash": arxiv.hash_source(directory / "target"),
    }


def check_test(row):
    """Build the source and target files of a test and compare the PDFs."""
    test = row["arxiv_id"]
    row.update(describe_test(test, {}))
    directory, name = test.split("/")
    build = arxiv.TMP / "build" / arxiv.directory_name(test)
    shutil.rmtree(build, ignore_errors=True)
    shutil.copytree(TESTS / directory / "source", build / "input")
    shutil.copytree(TESTS / directory / "target", build / "output")

    options = [name + ".tex", COMPILER, "-bibtex-cond1"]
    arxiv.show(test, "building source PDF")
    old = arxiv.build_pdf(build / "input", *options, "ErrBuild")
    arxiv.show(test, "building target PDF")
    new = arxiv.build_pdf(build / "output", *options, "ErrOutputBuild")
    arxiv.show(test, "comparing PDFs")
    return arxiv.diff_pdfs(old, new)


def load_results():
    """Read the results file as a dictionary from test to row."""
    if not RESULTS_FILE.exists():
        return {}
    with RESULTS_FILE.open(newline="") as file:
        rows = [{"arxiv_id": r.pop("test"), **r} for r in csv.DictReader(file)]
    return {row["arxiv_id"]: row for row in rows}


def save_results(results):
    """Write the results file, sorted by severity."""
    partial = RESULTS_FILE.with_suffix(".partial")
    with partial.open("w", newline="") as file:
        writer = csv.DictWriter(
            file, COLUMNS, extrasaction="ignore", lineterminator="\n"
        )
        writer.writeheader()
        for row in sorted(results.values(), key=arxiv.severity):
            writer.writerow({"test": row["arxiv_id"], **row})
    partial.replace(RESULTS_FILE)


def run(retry):
    """Check all the tests without an up-to-date result.

    If retry is a list, check only those tests, or all failures if empty.
    """
    tests = find_tests()
    engine = arxiv.engine_version(COMPILER)
    versions = {
        "latexmk": arxiv.latexmk_version(),
        "engine": engine,
        "texlive": arxiv.texlive_version(engine),
    }
    results = {k: row for k, row in load_results().items() if k in tests}
    current = {
        test: row
        for test, row in results.items()
        if describe_test(test, versions).items() <= row.items()
    }

    if retry is None:
        skipped = list(current.values())
        pending = [test for test in tests if test not in current]
    else:
        skipped = []
        # Allow either sections or sections/structure
        pending = [
            test
            for test in tests
            if test in retry
            or test.split("/")[0] in retry
            or (not retry and test in results)
            and arxiv.is_possible_bug(results[test])
        ]
        if retry and not pending:
            raise SystemExit("No tests found: " + " ".join(retry))

    def save(row):
        results[row["arxiv_id"]] = row
        save_results(results)

    print(f"{len(pending)} to check, {len(skipped)} skipped", flush=True)
    finished = [(row, "") for row in skipped]
    arxiv.run_papers(pending, finished, versions, check_test, save)
    if pending:
        print()
    arxiv.print_summary(finished)
    return not any(arxiv.is_possible_bug(row) for row, _ in finished)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "--retry",
        nargs="*",
        metavar="TEST",
        help="retry these tests, or all failures, showing all output",
    )
    args = parser.parse_args()
    if args.retry is not None:
        arxiv.VERBOSE.set()
    arxiv.TMP.mkdir(exist_ok=True)
    success = arxiv.run_alone(lambda: run(args.retry))
    raise SystemExit(0 if success else 1)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        raise SystemExit("Interrupted") from None
