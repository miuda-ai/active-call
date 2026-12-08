"""Exports TinySilero weights (src/media/vad/silero_weights.bin) from the silero-vad 16 kHz ONNX model.

Needs only `onnx` and `numpy` (no torch). The committed weights are silero-vad v6.3:

    curl -LO https://raw.githubusercontent.com/snakers4/silero-vad/v6.3/src/silero_vad/data/silero_vad_16k_op15.onnx
    uv run --no-project --with onnx --with numpy python examples/export_vad_weights_onnx.py \
        silero_vad_16k_op15.onnx src/media/vad/silero_weights.bin

The output format matches export_vad_weights_jit.py: a u32 tensor count, then per tensor a
length-prefixed name, a shape (always empty: flat) and length-prefixed little-endian f32 data.
"""

import struct
import sys

import onnx
from onnx import numpy_helper

MAPPING = {
    "enc0_weight": "model.encoder.0.reparam_conv.weight",
    "enc0_bias": "model.encoder.0.reparam_conv.bias",
    "enc1_weight": "model.encoder.1.reparam_conv.weight",
    "enc1_bias": "model.encoder.1.reparam_conv.bias",
    "enc2_weight": "model.encoder.2.reparam_conv.weight",
    "enc2_bias": "model.encoder.2.reparam_conv.bias",
    "enc3_weight": "model.encoder.3.reparam_conv.weight",
    "enc3_bias": "model.encoder.3.reparam_conv.bias",
    "lstm0_w_ih": "model.decoder.rnn.weight_ih",
    "lstm0_w_hh": "model.decoder.rnn.weight_hh",
    "lstm0_b_ih": "model.decoder.rnn.bias_ih",
    "lstm0_b_hh": "model.decoder.rnn.bias_hh",
    "out_weight": "model.decoder.decoder.2.weight",
    "out_bias": "model.decoder.decoder.2.bias",
}


def main(src: str, dst: str) -> None:
    inits = {i.name: numpy_helper.to_array(i) for i in onnx.load(src).graph.initializer}
    with open(dst, "wb") as f:
        f.write(struct.pack("<I", len(MAPPING)))
        for name, key in MAPPING.items():
            data = inits[key].astype("<f4").ravel().tobytes()
            name_bytes = name.encode()
            f.write(struct.pack("<I", len(name_bytes)) + name_bytes)
            f.write(struct.pack("<I", 0))
            f.write(struct.pack("<I", len(data)) + data)
    print(f"wrote {dst}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(f"usage: {sys.argv[0]} <silero_vad_16k_op15.onnx> <silero_weights.bin>")
    main(sys.argv[1], sys.argv[2])
