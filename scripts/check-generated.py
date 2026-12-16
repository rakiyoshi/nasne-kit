"""Regenerate in a temporary directory and reject added, changed, or removed files."""

from pathlib import Path
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
OUTPUTS = (Path("crates/nasne-proto/src/gen"), Path("packages/api-client/src/gen"))


def snapshot(root):
    return {
        path.relative_to(root): path.read_bytes()
        for output in OUTPUTS
        for path in (root / output).rglob("*")
        if path.is_file()
    }


def main():
    with tempfile.TemporaryDirectory(prefix="nasne-codegen-") as directory:
        generated = Path(directory)
        subprocess.run(["buf", "generate", "--output", directory], cwd=ROOT, check=True)
        expected, actual = snapshot(generated), snapshot(ROOT)
        changes = sorted(
            path for path in expected.keys() | actual.keys()
            if expected.get(path) != actual.get(path)
        )
        if changes:
            raise SystemExit(
                "Generated code is out of date. Run `bun run generate`:\n"
                + "\n".join(str(path) for path in changes)
            )
    print("Generated code is up to date.")


if __name__ == "__main__":
    main()
