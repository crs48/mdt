"""Compare the four RustCrypto compatibility patches to pinned crates.io archives."""

import difflib
import hashlib
import io
from pathlib import Path
import subprocess
import sys
import tarfile

CRATES = {
    "crypto_box": ("0.9.1", "16182b4f39a82ec8a6851155cc4c0cda3065bb1db33651726a29e1951de0f009"),
    "jacquard-common": ("0.12.2", "58e2a543b00deae67124ca4d44a609ef484b4702b3bbeb57dfa3aa89f00fe1e5"),
    "jacquard-oauth": ("0.12.2", "ffbf8c9220e60cc06f2cfff21fbd3839f7ae793d028e8e82dc2d01621000b5df"),
    "jose-jwk": ("0.1.2", "280fa263807fe0782ecb6f2baadc28dffc04e00558a58e33bfdb801d11fd58e7"),
}
VENDOR = Path(__file__).resolve().parents[1] / "vendor"


def original_files(name, version, digest):
    archive = f"{name}-{version}.crate"
    cached = next((Path.home() / ".cargo/registry/cache").glob(f"*/{archive}"), None)
    data = cached.read_bytes() if cached else subprocess.check_output([
        "curl", "--fail", "--silent", "--show-error", "--retry", "3", "--max-time", "60",
        f"https://static.crates.io/crates/{name}/{archive}",
    ])
    if hashlib.sha256(data).hexdigest() != digest:
        sys.exit(f"Incorrect archive checksum for {archive}")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        return {
            path: tar.extractfile(member).read()
            for member in tar if member.isfile()
            for path in [member.name.split("/", 1)[1]]
            if path.startswith("src/") or path in {
                "Cargo.toml", "README.md", "LICENSE-MIT", "LICENSE-APACHE", "zstd_dictionary"
            }
        }


def differences(name, version, digest):
    source = original_files(name, version, digest)
    root = VENDOR / name
    # The Jacquard archives omit their MPL license. Include the upstream license.
    if name.startswith("jacquard-"):
        source["LICENSE"] = (VENDOR / "jacquard-common/LICENSE").read_bytes()
    actual = {p.relative_to(root).as_posix() for p in root.rglob("*") if not p.is_dir()}
    if actual != source.keys():
        sys.exit(f"Unexpected file changes in {name}: {actual ^ source.keys()}")
    for path, original in sorted(source.items()):
        copy = root / path
        if copy.is_symlink() or not copy.is_file():
            sys.exit(f"Expected a regular file at {copy}")
        current = copy.read_bytes()
        if current != original:
            yield from difflib.unified_diff(
                original.decode().splitlines(True), current.decode().splitlines(True),
                f"a/{name}/{path}", f"b/{name}/{path}",
            )


if __name__ == "__main__":
    patch = "".join(line for name, spec in CRATES.items() for line in differences(name, *spec))
    if sys.argv[1:] == ["--print"]:
        sys.stdout.write(patch)
    elif patch != (VENDOR / "rustcrypto.patch").read_text():
        sys.exit("Unexpected Rust dependency changes. Review scripts/check-rust-patches.py --print.")
