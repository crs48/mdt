# Live English captions in Clips

On the desktop host, run this once from the repository with Python 3.11 or 3.12 and an internet connection.

```sh
python3 scripts/clip_captions.py --install
```

This creates a separate Python environment in `~/.mdt/parakeet/env`, installs NumPy and sherpa-onnx, downloads the [quantized English NVIDIA Parakeet TDT 0.6B v2 model](https://k2-fsa.github.io/sherpa/onnx/pretrained_models/offline-transducer/nemo-transducer-models.html) from the sherpa-onnx project, and tests loading it on the CPU. Allow a few GB of free disk space for installation. The model and Python environment stay on the host. No API key or NVIDIA GPU is required. Review [the original model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2) before redistributing.

To check an existing installation offline on macOS or Linux, run `~/.mdt/parakeet/env/bin/python -I scripts/clip_captions.py --check`. On Windows use the environment's `Scripts/python.exe`. To remove this optional model and runtime, quit MDT and remove only `~/.mdt/parakeet`.

## Behavior

The host captures separate audio streams for the host and guest. Test with headphones to avoid picking up the other person's voice twice. The model labels speakers by incoming track. It does not identify different people using a shared microphone.

MDT sends mono 16 kHz PCM to a local Python child process through a pipe. Neither temporary audio files nor a network transcription service are involved. This is separate from recording storage and any later step that shares text with an AI service. A model check starts the worker without sending audio. Stopping captions flushes the last segment and releases the worker.

Expect lines after a brief pause or roughly five seconds of continuous speech, plus inference time. These timestamps mark audio windows in milliseconds from capture start. Background noise, very quiet speech, and words split between windows can affect accuracy. Check the original recording before attributing a quote or choosing final cut points.

## Manual check

1. Run the installer and check command. Start a private call with a second device.
2. Get both participants' consent. Have each speaker say a different sentence and pause. Verify separate speaker labels and approximate timestamps.
3. Speak continuously for ten seconds. Confirm lines arrive while still recording. Stop and verify the last sentence appears.
4. Test with the model unavailable. The host should see installation guidance and still be able to talk without captions.
