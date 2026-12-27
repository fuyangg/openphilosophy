"""Check History.tla with TLC and replay its traces against ophi-core."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
URL = "https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar"
SHA256 = "b6cd3c359d6b9f5ee8af6699fb8e0e87606cbbff644954fbe79fd8f4b68da6f7"


def main():
    if not shutil.which("java"):
        raise SystemExit("Install Java 21 and add java to PATH to run TLC.")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        jar = work / "tla2tools.jar"
        if os.environ.get("TLA2TOOLS_JAR"):
            shutil.copyfile(os.environ["TLA2TOOLS_JAR"], jar)
        else:
            with urlopen(URL, timeout=60) as response:
                jar.write_bytes(response.read())
        if hashlib.sha256(jar.read_bytes()).hexdigest() != SHA256:
            raise SystemExit("SHA-256 mismatch for tla2tools.jar (expected TLA+ v1.8.0)")

        for name in ("History.tla", "History.cfg"):
            shutil.copyfile(ROOT / "spec/tla" / name, work / name)
        traces = work / "traces.jsonl"
        subprocess.run(
            ["java", "-XX:+UseParallelGC", "-Xmx512m", "-cp", jar, "tlc2.TLC",
             "-workers", "1", "-userFile", traces, "History"],
            cwd=work, check=True,
        )
        # Cargo also exits successfully when an exact filter matches no tests.
        replay = subprocess.run(
            ["cargo", "test", "--locked", "-p", "ophi-core", "--lib",
             "sqlite::tests::tla::history_matches_tlc", "--", "--ignored", "--exact", "--nocapture"],
            cwd=ROOT, env=dict(os.environ, OPHI_TLC_TRACES=str(traces)),
            stdout=subprocess.PIPE, text=True,
        )
        print(replay.stdout, end="")
        replay.check_returncode()
        if "TLC traces replayed" not in replay.stdout:
            raise SystemExit("SQLite trace replay did not run")


if __name__ == "__main__":
    main()
