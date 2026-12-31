"""Turns Google's selfie_segmenter_landscape.tflite into the ONNX file the plugin
is built with. The weights are the same numbers, in 16 bits as in the original.

What changes: the format of the file, and the order of the numbers, a plane for
each channel. The last layer of the original is an operation that only MediaPipe
knows (Convolution2DTransposeBias); it becomes the ConvTranspose of ONNX.

    python -m venv venv
    venv/Scripts/pip install numpy tflite onnx
    venv/Scripts/python model/convert.py selfie_segmenter_landscape.tflite model/selfie_segmenter_landscape.onnx

The original: https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter_landscape/float16/latest/selfie_segmenter_landscape.tflite
"""

import hashlib
import struct
import sys

import numpy as np
import onnx
import tflite
from onnx import TensorProto, helper, numpy_helper

SHA256 = "490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e"
KINDS = {n: name for name, n in vars(tflite.BuiltinOperator).items() if isinstance(n, int)}
TYPES = {tflite.TensorType.FLOAT32: "<f4", tflite.TensorType.FLOAT16: "<f2", tflite.TensorType.INT32: "<i4"}


def options(op, kind):
    table = op.BuiltinOptions()
    kind = kind()
    kind.Init(table.Bytes, table.Pos)
    return kind


def same(size, kernel, stride, dilation):
    """The padding TensorFlow calls SAME, before and after."""
    out = -(-size // stride)
    whole = max((out - 1) * stride + (kernel - 1) * dilation + 1 - size, 0)
    return whole // 2, whole - whole // 2


class Converter:
    def __init__(self, data):
        self.model = tflite.Model.GetRootAs(data, 0)
        self.graph = self.model.Subgraphs(0)
        self.nodes, self.weights = [], {}
        # A tensor of 16 bits stands for the one of 32 made from it.
        self.widened = {}

    def shape(self, n):
        return [int(side) for side in self.graph.Tensors(n).ShapeAsNumpy()]

    def constant(self, n):
        n = self.widened.get(n, n)
        tensor = self.graph.Tensors(n)
        data = self.model.Buffers(tensor.Buffer()).DataAsNumpy()
        return np.frombuffer(data.tobytes(), TYPES[tensor.Type()]).reshape(self.shape(n))

    def weight(self, name, values):
        """A constant in 16 bits, widened by the graph."""
        assert values.dtype == np.float16
        half = name + "_16"
        self.weights[half] = numpy_helper.from_array(np.ascontiguousarray(values), half)
        self.node("Cast", [half], name, to=TensorProto.FLOAT)
        return name

    def node(self, kind, inputs, output, **attributes):
        self.nodes.append(helper.make_node(kind, inputs, [output], name=f"{kind}_{output}", **attributes))

    def activated(self, output, function, make):
        """Make the node, and its activation after it when it has one."""
        if function == tflite.ActivationFunctionType.NONE:
            return make(output)
        assert function == tflite.ActivationFunctionType.RELU, function
        make(output + "_before")
        self.node("Relu", [output + "_before"], output)

    def convolution(self, op, inputs, output, by_channel):
        given = options(op, tflite.DepthwiseConv2DOptions if by_channel else tflite.Conv2DOptions)
        kernel = self.constant(inputs[1])
        # Out, height, width, in; or 1, height, width, out.
        kernel = kernel.transpose(3, 0, 1, 2) if by_channel else kernel.transpose(0, 3, 1, 2)
        strides = [given.StrideH(), given.StrideW()]
        dilations = [given.DilationHFactor(), given.DilationWFactor()]
        pads = [0, 0, 0, 0]
        if given.Padding() == tflite.Padding.SAME:
            _, height, width, _ = self.shape(inputs[0])
            top, bottom = same(height, kernel.shape[2], strides[0], dilations[0])
            left, right = same(width, kernel.shape[3], strides[1], dilations[1])
            pads = [top, left, bottom, right]
        names = [f"t{inputs[0]}", self.weight(output + "_w", kernel), self.weight(output + "_b", self.constant(inputs[2]))]
        self.activated(output, given.FusedActivationFunction(), lambda name: self.node(
            "Conv", names, name, strides=strides, dilations=dilations, pads=pads,
            group=kernel.shape[0] if by_channel else 1))

    def convert(self, op):
        code = self.model.OperatorCodes(op.OpcodeIndex())
        kind = KINDS[max(code.BuiltinCode(), code.DeprecatedBuiltinCode())]
        inputs = [int(n) for n in op.InputsAsNumpy()]
        number = int(op.OutputsAsNumpy()[0])
        output, first = f"t{number}", f"t{inputs[0]}"
        if kind == "DEQUANTIZE":
            self.widened[number] = inputs[0]
        elif kind in ("CONV_2D", "DEPTHWISE_CONV_2D"):
            self.convolution(op, inputs, output, kind == "DEPTHWISE_CONV_2D")
        elif kind in ("ADD", "MUL"):
            given = options(op, tflite.AddOptions if kind == "ADD" else tflite.MulOptions)
            names = [f"t{n}" for n in inputs]
            self.activated(output, given.FusedActivationFunction(), lambda name: self.node(kind.title(), names, name))
        elif kind in ("RELU", "LOGISTIC"):
            self.node({"RELU": "Relu", "LOGISTIC": "Sigmoid"}[kind], [first], output)
        elif kind == "HARD_SWISH":
            # x times (x + 3) / 6 kept within 0 and 1.
            self.node("HardSigmoid", [first], output + "_part", alpha=1 / 6, beta=0.5)
            self.node("Mul", [first, output + "_part"], output)
        elif kind == "MEAN":
            assert sorted(self.constant(inputs[1]).tolist()) == [1, 2] and options(op, tflite.ReducerOptions).KeepDims()
            self.node("GlobalAveragePool", [first], output)
        elif kind == "RESIZE_BILINEAR":
            given = options(op, tflite.ResizeBilinearOptions)
            mode = "align_corners" if given.AlignCorners() else "half_pixel" if given.HalfPixelCenters() else "asymmetric"
            _, height, width, _ = self.shape(inputs[0])
            _, to_height, to_width, _ = self.shape(number)
            scales = np.array([1, 1, to_height / height, to_width / width], np.float32)
            self.weights[output + "_s"] = numpy_helper.from_array(scales, output + "_s")
            self.node("Resize", [first, "", output + "_s"], output, mode="linear", coordinate_transformation_mode=mode)
        elif kind == "CUSTOM" and code.CustomCode() == b"Convolution2DTransposeBias":
            padding, stride_w, stride_h = struct.unpack("<3i", op.CustomOptionsAsNumpy().tobytes()[:12])
            kernel = self.constant(inputs[1])
            # Without overlap there is nothing to pad, whichever way is asked.
            assert kernel.shape[1:3] == (stride_h, stride_w), (kernel.shape, padding, stride_h, stride_w)
            names = [first, self.weight(output + "_w", kernel.transpose(3, 0, 1, 2)), self.weight(output + "_b", self.constant(inputs[2]))]
            self.node("ConvTranspose", names, output, strides=[stride_h, stride_w])
        else:
            raise SystemExit(f"{kind} is not known here")

    def whole(self):
        for n in range(self.graph.OperatorsLength()):
            self.convert(self.graph.Operators(n))

        def value(n):
            batch, height, width, channels = self.shape(n)
            return helper.make_tensor_value_info(f"t{n}", TensorProto.FLOAT, [batch, channels, height, width])

        graph = helper.make_graph(
            self.nodes, "selfie_segmenter_landscape",
            [value(int(self.graph.Inputs(0)))], [value(int(self.graph.Outputs(0)))], list(self.weights.values()))
        model = helper.make_model(graph, producer_name="openrecord-background-ai model/convert.py",
                                  opset_imports=[helper.make_opsetid("", 13)], ir_version=8)
        model.doc_string = ("Selfie Segmentation, landscape, by Google (MediaPipe). Apache License 2.0. "
                            "Converted from TFLite; the weights are unchanged.")
        onnx.checker.check_model(model, full_check=True)
        return model


def main():
    source, target = sys.argv[1:]
    with open(source, "rb") as file:
        data = file.read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise SystemExit("this is not the file this script was written for")
    made = Converter(data).whole().SerializeToString(deterministic=True)
    with open(target, "wb") as file:
        file.write(made)
    print(len(made), "bytes, SHA-256", hashlib.sha256(made).hexdigest())


if __name__ == "__main__":
    main()
