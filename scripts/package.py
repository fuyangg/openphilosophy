"""Build an archive for the current host, optionally also a local Linux image."""
import argparse
import hashlib
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import zipfile


def run(*command):
    subprocess.run(command, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--docker", action="store_true", help="also build ophi:local on Linux")
    args = parser.parse_args()
    system = platform.system().lower()
    if args.docker and system != "linux":
        parser.error("Build the Docker image on Linux or in WSL.")
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(
        platform.machine().lower(), platform.machine().lower()
    )
    name = f"ophi-{system}-{arch}"
    npm = shutil.which("npm")
    if not npm:
        parser.error("Install Node.js 24 with npm to build the dashboard.")
    run(npm, "--prefix", "packages/dashboard", "ci")
    run(npm, "--prefix", "packages/dashboard", "run", "build")
    run("cargo", "build", "--release", "--bin", "ophi", "--features", "dashboard", "--locked")
    exe = Path("target/release") / ("ophi.exe" if system == "windows" else "ophi")
    run(exe, "dashboard", "--help")
    out = Path("target/dist")
    out.mkdir(parents=True, exist_ok=True)
    files = [exe, Path("LICENSE"), Path("packages/dashboard/NOTICE"), Path("docs/dashboard.md")]
    if system == "windows":
        archive = out / (name + ".zip")
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
            for path in files:
                bundle.write(path, name + "/" + path.name)
    else:
        archive = out / (name + ".tar.gz")
        with tarfile.open(archive, "w:gz") as bundle:
            for path in files:
                bundle.add(path, name + "/" + path.name)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    Path(str(archive) + ".sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")
    print(archive, digest)
    if args.docker:
        run("docker", "build", "-t", "ophi:local", ".")
        run("docker", "run", "--rm", "ophi:local", "dashboard", "--help")


if __name__ == "__main__":
    main()
