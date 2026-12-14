"""MDT Parakeet CPU worker. Only --install accesses the network."""

import pathlib
import struct
import sys

ROOT = pathlib.Path.home() / ".mdt" / "parakeet"
NAME = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8"
MODEL = ROOT / NAME


def install():
    import os
    import subprocess
    import tarfile
    import tempfile
    import urllib.request
    import venv

    ROOT.mkdir(parents=True, exist_ok=True)
    venv.create(ROOT / "env", with_pip=True)
    python = ROOT / ("env/Scripts/python.exe" if os.name == "nt" else "env/bin/python")
    subprocess.run(
        [str(python), "-m", "pip", "install", "sherpa-onnx>=1.12.20,<2", "numpy"],
        check=True,
    )
    url = f"https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/{NAME}.tar.bz2"
    print(f"Installing English Parakeet in {MODEL}", flush=True)
    with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
        path = pathlib.Path(tmp) / "model.tar.bz2"
        urllib.request.urlretrieve(url, path)
        with tarfile.open(path, "r:bz2") as archive:
            for filename in ("encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"):
                member = archive.getmember(f"{NAME}/{filename}")
                if not member.isfile():
                    raise ValueError(filename)
                archive.extract(member, tmp)
        MODEL.mkdir(exist_ok=True)
        for file in (path.parent / NAME).iterdir():
            file.replace(MODEL / file.name)
    subprocess.run([str(python), "-I", __file__, "--check"], check=True)


def load():
    import sherpa_onnx

    return sherpa_onnx.OfflineRecognizer.from_transducer(
        encoder=str(MODEL / "encoder.int8.onnx"),
        decoder=str(MODEL / "decoder.int8.onnx"),
        joiner=str(MODEL / "joiner.int8.onnx"),
        tokens=str(MODEL / "tokens.txt"),
        model_type="nemo_transducer",
        num_threads=3,
        provider="cpu",
    )


def serve(model, source, output):
    import numpy as np

    while header := source.read(4):
        size, = struct.unpack("<I", header)
        if size > 256000 or size % 2:
            raise ValueError("Invalid audio length")
        pcm = source.read(size)
        if len(pcm) != size:
            raise EOFError()
        text = ""
        if size:
            samples = np.frombuffer(pcm, dtype="<i2").astype(np.float32) / 32768.0
            stream = model.create_stream()
            stream.accept_waveform(16000, samples)
            model.decode_stream(stream)
            text = " ".join(stream.result.text.split())
        output.write((text + "\n").encode())
        output.flush()


if __name__ == "__main__":
    if sys.argv[1:] == ["--install"]:
        install()
    elif sys.argv[1:] == ["--check"]:
        load()
        print("Parakeet English ready")
    elif not sys.argv[1:]:
        serve(load(), sys.stdin.buffer, sys.stdout.buffer)
    else:
        raise SystemExit("Pass --install or --check")
