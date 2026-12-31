"""Asks Google's own runtime, MediaPipe, what the original model says of
pictures of 256 x 144, and keeps the answers for tests/engine.rs: each mask is
a gray picture of 16 bits, 65535 for 1.

    venv/Scripts/pip install numpy pillow mediapipe
    venv/Scripts/python model/reference.py selfie_segmenter_landscape.tflite picture.png mask.png [...]
"""

import sys

import mediapipe as mp
import numpy as np
from mediapipe.tasks import python as tasks
from mediapipe.tasks.python import vision
from PIL import Image


def main():
    model, *files = sys.argv[1:]
    with open(model, "rb") as file:
        data = file.read()
    options = vision.ImageSegmenterOptions(
        base_options=tasks.BaseOptions(model_asset_buffer=data),
        running_mode=vision.RunningMode.IMAGE, output_confidence_masks=True, output_category_mask=False)
    with vision.ImageSegmenter.create_from_options(options) as segmenter:
        for source, target in zip(files[::2], files[1::2]):
            pixels = np.array(Image.open(source).convert("RGB"))
            assert pixels.shape == (144, 256, 3), pixels.shape
            said = segmenter.segment(mp.Image(image_format=mp.ImageFormat.SRGB, data=pixels))
            mask = np.array(said.confidence_masks[-1].numpy_view()).reshape(144, 256)
            Image.fromarray(np.round(mask * 65535).astype(np.uint16)).save(target)
            print(target, "mean", mask.mean(), "from", mask.min(), "to", mask.max())


if __name__ == "__main__":
    main()
